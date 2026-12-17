<#
.SYNOPSIS
  Phase 23 (RUN ELEVATED, by the user): takes the PHP and the Composer of the
  system out of the SYSTEM PATH, so the ones of Workbench (bin\php\current,
  bin\composer, in the user PATH) are the ones a terminal finds. Replaces
  scripts\phase1\05-system-path-ADMIN.ps1, which had the folders of one PC in
  the code.

.DESCRIPTION
  The system PATH comes before the user PATH, so while another PHP is in it,
  that PHP wins over bin\php\current.

  Removes from the system PATH (case-insensitive, trailing backslash ignored),
  plus empty entries, only what passes in front of Workbench:
    - an entry with a php.exe, a composer.bat or a composer.phar outside the
      root;
    - a folder of <Root>\bin\php (a fixed version wins over bin\php\current);
    - C:\composer.
  With -Entry (the ones "wb doctor" found), only those, and each one must be
  one of the above.
  Everything else keeps its order. The registry value kind (REG_SZ or
  REG_EXPAND_SZ) is preserved and %VARS% are not expanded. Nothing is
  uninstalled or deleted: the programs stay where they are.

  Stops, with nothing changed, when:
    - no PHP of Workbench is installed (bin\php\php-<v>\php.exe);
    - bin\php\current is not in the user PATH (wb integrate --apply);
    - an entry named with -Entry is none of the above (never removed).

  Without -Apply it only shows the plan. -Apply refuses to run without
  elevation. Backup (JSON + reg export) goes to <Root>\data\backup\<ts>-php-system\.
  Then it broadcasts WM_SETTINGCHANGE. Open a new terminal and run: where php

.PARAMETER Root
  The Workbench root (default C:\workbench).

.PARAMETER Entry
  System PATH entries to remove (what the Diagnostic found).

.PARAMETER UserEnvJson
  The user environment as a JSON object ({"Path": "..."}), read by the app
  without elevation. Without it the script reads HKCU\Environment of the
  account that runs it.

.PARAMETER Undo
  Backup folder of a previous -Apply run: writes back the saved PATH (value and
  kind), only if the current PATH is the one this script wrote.

.PARAMETER TestKey
  For tests only: a key under HKCU\Software\WorkbenchTest\ used instead of the
  system environment (no elevation needed; the user PATH is not checked).

.EXAMPLE
  .\system-path-php-ADMIN.ps1 -Root D:\workbench
  .\system-path-php-ADMIN.ps1 -Root D:\workbench -Apply
  .\system-path-php-ADMIN.ps1 -Undo D:\workbench\data\backup\<ts>-php-system -Apply
