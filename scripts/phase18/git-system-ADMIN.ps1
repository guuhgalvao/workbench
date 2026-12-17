<#
.SYNOPSIS
  Phase 18 (RUN ELEVATED, by the user): takes the Git of the system out of the
  SYSTEM PATH, so the Git of Workbench (bin\git\current\cmd, in the user PATH)
  is the one a terminal finds.

.DESCRIPTION
  The system PATH comes before the user PATH, so while "C:\Program Files\Git\cmd"
  is in it, that Git wins over the one Workbench installs and updates.

  Removes only the system PATH entries inside "<Program Files>\Git" or
  "<Program Files (x86)>\Git" (compared case-insensitively, trailing backslash
  ignored), plus empty entries. Everything else keeps its order. The registry
  value kind (REG_SZ or REG_EXPAND_SZ) is preserved and %VARS% are not expanded.

  The program itself stays installed (nothing is uninstalled or deleted): it is
  the fallback until you are happy with the Git of Workbench. When you are, you
  can remove it yourself (for instance: winget uninstall Git.Git).

  Stops, with nothing changed, when:
    - the Git of Workbench is not installed (bin\git\current\cmd\git.exe) or is
      not in the user PATH (wb git install --apply, then wb integrate --apply);
    - another system PATH entry (outside Program Files\Git) has a git.exe: ask
      before going on.

  Without -Apply it only shows the plan. -Apply refuses to run without
  elevation. Backup (JSON + reg export) goes to
  C:\workbench\data\backup\<timestamp>-git-system\. Then it broadcasts
  WM_SETTINGCHANGE. Open a new terminal and run: where git

.PARAMETER UserEnvJson
  The user environment as a JSON object ({"Path": "..."}), read by the app
  without elevation. Without it the script reads HKCU\Environment of the
  account that runs it.

.PARAMETER Undo
  Backup folder of a previous -Apply run: writes back the saved PATH (value
  and kind), only if the current PATH is the one this script wrote.

.PARAMETER TestKey
  For tests only: a key under HKCU\Software\WorkbenchTest\ used instead of
  the system environment (no elevation needed; the user PATH is not checked),
  with the fake root given by -Root.

.EXAMPLE
  .\git-system-ADMIN.ps1
  .\git-system-ADMIN.ps1 -Apply
  .\git-system-ADMIN.ps1 -Undo C:\workbench\data\backup\<timestamp>-git-system -Apply
