<#
.SYNOPSIS
  Phase 20 (RUN ELEVATED, by the user): takes the Java of the system (the
  Temurin MSI, an Oracle "javapath") out of the SYSTEM PATH, and removes the
  system JAVA_HOME, so the JDK of Workbench (bin\java\current) is the one a
  terminal and Gradle find.

.DESCRIPTION
  The system PATH comes before the user PATH, so while the Java of the system
  is in it, "java" in a terminal is that one. (JAVA_HOME of the user already
  wins over the system one.)

  Removes only the system PATH entries that have a java.exe, except the ones
  inside bin\java of Workbench and inside the Windows folder. Everything else,
  the Android folders included, stays in its order. Entries with %VARS% are
  kept. The system JAVA_HOME is removed too, unless -KeepJavaHome. The registry
  value kinds are preserved and %VARS% are not expanded.

  The program itself stays installed (nothing is uninstalled or deleted). When
  you are happy with the JDK of Workbench, remove the MSI yourself (for
  instance: winget uninstall EclipseAdoptium.Temurin.17.JDK). An upgrade or a
  repair of that MSI writes its entries again.

  Stops, with nothing changed, when:
    - no JDK of Workbench is installed (bin\java\jdk-<v>-win-x64);
    - bin\java\current is not a junction into bin\java with a java.exe;
    - the user PATH does not have bin\java\current\bin;
    - the user JAVA_HOME is not bin\java\current.
  (All fixed by: wb java install lts --apply; wb integrate --apply)

  Without -Apply it only shows the plan. -Apply refuses to run without
  elevation. Backup (JSON + reg export) goes to
  C:\workbench\data\backup\<timestamp>-java-system\. Then it broadcasts
  WM_SETTINGCHANGE. Open a new terminal and run: where java

.PARAMETER KeepJavaHome
  Leaves the system JAVA_HOME as it is.

.PARAMETER Undo
  Backup folder of a previous -Apply run: writes back the saved values (and
  kinds), only if they are the ones this script left.

.PARAMETER TestKey
  For tests only: a key under HKCU\Software\WorkbenchTest\ used instead of the
  system environment (no elevation needed). Needs -Root and -TestUserKey.

.PARAMETER UserEnvJson
  The user environment as a JSON object ({"Path": "...", "JAVA_HOME": "..."}), read by the app
  without elevation. Without it the script reads HKCU\Environment of the
  account that runs it.

.PARAMETER TestUserKey
  For tests only: the key used instead of HKCU\Environment.

.EXAMPLE
  .\java-system-ADMIN.ps1
  .\java-system-ADMIN.ps1 -Apply
  .\java-system-ADMIN.ps1 -Undo C:\workbench\data\backup\<timestamp>-java-system -Apply
