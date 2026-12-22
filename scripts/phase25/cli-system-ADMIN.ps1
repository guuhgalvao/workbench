<#
.SYNOPSIS
  Phase 25 (RUN ELEVATED, by the user): takes another copy of a CLI that
  Workbench manages (gh, flyctl or kubectl) out of the SYSTEM PATH, so the
  one of Workbench (bin\<cli>\current, in the user PATH) is the one a
  terminal finds.

.DESCRIPTION
  The system PATH comes before the user PATH, so while another copy is in
  it, that copy wins over the one of Workbench.

  Removes only the system PATH entries given with -Entry (the ones the CLIs
  page or "wb cli unpath" found), compared case-insensitively with the
  trailing backslash ignored. Everything else keeps its order. The registry
  value kind (REG_SZ or REG_EXPAND_SZ) is preserved and %VARS% are not
  expanded.

  Nothing is uninstalled or deleted: the program stays where it is. You can
  uninstall it yourself later (Settings > Apps, or winget uninstall).

  Stops, with nothing changed, when:
    - -Cli is not gh, flyctl or kubectl;
    - that CLI of Workbench is not installed (wb cli install <cli> --apply);
    - bin\<cli>\current is not in the user PATH (wb integrate --apply);
    - an entry given is not in the system PATH, has no program of that CLI,
      is inside the root, is a folder of aliases (WindowsApps, WinGet Links)
      or has other programs, which would leave the PATH with it.

  Without -Apply it only shows the plan. -Apply refuses to run without
  elevation. Backup (JSON + reg export) goes to
  <Root>\data\backup\<timestamp>-cli-system\. Then it broadcasts
  WM_SETTINGCHANGE. Open a new terminal and run: where <cli>

.PARAMETER Cli
  The CLI: gh, flyctl or kubectl.

.PARAMETER Entry
  The system PATH entries to remove, as written in the PATH.

.PARAMETER UserEnvJson
  The user environment as a JSON object ({"Path": "..."}), read by the app
  without elevation. Without it the script reads HKCU\Environment of the
  account that runs it.

.PARAMETER Undo
  Backup folder of a previous -Apply run: writes back the saved PATH (value
  and kind), only if the current PATH is the one this script wrote.

.PARAMETER TestKey
  For tests only: a key under HKCU\Software\WorkbenchTest\ used instead of
  the system environment (no elevation needed; without -UserEnvJson the user
  PATH is not checked), with the fake root given by -Root.

.EXAMPLE
  .\cli-system-ADMIN.ps1 -Cli gh -Entry 'C:\Program Files\GitHub CLI\'
  .\cli-system-ADMIN.ps1 -Cli gh -Entry 'C:\Program Files\GitHub CLI\' -Apply
  .\cli-system-ADMIN.ps1 -Undo C:\workbench\data\backup\<timestamp>-cli-system -Apply