#>
[CmdletBinding()]
param(
    [switch]$Apply,
    [string]$Undo,
    [string]$TestKey,
    [string]$Root = 'C:\workbench',
    [string]$UserEnvJson
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$SystemSubKey = 'SYSTEM\CurrentControlSet\Control\Session Manager\Environment'
$BackupRoot = Join-Path $Root 'data\backup'
$GitDirs = @()
foreach ($pf in @($env:ProgramFiles, ${env:ProgramFiles(x86)})) {
    if ($pf) { $GitDirs += (Join-Path $pf 'Git') }
}

function Write-Mark([string]$Mark, [string]$Text) { Write-Host ("  [{0}] {1}" -f $Mark, $Text) }
function Stop-Script([string]$Message, [int]$Code = 1) {
    Write-Host ''
    Write-Host "STOP: $Message" -ForegroundColor Red
    exit $Code
}
function Test-IsAdmin {
    $id = [Security.Principal.WindowsIdentity]::GetCurrent()
    return (New-Object Security.Principal.WindowsPrincipal $id).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}
function Get-Normalized([string]$Entry) { return $Entry.Trim().Replace('/', '\').TrimEnd('\').ToLowerInvariant() }
function Test-InsideGit([string]$Entry) {
    $n = Get-Normalized $Entry
    foreach ($g in $GitDirs) {
        $gn = Get-Normalized $g
        if ($n -eq $gn -or $n.StartsWith($gn + '\')) { return $true }
    }
    return $false
}

if ($TestKey) {
    if (-not $TestKey.StartsWith('Software\WorkbenchTest\')) { Stop-Script 'TestKey must be under Software\WorkbenchTest\.' }
    $Hive = [Microsoft.Win32.Registry]::CurrentUser
    $SubKey = $TestKey
    $KeyText = "HKCU\$TestKey"
} else {
    $Hive = [Microsoft.Win32.Registry]::LocalMachine
    $SubKey = $SystemSubKey
    $KeyText = "HKLM\$SystemSubKey"
}

function Open-Key([bool]$Writable) {
    $k = $Hive.OpenSubKey($SubKey, $Writable)
    if ($null -eq $k) { Stop-Script "Cannot open $KeyText." }
    return $k
}

# A value without expanding %VARS%: Exists, Kind, Raw.
function Get-Value([string]$Name) {
    $k = Open-Key $false
    try {
        if (@($k.GetValueNames()) -notcontains $Name) { return [pscustomobject]@{ Name = $Name; Exists = $false; Kind = $null; Raw = $null } }
        $raw = $k.GetValue($Name, $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
        return [pscustomobject]@{ Name = $Name; Exists = $true; Kind = $k.GetValueKind($Name).ToString(); Raw = [string]$raw }
    } finally { $k.Close() }
}

function Set-Value([string]$Name, [string]$Raw, [string]$Kind) {
    if ($Kind -ne 'String' -and $Kind -ne 'ExpandString') { Stop-Script "Unexpected value kind '$Kind' for $Name." }
    $k = Open-Key $true
    try { $k.SetValue($Name, $Raw, [Microsoft.Win32.RegistryValueKind]$Kind) } finally { $k.Close() }
    $check = Get-Value $Name
    if ($check.Raw -ne $Raw -or $check.Kind -ne $Kind) { Stop-Script "Read-back of $Name does not match what was written." }
}

function Send-SettingChange {
    if ($TestKey) { Write-Mark '=' 'Test key: no WM_SETTINGCHANGE broadcast.'; return }
    if (-not ('Workbench.Phase18Native' -as [type])) {
        Add-Type -Namespace Workbench -Name Phase18Native -MemberDefinition @'
[DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
public static extern System.IntPtr SendMessageTimeout(System.IntPtr hWnd, uint Msg, System.UIntPtr wParam, string lParam, uint fuFlags, uint uTimeout, out System.UIntPtr lpdwResult);
'@
    }
    $result = [UIntPtr]::Zero
    [void][Workbench.Phase18Native]::SendMessageTimeout([IntPtr]0xffff, 0x001A, [UIntPtr]::Zero, 'Environment', 0x0002, 5000, [ref]$result)
    Write-Mark 'v' 'Broadcast WM_SETTINGCHANGE (Environment). Open a new terminal to see the change.'
}

function New-BackupDir {
    $dir = Join-Path $BackupRoot ((Get-Date -Format 'yyyyMMdd-HHmmss') + '-git-system')
    $n = 2
    while (Test-Path -LiteralPath $dir) { $dir = "$dir-$n"; $n++ }
    New-Item -ItemType Directory -Path $dir -Force | Out-Null
    return $dir
}

function Save-Json($Object, [string]$Path) {
    $json = $Object | ConvertTo-Json -Depth 6
    [System.IO.File]::WriteAllText($Path, $json, (New-Object System.Text.UTF8Encoding $false))
}

Write-Host ''
if ($Apply) { Write-Host '== git-system-ADMIN: APPLY' -ForegroundColor Yellow } else { Write-Host '== git-system-ADMIN: simulation (nothing is written; -Apply applies)' }
Write-Host "  Key: $KeyText"
if ($Apply -and -not $TestKey -and -not (Test-IsAdmin)) { Stop-Script 'Run this script from an elevated PowerShell (Run as administrator).' }

$path = Get-Value 'Path'
if (-not $path.Exists) { Stop-Script "The PATH value does not exist in $KeyText." }

# ---------------------------------------------------------------- undo
if ($Undo) {
    $a = Get-Content -Raw -LiteralPath (Join-Path $Undo 'actions.json') | ConvertFrom-Json
    if ($path.Raw -ne $a.after.raw) { Stop-Script 'The system PATH changed after the script was applied. Restore by hand from the .reg file of the backup folder.' }
    Write-Host ''
    Write-Host 'Undo:'
    Write-Mark '+' ("PATH ({0}) back to the saved value" -f $a.before.kind)
    if (-not $Apply) { exit 0 }
    Set-Value 'Path' $a.before.raw $a.before.kind
    Send-SettingChange
    Write-Mark 'v' 'Restored.'
    exit 0
}

# ---------------------------------------------------------------- checks
$ownGit = Join-Path $Root 'bin\git\current\cmd'
if (-not (Test-Path -LiteralPath (Join-Path $ownGit 'git.exe'))) {
    Stop-Script "The Git of Workbench is not installed ($ownGit\git.exe). Run: wb git install --apply" 2
}
if (-not $TestKey) {
    if ($UserEnvJson) { $userPath = [string]($UserEnvJson | ConvertFrom-Json).Path }
    else { $userPath = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment').GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames) }
    $inUser = @([string]$userPath -split ';' | Where-Object { (Get-Normalized $_) -eq (Get-Normalized $ownGit) })
    if ($inUser.Count -eq 0) {
        Stop-Script "The user PATH does not have $ownGit. Run: wb integrate --apply" 2
    }
}

# ---------------------------------------------------------------- plan
$keep = @()
$removed = @()
$i = 0
Write-Host ''
Write-Host "System PATH ($($path.Kind), kept):"
foreach ($e in @($path.Raw -split ';')) {
    $i++
    $drop = ($e.Trim() -eq '') -or (Test-InsideGit $e)
    $label = $e
    if ($label -eq '') { $label = '(empty entry)' }
    if ($drop) { $removed += $e; Write-Mark '-' ("{0,2}. {1}" -f $i, $label) }
    else { $keep += $e; Write-Mark '=' ("{0,2}. {1}" -f $i, $label) }
}
if (@($removed | Where-Object { $_.Trim() -ne '' }).Count -eq 0) { Write-Mark '=' 'No Git of the system in the system PATH (nothing to do).' }
$otherGit = @($keep | Where-Object { $_.Trim() -ne '' -and $_ -notmatch '%' -and (Test-Path -LiteralPath (Join-Path $_ 'git.exe')) })
if ($otherGit.Count -gt 0) {
    foreach ($o in $otherGit) { Write-Mark '!' "Another Git entry: $o" }
    Stop-Script 'The system PATH has another Git entry. Ask before going on.' 2
}

Write-Host ''
Write-Host ("Result: {0} PATH entries removed, {1} kept. The program in Program Files stays installed." -f $removed.Count, $keep.Count)
if (-not $Apply) { exit 0 }
if ($removed.Count -eq 0) { Write-Mark '=' 'Nothing to change.'; exit 0 }

# ---------------------------------------------------------------- apply
$backup = New-BackupDir
Save-Json ([ordered]@{ key = $KeyText; kind = $path.Kind; raw = $path.Raw }) (Join-Path $backup 'path-system.json')
$p = Start-Process -FilePath 'reg.exe' -ArgumentList @('export', "`"$KeyText`"", "`"$(Join-Path $backup 'env-system.reg')`"", '/y') -NoNewWindow -Wait -PassThru
if ($p.ExitCode -ne 0) { Stop-Script "reg export failed ($($p.ExitCode)); nothing was changed." }

Set-Value 'Path' ($keep -join ';') $path.Kind
$after = Get-Value 'Path'
Save-Json ([ordered]@{
    script = 'git-system-ADMIN'
    key    = $KeyText
    before = [ordered]@{ kind = $path.Kind; raw = $path.Raw }
    after  = [ordered]@{ kind = $after.Kind; raw = $after.Raw }
}) (Join-Path $backup 'actions.json')
Send-SettingChange
Write-Host ''
Write-Mark 'v' ("Done. Backup: {0}" -f $backup)
Write-Host '  Next: open a new terminal and run: where git   (the first line must be the Git of Workbench).'