#>
[CmdletBinding()]
param(
    [switch]$Apply,
    [switch]$KeepJavaHome,
    [string]$Undo,
    [string]$TestKey,
    [string]$TestUserKey,
    [string]$Root = 'C:\workbench',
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
function Get-Normalized([string]$Entry) { return $Entry.Trim().Replace('/', '\').TrimEnd('\').ToLowerInvariant() }
function Test-Within([string]$Entry, [string]$Dir) {
    $n = Get-Normalized $Entry
    $d = Get-Normalized $Dir
    return ($n -ne '') -and (($n -eq $d) -or $n.StartsWith($d + '\'))
}
function Test-HasJava([string]$Entry) {
    $e = $Entry.Trim()
    if ($e -eq '' -or $e.Contains('%')) { return $false }
    try { return [System.IO.File]::Exists([System.IO.Path]::Combine($e, 'java.exe')) } catch { return $false }
}

if ($TestKey) {
    if (-not $TestKey.StartsWith('Software\WorkbenchTest\')) { Stop-Script 'TestKey must be under Software\WorkbenchTest\.' }
    if (-not $TestUserKey -or -not $TestUserKey.StartsWith('Software\WorkbenchTest\')) { Stop-Script 'TestKey needs -TestUserKey under Software\WorkbenchTest\.' }
    if (-not $PSBoundParameters.ContainsKey('Root')) { Stop-Script 'TestKey needs -Root (a fake root).' }
    $Hive = [Microsoft.Win32.Registry]::CurrentUser
    $SubKey = $TestKey
    $KeyText = "HKCU\$TestKey"
    $UserSubKey = $TestUserKey
} else {
    if ($TestUserKey) { Stop-Script 'TestUserKey is only for tests, with -TestKey.' }
    $Hive = [Microsoft.Win32.Registry]::LocalMachine
    $SubKey = $SystemSubKey
    $KeyText = "HKLM\$SystemSubKey"
    $UserSubKey = 'Environment'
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
        if (@($k.GetValueNames()) -notcontains $Name) { return [pscustomobject]@{ Exists = $false; Kind = $null; Raw = $null } }
        $raw = $k.GetValue($Name, $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
        return [pscustomobject]@{ Exists = $true; Kind = $k.GetValueKind($Name).ToString(); Raw = [string]$raw }
    } finally { $k.Close() }
}

function Get-UserValue([string]$Name) {
    if ($UserEnvJson) {
        $p = ($UserEnvJson | ConvertFrom-Json).PSObject.Properties[$Name]
        if ($null -eq $p) { return '' }
        return [string]$p.Value
    }
    $k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($UserSubKey)
    if ($null -eq $k) { return '' }
    try { return [string]$k.GetValue($Name, '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames) }
    finally { $k.Close() }
}

function Test-SameValue($A, $B) {
    if ($A.Exists -ne $B.Exists) { return $false }
    if (-not $A.Exists) { return $true }
    return ($A.Kind -eq $B.Kind) -and ($A.Raw -ceq $B.Raw)
}

# Writes (or removes) a value and reads it back.
function Set-Value([string]$Name, $Value) {
    if ($Value.Exists -and $Value.Kind -ne 'String' -and $Value.Kind -ne 'ExpandString') { Stop-Script "Unexpected value kind '$($Value.Kind)' for $Name." }
    $k = Open-Key $true
    try {
        if ($Value.Exists) { $k.SetValue($Name, $Value.Raw, [Microsoft.Win32.RegistryValueKind]$Value.Kind) }
        else { $k.DeleteValue($Name, $false) }
    } finally { $k.Close() }
    if (-not (Test-SameValue (Get-Value $Name) $Value)) { Stop-Script "Read-back of $Name does not match what was written." }
}

function Send-SettingChange {
    if ($TestKey) { Write-Mark '=' 'Test key: no WM_SETTINGCHANGE broadcast.'; return }
    if (-not ('Workbench.Phase20Native' -as [type])) {
        Add-Type -Namespace Workbench -Name Phase20Native -MemberDefinition @'
[DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
public static extern System.IntPtr SendMessageTimeout(System.IntPtr hWnd, uint Msg, System.UIntPtr wParam, string lParam, uint fuFlags, uint uTimeout, out System.UIntPtr lpdwResult);
'@
    }
    $result = [UIntPtr]::Zero
    [void][Workbench.Phase20Native]::SendMessageTimeout([IntPtr]0xffff, 0x001A, [UIntPtr]::Zero, 'Environment', 0x0002, 5000, [ref]$result)
    Write-Mark 'v' 'Broadcast WM_SETTINGCHANGE (Environment). Open a new terminal to see the change.'
}

function New-BackupDir {
    $dir = Join-Path $BackupRoot ((Get-Date -Format 'yyyyMMdd-HHmmss') + '-java-system')
    $n = 2
    $base = $dir
    while (Test-Path -LiteralPath $dir) { $dir = "$base-$n"; $n++ }
    New-Item -ItemType Directory -Path $dir -Force | Out-Null
    return $dir
}

function Save-Json($Object, [string]$Path) {
    $json = $Object | ConvertTo-Json -Depth 6
    [System.IO.File]::WriteAllText($Path, $json, (New-Object System.Text.UTF8Encoding $false))
}

Write-Host ''
if ($Apply) { Write-Host '== java-system-ADMIN: APPLY' -ForegroundColor Yellow } else { Write-Host '== java-system-ADMIN: simulation (nothing is written; -Apply applies)' }
Write-Host "  Key: $KeyText"
if ($Apply -and -not $TestKey -and -not (Test-IsAdmin)) { Stop-Script 'Run this script from an elevated PowerShell (Run as administrator).' }

$path = Get-Value 'Path'
if (-not $path.Exists) { Stop-Script "The PATH value does not exist in $KeyText." }
$javaHome = Get-Value 'JAVA_HOME'

# ---------------------------------------------------------------- undo
if ($Undo) {
    $a = Get-Content -Raw -LiteralPath (Join-Path $Undo 'actions.json') | ConvertFrom-Json
    if ($a.key -ne $KeyText) { Stop-Script "That backup is of $($a.key), not of $KeyText." }
    $restore = @()
    foreach ($v in @(
            @{ Name = 'Path'; Now = $path; Before = $a.before.path; After = $a.after.path },
            @{ Name = 'JAVA_HOME'; Now = $javaHome; Before = $a.before.javaHome; After = $a.after.javaHome })) {
        if (Test-SameValue $v.Now $v.Before) { continue }
        if (-not (Test-SameValue $v.Now $v.After)) {
            Stop-Script "$($v.Name) of the system changed after the script was applied. Restore by hand from the .reg file of the backup folder."
        }
        $restore += $v
    }
    Write-Host ''
    Write-Host 'Undo:'
    if ($restore.Count -eq 0) { Write-Mark '=' 'Nothing to restore.'; exit 0 }
    foreach ($v in $restore) { Write-Mark '+' ("{0} ({1}) back to the saved value" -f $v.Name, $v.Before.Kind) }
    foreach ($e in @($a.removed)) {
        if (-not (Test-HasJava $e)) { Write-Mark '!' "No java.exe in $e any more (was that Java uninstalled?)." }
    }
    if (-not $Apply) { exit 0 }
    foreach ($v in $restore) { Set-Value $v.Name $v.Before }
    Send-SettingChange
    Write-Mark 'v' 'Restored.'
    exit 0
}

# ---------------------------------------------------------------- checks
$ownDir = Join-Path $Root 'bin\java'
$current = Join-Path $ownDir 'current'
$ownBin = Join-Path $current 'bin'
$versions = @(Get-ChildItem -LiteralPath $ownDir -Directory -Filter 'jdk-*' -ErrorAction SilentlyContinue |
    Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName 'bin\java.exe') })
if ($versions.Count -eq 0) {
    Stop-Script "No JDK of Workbench is installed in $ownDir. Run: wb java install lts --apply" 2
}
# The target of the junction and the root may differ by a short (8.3) name.
$link = Get-Item -LiteralPath $current -Force -ErrorAction SilentlyContinue
$target = ''
if ($null -ne $link -and $link.LinkType -eq 'Junction') {
    $target = "$(@($link.Target)[0])" -replace '^\\\?\?\\', ''
}
if ($target -eq '' -or
    -not (Test-Within ([System.IO.Path]::GetFullPath($target)) ([System.IO.Path]::GetFullPath($ownDir))) -or
    -not (Test-Path -LiteralPath (Join-Path $ownBin 'java.exe'))) {
    Stop-Script "$current is not a junction to a JDK of Workbench. Run: wb integrate --apply" 2
}
$inUser = @((Get-UserValue 'Path') -split ';' | Where-Object { (Get-Normalized $_) -eq (Get-Normalized $ownBin) })
if ($inUser.Count -eq 0) {
    Stop-Script "The user PATH does not have $ownBin. Run: wb integrate --apply" 2
}
if ((Get-Normalized (Get-UserValue 'JAVA_HOME')) -ne (Get-Normalized $current)) {
    Stop-Script "The user JAVA_HOME is not $current. Run: wb integrate --replace JAVA_HOME --apply" 2
}
Write-Host ("  JDK of Workbench: {0}" -f (($versions | ForEach-Object { $_.Name }) -join ', '))

# ---------------------------------------------------------------- plan
$windows = $env:SystemRoot
$keep = @()
$removed = @()
$i = 0
Write-Host ''
Write-Host "System PATH ($($path.Kind)):"
foreach ($e in @($path.Raw -split ';')) {
    $i++
    $drop = (Test-HasJava $e) -and -not (Test-Within $e $ownDir)
    $inWindows = $drop -and $windows -and (Test-Within $e $windows)
    if ($inWindows) { $drop = $false }
    $label = $e
    if ($label -eq '') { $label = '(empty entry)' }
    if ($drop) { $removed += $e; Write-Mark '-' ("{0,2}. {1}" -f $i, $label) }
    else {
        $keep += $e
        Write-Mark '=' ("{0,2}. {1}" -f $i, $label)
        if ($inWindows) { Write-Mark '!' 'A java.exe in the Windows folder stays: remove that Java with its own uninstaller.' }
        if (-not $KeepJavaHome -and $e -match '%JAVA_HOME%') { Write-Mark '!' 'This entry uses %JAVA_HOME% and stops working without the system JAVA_HOME.' }
    }
}
if ($removed.Count -eq 0) { Write-Mark '=' 'No Java of the system in the system PATH.' }

$removeHome = $false
Write-Host ''
if (-not $javaHome.Exists) { Write-Mark '=' 'No system JAVA_HOME.' }
elseif ($KeepJavaHome) { Write-Mark '=' "System JAVA_HOME stays: $($javaHome.Raw)" }
elseif (Test-Within $javaHome.Raw $ownDir) { Write-Mark '=' "System JAVA_HOME is of Workbench: $($javaHome.Raw)" }
else { $removeHome = $true; Write-Mark '-' "System JAVA_HOME ($($javaHome.Kind)): $($javaHome.Raw)" }

Write-Host ''
$homeText = 'kept'
if ($removeHome) { $homeText = 'removed' }
Write-Host ("Result: {0} PATH entries removed, {1} kept; system JAVA_HOME {2}. The program stays installed." -f $removed.Count, $keep.Count, $homeText)
if (-not $Apply) { exit 0 }
if ($removed.Count -eq 0 -and -not $removeHome) { Write-Mark '=' 'Nothing to change.'; exit 0 }

# ---------------------------------------------------------------- apply
$backup = New-BackupDir
$newPath = [pscustomobject]@{ Exists = $true; Kind = $path.Kind; Raw = ($keep -join ';') }
$newHome = $javaHome
if ($removeHome) { $newHome = [pscustomobject]@{ Exists = $false; Kind = $null; Raw = $null } }
$p = Start-Process -FilePath 'reg.exe' -ArgumentList @('export', "`"$KeyText`"", "`"$(Join-Path $backup 'env-system.reg')`"", '/y') -NoNewWindow -Wait -PassThru
if ($p.ExitCode -ne 0) { Stop-Script "reg export failed ($($p.ExitCode)); nothing was changed." }
# Saved before the first write, so -Undo also works after a partial run.
Save-Json ([ordered]@{
    script  = 'java-system-ADMIN'
    key     = $KeyText
    removed = @($removed)
    before  = [ordered]@{ path = $path; javaHome = $javaHome }
    after   = [ordered]@{ path = $newPath; javaHome = $newHome }
}) (Join-Path $backup 'actions.json')

if ($removed.Count -gt 0) { Set-Value 'Path' $newPath }
if ($removeHome) { Set-Value 'JAVA_HOME' $newHome }
Send-SettingChange
Write-Host ''
Write-Mark 'v' ("Done. Backup: {0}" -f $backup)
Write-Host '  Next: open a new terminal and run: where java   (the first line must be bin\java\current\bin\java.exe of Workbench).'
