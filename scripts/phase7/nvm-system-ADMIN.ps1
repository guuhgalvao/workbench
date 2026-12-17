<#
.SYNOPSIS
  Phase 7 (RUN ELEVATED, by the user): takes nvm-windows out of the SYSTEM
  environment.

.DESCRIPTION
  Removes only these items of the system environment
  (HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment):
    - the PATH entries C:\workbench\nvm and C:\workbench\nodejs (compared
      case-insensitively, trailing backslash ignored), plus empty entries;
    - the variables NVM_HOME and NVM_SYMLINK.
  Everything else keeps its order. The registry value kind of the PATH
  (REG_SZ or REG_EXPAND_SZ) is preserved and %VARS% are not expanded.

  Stops if another system PATH entry has a node.exe (another Node): ask
  before going on.

  Without -Apply it only shows the plan. -Apply refuses to run without
  elevation. Backup (JSON + reg export) goes to
  C:\workbench\data\backup\<timestamp>-nvm-system\. Then it broadcasts
  WM_SETTINGCHANGE.

  Run it after the Node versions are installed in C:\workbench\bin\node and
  "wb integrate --apply" put bin\node\current in the user PATH. Then
  "wb node migrate-nvm --apply" moves the nvm folders to _archive\nvm and
  cleans the user environment. Nothing is deleted.

.PARAMETER Undo
  Backup folder of a previous -Apply run: writes back the saved PATH (value
  and kind) and the variables, only if the current PATH is the one this
  script wrote.

.PARAMETER TestKey
  For tests only: a key under HKCU\Software\WorkbenchTest\ used instead of
  the system environment (no elevation needed), and the fake root given by
  -Root.

.EXAMPLE
  .\nvm-system-ADMIN.ps1
  .\nvm-system-ADMIN.ps1 -Apply
  .\nvm-system-ADMIN.ps1 -Undo C:\workbench\data\backup\<timestamp>-nvm-system -Apply