#>
[CmdletBinding()]
param(
    [switch]$Apply,
    [string]$Undo,
    [string]$TestKey,
    [string]$Root = 'C:\workbench',
    [string]$UserEnvJson,
    [string]$Cli,
    [string[]]$Entry = @()
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$SystemSubKey = 'SYSTEM\CurrentControlSet\Control\Session Manager\Environment'
$BackupRoot = Join-Path $Root 'data\backup'
# The managed CLIs: the names a terminal runs and the folder of the program
# inside the version (the PATH entry of Workbench is bin\<cli>\current\<inner>).
$Clis = @{
    'gh'      = @{ Names = @('gh.exe'); Inner = 'bin' }
    'flyctl'  = @{ Names = @('flyctl.exe', 'fly.exe'); Inner = '' }
    'kubectl' = @{ Names = @('kubectl.exe'); Inner = '' }
}
$Runnable = @('.exe', '.cmd', '.bat', '.com', '.ps1')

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
function Get-Normalized([string]$Path) { return $Path.Trim().Replace('/', '\').TrimEnd('\').ToLowerInvariant() }
function Test-Inside([string]$Path, [string]$Dir) {
    $n = Get-Normalized $Path
    $d = Get-Normalized $Dir
    return ($n -eq $d -or $n.StartsWith($d + '\'))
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
    if (-not ('Workbench.Phase25Native' -as [type])) {
        Add-Type -Namespace Workbench -Name Phase25Native -MemberDefinition @'
[DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
public static extern System.IntPtr SendMessageTimeout(System.IntPtr hWnd, uint Msg, System.UIntPtr wParam, string lParam, uint fuFlags, uint uTimeout, out System.UIntPtr lpdwResult);
'@
    }
    $result = [UIntPtr]::Zero
    [void][Workbench.Phase25Native]::SendMessageTimeout([IntPtr]0xffff, 0x001A, [UIntPtr]::Zero, 'Environment', 0x0002, 5000, [ref]$result)
    Write-Mark 'v' 'Broadcast WM_SETTINGCHANGE (Environment). Open a new terminal to see the change.'
}

function New-BackupDir {
    $dir = Join-Path $BackupRoot ((Get-Date -Format 'yyyyMMdd-HHmmss') + '-cli-system')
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
if ($Apply) { Write-Host '== cli-system-ADMIN: APPLY' -ForegroundColor Yellow } else { Write-Host '== cli-system-ADMIN: simulation (nothing is written; -Apply applies)' }
Write-Host "  Key: $KeyText"
if ($Apply -and -not $TestKey -and -not (Test-IsAdmin)) { Stop-Script 'Run this script from an elevated PowerShell (Run as administrator).' }

$path = Get-Value 'Path'
if (-not $path.Exists) { Stop-Script "The PATH value does not exist in $KeyText." }

# ---------------------------------------------------------------- undo
if ($Undo) {
    $a = Get-Content -Raw -LiteralPath (Join-Path $Undo 'actions.json') | ConvertFrom-Json
    if ($a.script -ne 'cli-system-ADMIN') { Stop-Script 'That backup folder is not one of this script.' }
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
if (-not $Cli -or -not $Clis.ContainsKey($Cli.ToLowerInvariant())) { Stop-Script "-Cli must be gh, flyctl or kubectl." 2 }
$Cli = $Cli.ToLowerInvariant()
$spec = $Clis[$Cli]
if (@($Entry).Count -eq 0) { Stop-Script 'Give the system PATH entries to remove with -Entry.' 2 }

$ownDir = Join-Path $Root "bin\$Cli"
$versions = @(Get-ChildItem -LiteralPath $ownDir -Directory -Filter "$Cli-*-win-x64" -ErrorAction SilentlyContinue |
    Where-Object { Test-Path -LiteralPath (Join-Path (Join-Path $_.FullName $spec.Inner) $spec.Names[0]) })
if ($versions.Count -eq 0) {
    Stop-Script "No $Cli of Workbench is installed in $ownDir. Run: wb cli install $Cli --apply" 2
}
$ownEntry = Join-Path $ownDir 'current'
if ($spec.Inner) { $ownEntry = Join-Path $ownEntry $spec.Inner }
$userPath = $null
if ($UserEnvJson) { $userPath = [string]($UserEnvJson | ConvertFrom-Json).Path }
elseif (-not $TestKey) { $userPath = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment').GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames) }
if ($null -ne $userPath) {
    $inUser = @([string]$userPath -split ';' | Where-Object { (Get-Normalized $_) -eq (Get-Normalized $ownEntry) })
    if ($inUser.Count -eq 0) { Stop-Script "The user PATH does not have $ownEntry. Run: wb integrate --apply" 2 }
}
Write-Host ("  {0} of Workbench: {1}" -f $Cli, (($versions | ForEach-Object { $_.Name }) -join ', '))

$entries = @($path.Raw -split ';')
$wanted = @()
foreach ($e in $Entry) {
    $n = Get-Normalized $e
    if (@($entries | Where-Object { (Get-Normalized $_) -eq $n }).Count -eq 0) { Stop-Script "Not in the system PATH: $e" 2 }
    $folder = [Environment]::ExpandEnvironmentVariables($e.Trim())
    $found = @($spec.Names | Where-Object { Test-Path -LiteralPath (Join-Path $folder $_) })
    if ($found.Count -eq 0) { Stop-Script "$folder has no $($spec.Names -join ' or ')." 2 }
    if (Test-Inside $folder $Root) { Stop-Script "$folder is inside the root of Workbench." 2 }
    $f = Get-Normalized $folder
    if ($f.Contains('\microsoft\windowsapps') -or $f.Contains('\microsoft\winget\links')) { Stop-Script "$folder is a folder of aliases, shared with other programs." 2 }
    $others = @(Get-ChildItem -LiteralPath $folder -File -ErrorAction SilentlyContinue | Where-Object {
            $name = $_.Name.ToLowerInvariant()
            ($Runnable -contains $_.Extension.ToLowerInvariant()) -and ($spec.Names -notcontains $name) -and
            -not $name.StartsWith('unins') -and -not $name.StartsWith('uninstall')
        } | ForEach-Object { $_.Name })
    if ($others.Count -gt 0) { Stop-Script ("$folder also has {0}, which would leave the PATH with it." -f ($others -join ', ')) 2 }
    $wanted += $n
}

# ---------------------------------------------------------------- plan
$keep = @()
$removed = @()
$i = 0
Write-Host ''
Write-Host "System PATH ($($path.Kind), kept):"
foreach ($e in $entries) {
    $i++
    $label = $e
    if ($label -eq '') { $label = '(empty entry)' }
    if ($wanted -contains (Get-Normalized $e) -and $e.Trim() -ne '') { $removed += $e; Write-Mark '-' ("{0,2}. {1}" -f $i, $label) }
    else { $keep += $e; Write-Mark '=' ("{0,2}. {1}" -f $i, $label) }
}

Write-Host ''
Write-Host ("Result: {0} PATH entries removed, {1} kept. The program stays installed." -f $removed.Count, $keep.Count)
if (-not $Apply) { exit 0 }

# ---------------------------------------------------------------- apply
$backup = New-BackupDir
Save-Json ([ordered]@{ key = $KeyText; kind = $path.Kind; raw = $path.Raw }) (Join-Path $backup 'path-system.json')
if (-not $TestKey) {
    $p = Start-Process -FilePath 'reg.exe' -ArgumentList @('export', "`"$KeyText`"", "`"$(Join-Path $backup 'env-system.reg')`"", '/y') -NoNewWindow -Wait -PassThru
    if ($p.ExitCode -ne 0) { Stop-Script "reg export failed ($($p.ExitCode)); nothing was changed." }
}

Set-Value 'Path' ($keep -join ';') $path.Kind
$after = Get-Value 'Path'
Save-Json ([ordered]@{
    script  = 'cli-system-ADMIN'
    cli     = $Cli
    key     = $KeyText
    removed = $removed
    before  = [ordered]@{ kind = $path.Kind; raw = $path.Raw }
    after   = [ordered]@{ kind = $after.Kind; raw = $after.Raw }
}) (Join-Path $backup 'actions.json')
Send-SettingChange
Write-Host ''
Write-Mark 'v' ("Done. Backup: {0}" -f $backup)
Write-Host "  Next: open a new terminal and run: where $Cli   (the first line must be the one of Workbench)."
