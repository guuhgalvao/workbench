<#
.SYNOPSIS
  Phase 1, step 05 (RUN ELEVATED, by the user): removes the PHP, Composer and dead
  entries from the SYSTEM PATH.

.DESCRIPTION
  Removes only these entries (case-insensitive, trailing backslash ignored), plus
  empty entries:
    C:\workbench\bin\php\php-8.3.36-Win32-vs16-x64
    C:\workbench\bin\php\php-8.2.35-Win32-vs16-x64   (if still present)
    C:\composer
    %TEMP%\PhpWebStudy-Data\env\nginx
    C:\Program Files\nodejs\            (if still present)
  Everything else keeps its order. The registry value kind found (REG_SZ or
  REG_EXPAND_SZ) is preserved and %VARS% are not expanded.

  Stops if any remaining entry contains php.exe or "php" in its path.
  -Apply refuses to run without elevation. Backup (JSON + reg export) goes to
  C:\workbench\data\backup\<timestamp>-05-system-path\.

.PARAMETER Undo
  Backup folder of a previous -Apply run: writes back the saved raw value and kind
  (only if the current value is the one this script wrote).

.EXAMPLE
  .\05-system-path-ADMIN.ps1
  .\05-system-path-ADMIN.ps1 -Apply
  .\05-system-path-ADMIN.ps1 -Undo C:\workbench\data\backup\<timestamp>-05-system-path -Apply
#>
[CmdletBinding()]
param(
    [switch]$Apply,
    [string]$Undo
)

. "$PSScriptRoot\_common.ps1"
Write-ModeBanner $Apply.IsPresent '05-system-path-ADMIN'
Write-Info ("Elevated: {0}" -f (Test-IsAdmin))
if ($Apply -and -not (Test-IsAdmin)) { Stop-Script 'Run this script from an elevated PowerShell (Run as administrator).' }

$current = Get-RegPath 'System'

# ---------------------------------------------------------------- undo
if ($Undo) {
    $a = Read-Json (Join-Path $Undo 'actions.json')
    if ($current.Raw -ne $a.after.raw) { Stop-Script 'The system PATH changed after 05 was applied. Restore by hand from the .reg file in the backup folder.' }
    Write-Section 'Undo: system PATH'
    Write-Info ("Kind: {0} -> {1}" -f $current.Kind, $a.before.kind)
    $i = 0
    foreach ($e in @($a.before.raw -split ';')) { $i++; Write-Mark '+' ("{0,2}. {1}" -f $i, $e) }
    if ($Apply) {
        $undoDir = New-BackupDir '05-system-path-undo'
        Save-Json $current (Join-Path $undoDir 'path-system.json')
        Set-RegPath 'System' @($a.before.raw -split ';') $a.before.kind
        Send-SettingChange
        Write-Mark 'v' 'System PATH restored.'
    }
    exit 0
}

# ---------------------------------------------------------------- plan
$rows = @()
$keep = @()
foreach ($e in $current.Entries) {
    $remove = ($e.Trim() -eq '')
    foreach ($r in $SystemPathRemovals) { if (Compare-PathEntry $e $r) { $remove = $true } }
    if ($remove) { $rows += [pscustomobject]@{ Mark = '-'; Entry = $e } }
    else { $rows += [pscustomobject]@{ Mark = '='; Entry = $e }; $keep += $e }
}
Write-Info ("Value kind: {0} (kept)" -f $current.Kind)
Write-PathList 'System PATH' $rows

foreach ($r in $SystemPathRemovals) {
    if (-not (Test-PathContains $current.Entries $r)) { Write-Mark '=' "Not present (nothing to do): $r" }
}

$otherPhp = @($keep | Where-Object { $_ -match '(?i)php' -or (Test-Path -LiteralPath (Join-Path $_ 'php.exe')) })
if ($otherPhp.Count -gt 0) {
    foreach ($o in $otherPhp) { Write-Mark '!' "Other PHP entry: $o" }
    Stop-Script 'The system PATH has other PHP entries. Ask before going on.' 2
}

$removed = @($rows | Where-Object { $_.Mark -eq '-' }).Count
Write-Section 'Result'
Write-Info ("{0} entries removed, {1} kept." -f $removed, $keep.Count)
Write-Info ("New value: {0}" -f ($keep -join ';'))

if (-not $Apply) { exit 0 }
if ($removed -eq 0) { Write-Mark '=' 'Nothing to change.'; exit 0 }

# ---------------------------------------------------------------- apply
$backup = New-BackupDir '05-system-path'
Save-Json $current (Join-Path $backup 'path-system.json')
$r = Invoke-Native -FilePath 'reg.exe' -Arguments @('export', ('HKLM\' + $SystemEnvSubKey), (Join-Path $backup 'env-system.reg'), '/y')
if ($r.ExitCode -ne 0) { Stop-Script "reg export failed: $($r.StdErr)" }

Set-RegPath 'System' $keep $current.Kind
$after = Get-RegPath 'System'
Save-Json ([ordered]@{
    script = '05-system-path-ADMIN'
    before = [ordered]@{ kind = $current.Kind; raw = $current.Raw }
    after  = [ordered]@{ kind = $after.Kind; raw = $after.Raw }
}) (Join-Path $backup 'actions.json')
Send-SettingChange

Write-Section 'Done'
Write-Mark 'v' ("System PATH updated ({0}). Backup: {1}" -f $after.Kind, $backup)