#>
[CmdletBinding()]
param(
    [switch]$Apply,
    [string]$Undo,
    [string]$TestKey,
    [string]$Root = 'C:\workbench'
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$SystemSubKey = 'SYSTEM\CurrentControlSet\Control\Session Manager\Environment'
$Vars = @('NVM_HOME', 'NVM_SYMLINK')
$Removals = @((Join-Path $Root 'nvm'), (Join-Path $Root 'nodejs'))
$BackupRoot = Join-Path $Root 'data\backup'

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

function Remove-Value([string]$Name) {
    $k = Open-Key $true
    try { $k.DeleteValue($Name, $false) } finally { $k.Close() }
}

function Send-SettingChange {
    if ($TestKey) { Write-Mark '=' 'Test key: no WM_SETTINGCHANGE broadcast.'; return }
    if (-not ('Workbench.Phase7Native' -as [type])) {
        Add-Type -Namespace Workbench -Name Phase7Native -MemberDefinition @'
[DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
public static extern System.IntPtr SendMessageTimeout(System.IntPtr hWnd, uint Msg, System.UIntPtr wParam, string lParam, uint fuFlags, uint uTimeout, out System.UIntPtr lpdwResult);
'@
    }
    $result = [UIntPtr]::Zero
    [void][Workbench.Phase7Native]::SendMessageTimeout([IntPtr]0xffff, 0x001A, [UIntPtr]::Zero, 'Environment', 0x0002, 5000, [ref]$result)
    Write-Mark 'v' 'Broadcast WM_SETTINGCHANGE (Environment). Open a new terminal to see the change.'
}

function New-BackupDir {
    $dir = Join-Path $BackupRoot ((Get-Date -Format 'yyyyMMdd-HHmmss') + '-nvm-system')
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
if ($Apply) { Write-Host '== nvm-system-ADMIN: APPLY' -ForegroundColor Yellow } else { Write-Host '== nvm-system-ADMIN: simulation (nothing is written; -Apply applies)' }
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
    foreach ($v in @($a.vars)) {
        if ($v.exists) { Write-Mark '+' ("{0} = {1}" -f $v.name, $v.raw) }
    }
    if (-not $Apply) { exit 0 }
    Set-Value 'Path' $a.before.raw $a.before.kind
    foreach ($v in @($a.vars)) {
        if ($v.exists -and -not (Get-Value $v.name).Exists) { Set-Value $v.name $v.raw $v.kind }
    }
    Send-SettingChange
    Write-Mark 'v' 'Restored.'
    exit 0
}

# ---------------------------------------------------------------- plan
$keep = @()
$removed = @()
$i = 0
Write-Host ''
Write-Host "System PATH ($($path.Kind), kept):"
foreach ($e in @($path.Raw -split ';')) {
    $i++
    $drop = ($e.Trim() -eq '')
    foreach ($r in $Removals) { if ((Get-Normalized $e) -eq (Get-Normalized $r)) { $drop = $true } }
    $label = $e
    if ($label -eq '') { $label = '(empty entry)' }
    if ($drop) { $removed += $e; Write-Mark '-' ("{0,2}. {1}" -f $i, $label) }
    else { $keep += $e; Write-Mark '=' ("{0,2}. {1}" -f $i, $label) }
}
foreach ($r in $Removals) {
    if (-not (@($path.Raw -split ';') | Where-Object { (Get-Normalized $_) -eq (Get-Normalized $r) })) { Write-Mark '=' "Not present (nothing to do): $r" }
}
$otherNode = @($keep | Where-Object { $_.Trim() -ne '' -and $_ -notmatch '%' -and (Test-Path -LiteralPath (Join-Path $_ 'node.exe')) })
if ($otherNode.Count -gt 0) {
    foreach ($o in $otherNode) { Write-Mark '!' "Another Node entry: $o" }
    Stop-Script 'The system PATH has another Node entry. Ask before going on.' 2
}

$varRows = @()
Write-Host ''
Write-Host 'System variables:'
foreach ($n in $Vars) {
    $v = Get-Value $n
    $varRows += [pscustomobject]@{ name = $n; exists = $v.Exists; kind = $v.Kind; raw = $v.Raw }
    if ($v.Exists) { Write-Mark '-' ("{0} = {1} ({2})" -f $n, $v.Raw, $v.Kind) } else { Write-Mark '=' "$n is not set" }
}
$varsToRemove = @($varRows | Where-Object { $_.exists })

Write-Host ''
Write-Host ("Result: {0} PATH entries removed, {1} kept; {2} variables removed." -f $removed.Count, $keep.Count, $varsToRemove.Count)
if (-not $Apply) { exit 0 }
if ($removed.Count -eq 0 -and $varsToRemove.Count -eq 0) { Write-Mark '=' 'Nothing to change.'; exit 0 }

# ---------------------------------------------------------------- apply
$backup = New-BackupDir
Save-Json ([ordered]@{ key = $KeyText; kind = $path.Kind; raw = $path.Raw }) (Join-Path $backup 'path-system.json')
$regKey = if ($TestKey) { "HKCU\$TestKey" } else { "HKLM\$SystemSubKey" }
$p = Start-Process -FilePath 'reg.exe' -ArgumentList @('export', "`"$regKey`"", "`"$(Join-Path $backup 'env-system.reg')`"", '/y') -NoNewWindow -Wait -PassThru
if ($p.ExitCode -ne 0) { Stop-Script "reg export failed ($($p.ExitCode)); nothing was changed." }

if ($removed.Count -gt 0) { Set-Value 'Path' ($keep -join ';') $path.Kind }
foreach ($v in $varsToRemove) { Remove-Value $v.name }
$after = Get-Value 'Path'
Save-Json ([ordered]@{
    script = 'nvm-system-ADMIN'
    key    = $KeyText
    before = [ordered]@{ kind = $path.Kind; raw = $path.Raw }
    after  = [ordered]@{ kind = $after.Kind; raw = $after.Raw }
    vars   = $varRows
}) (Join-Path $backup 'actions.json')
Send-SettingChange
Write-Host ''
Write-Mark 'v' ("Done. Backup: {0}" -f $backup)
Write-Host '  Next: wb node migrate-nvm --apply (moves nvm and nodejs to _archive\nvm).'