#>
[CmdletBinding()]
param(
    [switch]$Apply,
    [string]$Undo,
    [string]$TestKey,
    [string]$Root = 'C:\workbench',
    [string[]]$Entry = @(),
    [string]$UserEnvJson
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$SystemSubKey = 'SYSTEM\CurrentControlSet\Control\Session Manager\Environment'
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
function Get-Normalized([string]$Item) { return $Item.Trim().Replace('/', '\').TrimEnd('\').ToLowerInvariant() }
function Test-InsideRoot([string]$Item) {
    $n = Get-Normalized $Item
    $r = Get-Normalized $Root
    return ($n -eq $r -or $n.StartsWith($r + '\'))
}
function Test-HasPhpOrComposer([string]$Item) {
    if ($Item.Trim() -eq '' -or $Item -match '%') { return $false }
    foreach ($f in @('php.exe', 'composer.bat', 'composer.phar')) {
        if (Test-Path -LiteralPath (Join-Path $Item $f)) { return $true }
    }
    return $false
}

function Test-Removable([string]$Item) {
    $n = Get-Normalized $Item
    if ($n -eq '') { return $false }
    $php = Get-Normalized (Join-Path $Root 'bin\php')
    if ($n.StartsWith($php + '\') -or $n -eq $php) { return $true }
    if ($n -eq 'c:\composer') { return $true }
    return (-not (Test-InsideRoot $Item)) -and (Test-HasPhpOrComposer $Item)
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
    if (-not ('Workbench.Phase23Native' -as [type])) {
        Add-Type -Namespace Workbench -Name Phase23Native -MemberDefinition @'
[DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
public static extern System.IntPtr SendMessageTimeout(System.IntPtr hWnd, uint Msg, System.UIntPtr wParam, string lParam, uint fuFlags, uint uTimeout, out System.UIntPtr lpdwResult);
'@
    }
    $result = [UIntPtr]::Zero
    [void][Workbench.Phase23Native]::SendMessageTimeout([IntPtr]0xffff, 0x001A, [UIntPtr]::Zero, 'Environment', 0x0002, 5000, [ref]$result)
    Write-Mark 'v' 'Broadcast WM_SETTINGCHANGE (Environment). Open a new terminal to see the change.'
}

function New-BackupDir {
    $dir = Join-Path $BackupRoot ((Get-Date -Format 'yyyyMMdd-HHmmss') + '-php-system')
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
if ($Apply) { Write-Host '== system-path-php-ADMIN: APPLY' -ForegroundColor Yellow } else { Write-Host '== system-path-php-ADMIN: simulation (nothing is written; -Apply applies)' }
Write-Host "  Key: $KeyText"
Write-Host "  Root: $Root"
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
foreach ($e in $Entry) {
    if (-not (Test-Removable $e)) { Stop-Script "Not a PHP or Composer that passes in front of Workbench, so never removed: $e" 2 }
}
$phpDir = Join-Path $Root 'bin\php'
$builds = @(Get-ChildItem -LiteralPath $phpDir -Directory -Filter 'php-*' -ErrorAction SilentlyContinue |
    Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName 'php.exe') })
if ($builds.Count -eq 0) {
    Stop-Script "No PHP of Workbench is installed in $phpDir. Install one first (wb php install <version> --apply)." 2
}
if (-not $TestKey) {
    if ($UserEnvJson) { $userRaw = [string]($UserEnvJson | ConvertFrom-Json).Path }
    else { $userRaw = [string][Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment').GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames) }
    $current = Join-Path $phpDir 'current'
    $inUser = @([string]$userRaw -split ';' | Where-Object { (Get-Normalized $_) -eq (Get-Normalized $current) })
    if ($inUser.Count -eq 0) {
        Stop-Script "The user PATH does not have $current. Run: wb integrate --apply" 2
    }
}
Write-Host ("  PHP of Workbench: {0}" -f (($builds | ForEach-Object { $_.Name }) -join ', '))

# ---------------------------------------------------------------- plan
$wanted = @($Entry | ForEach-Object { Get-Normalized $_ })
$keep = @()
$removed = @()
$i = 0
Write-Host ''
Write-Host "System PATH ($($path.Kind), kept):"
foreach ($e in @($path.Raw -split ';')) {
    $i++
    $found = (Test-Removable $e) -and ($wanted.Count -eq 0 -or $wanted -contains (Get-Normalized $e))
    $drop = ($e.Trim() -eq '') -or $found
    $label = $e
    if ($label -eq '') { $label = '(empty entry)' }
    if ($drop) { $removed += $e; Write-Mark '-' ("{0,2}. {1}" -f $i, $label) }
    else { $keep += $e; Write-Mark '=' ("{0,2}. {1}" -f $i, $label) }
}
$real = @($removed | Where-Object { $_.Trim() -ne '' })
if ($real.Count -eq 0) { Write-Mark '=' 'No PHP or Composer of the system in the system PATH (nothing to do).' }

Write-Host ''
Write-Host ("Result: {0} PATH entries removed, {1} kept. The programs stay installed." -f $removed.Count, $keep.Count)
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
    script = 'system-path-php-ADMIN'
    key    = $KeyText
    before = [ordered]@{ kind = $path.Kind; raw = $path.Raw }
    after  = [ordered]@{ kind = $after.Kind; raw = $after.Raw }
}) (Join-Path $backup 'actions.json')
Send-SettingChange
Write-Host ''
Write-Mark 'v' ("Done. Backup: {0}" -f $backup)
Write-Host '  Next: open a new terminal and run: where php   (the first line must be bin\php\current of Workbench).'
