<#
.SYNOPSIS
  Phase 1, step 06: creates the bin\php\current junction and updates the USER PATH.

.DESCRIPTION
  Junction: creates bin\php\current.new -> bin\php\<Target>, then renames it to
  bin\php\current. Stops if "current" already exists and points elsewhere.
  Junctions do not need administrator rights.

  User PATH (HKCU\Environment\Path):
    + C:\workbench\bin\php\current and C:\workbench\bin\composer at the start
    ~ %APPDATA%\Composer\vendor\bin replaced by C:\workbench\data\composer\vendor\bin
      in the same position
    - C:\workbench\nvm and C:\workbench\nodejs, only while they are also in the
      system PATH
  Every other entry keeps its order. The value kind found is preserved.
  Backup: C:\workbench\data\backup\<timestamp>-06-user-path\.

.PARAMETER Target
  Version folder for the junction (default: the 8.3.36 NTS build).

.PARAMETER Undo
  Backup folder of a previous -Apply run: writes back the saved user PATH and moves
  the junction link (not its target) into the undo backup folder.

.EXAMPLE
  .\06-junction-user-path.ps1
  .\06-junction-user-path.ps1 -Apply
#>
[CmdletBinding()]
param(
    [switch]$Apply,
    [string]$Target,
    [string]$Undo
)

. "$PSScriptRoot\_common.ps1"
if (-not $Target) { $Target = $InitialTarget }
Write-ModeBanner $Apply.IsPresent '06-junction-user-path'

$userPath = Get-RegPath 'User'

# ---------------------------------------------------------------- undo
if ($Undo) {
    $a = Read-Json (Join-Path $Undo 'actions.json')
    Write-Section 'Undo'
    if ($userPath.Raw -ne $a.path.after.raw) { Stop-Script 'The user PATH changed after 06 was applied. Restore by hand from path-user.json in the backup folder.' }
    Write-Mark '~' ("User PATH -> saved value ({0})" -f $a.path.before.kind)
    $moveLink = $false
    if ($a.junction.created -and (Test-IsJunction $CurrentLink)) {
        $moveLink = $true
        Write-Mark '-' "$CurrentLink (link moved to the undo backup folder; the target is not touched)"
    }
    if ($Apply) {
        $undoDir = New-BackupDir '06-user-path-undo'
        Save-Json $userPath (Join-Path $undoDir 'path-user.json')
        Set-RegPath 'User' @($a.path.before.raw -split ';') $a.path.before.kind
        if ($moveLink) { [System.IO.Directory]::Move($CurrentLink, (Join-Path $undoDir 'current')) }
        Send-SettingChange
        Write-Mark 'v' 'Undo done.'
    }
    exit 0
}

# ---------------------------------------------------------------- junction plan
$targetDir = Join-Path $PhpDir $Target
Write-Section 'Junction'
if (-not (Test-Path -LiteralPath (Get-PhpExe $targetDir))) { Stop-Script "$targetDir\php.exe not found." }
if ($Target -notmatch '-nts-') { Stop-Script "$Target is not an NTS build." }
$createJunction = $true
if (Test-Path -LiteralPath $CurrentLink) {
    $now = Get-JunctionTarget $CurrentLink
    if ($null -eq $now) { Stop-Script "$CurrentLink exists and is not a junction." }
    if (-not (Compare-PathEntry $now $targetDir)) { Stop-Script "$CurrentLink already points to $now." }
    $createJunction = $false
    Write-Mark '=' "$CurrentLink -> $now (already in place)"
} else {
    Write-Mark '+' "$CurrentLink -> $targetDir"
}
$newLink = "$CurrentLink.new"
if (Test-Path -LiteralPath $newLink) { Stop-Script "$newLink exists (left over from an earlier run). Check it by hand." }

# ---------------------------------------------------------------- user PATH plan
$systemPath = Get-RegPath 'System'
$oldVendor = Join-Path $AppDataComposer 'vendor\bin'
$newVendor = Join-Path $ComposerHome 'vendor\bin'
$prepend = @($CurrentLink, $ComposerDir)
$dupes = @('C:\workbench\nvm', 'C:\workbench\nodejs')

$rows = @()
$entries = @()
foreach ($p in $prepend) {
    if (-not (Test-PathContains $userPath.Entries $p)) { $rows += [pscustomobject]@{ Mark = '+'; Entry = $p }; $entries += $p }
}
$hasNewVendor = Test-PathContains $userPath.Entries $newVendor
foreach ($e in $userPath.Entries) {
    if (Compare-PathEntry $e $oldVendor) {
        if ($hasNewVendor) { $rows += [pscustomobject]@{ Mark = '-'; Entry = $e } }
        else { $rows += [pscustomobject]@{ Mark = '~'; Entry = "$e  ->  $newVendor" }; $entries += $newVendor; $hasNewVendor = $true }
        continue
    }
    $isDupe = $false
    foreach ($d in $dupes) { if (Compare-PathEntry $e $d) { $isDupe = $true } }
    if ($isDupe) {
        if (Test-PathContains $systemPath.Entries $e) { $rows += [pscustomobject]@{ Mark = '-'; Entry = "$e  (also in the system PATH)" }; continue }
        Write-Mark '!' "$e is not in the system PATH: kept in the user PATH."
    }
    $rows += [pscustomobject]@{ Mark = '='; Entry = $e }
    $entries += $e
}
if (-not $hasNewVendor) { $rows += [pscustomobject]@{ Mark = '+'; Entry = $newVendor }; $entries += $newVendor }

Write-Info ("Value kind: {0} (kept)" -f $userPath.Kind)
Write-PathList 'User PATH' $rows
$newRaw = $entries -join ';'
$pathChanged = ($newRaw -ne $userPath.Raw)
Write-Section 'Result'
if ($pathChanged) { Write-Info "New value: $newRaw" } else { Write-Mark '=' 'User PATH already up to date.' }

if (-not $Apply) { exit 0 }
if (-not $pathChanged -and -not $createJunction) { Write-Mark '=' 'Nothing to change.'; exit 0 }

# ---------------------------------------------------------------- apply
$backup = New-BackupDir '06-user-path'
Save-Json $userPath (Join-Path $backup 'path-user.json')
$r = Invoke-Native -FilePath 'reg.exe' -Arguments @('export', 'HKCU\Environment', (Join-Path $backup 'env-user.reg'), '/y')
if ($r.ExitCode -ne 0) { Stop-Script "reg export failed: $($r.StdErr)" }

$actions = [ordered]@{
    script   = '06-junction-user-path'
    junction = [ordered]@{ path = $CurrentLink; target = $targetDir; created = $false }
    path     = [ordered]@{ before = [ordered]@{ kind = $userPath.Kind; raw = $userPath.Raw }; after = [ordered]@{ kind = $userPath.Kind; raw = $userPath.Raw } }
}

if ($createJunction) {
    New-Item -ItemType Junction -Path $newLink -Value $targetDir | Out-Null
    [System.IO.Directory]::Move($newLink, $CurrentLink)
    $check = Get-JunctionTarget $CurrentLink
    if ($null -eq $check -or -not (Compare-PathEntry $check $targetDir)) { Stop-Script "Junction check failed: $CurrentLink -> $check" }
    $actions.junction.created = $true
    Save-Json $actions (Join-Path $backup 'actions.json')
    Write-Mark 'v' "$CurrentLink -> $check"
}

if ($pathChanged) {
    Set-RegPath 'User' $entries $userPath.Kind
    $after = Get-RegPath 'User'
    $actions.path.after = [ordered]@{ kind = $after.Kind; raw = $after.Raw }
    Save-Json $actions (Join-Path $backup 'actions.json')
    Write-Mark 'v' ("User PATH updated ({0})." -f $after.Kind)
    Send-SettingChange
}
Save-Json $actions (Join-Path $backup 'actions.json')

Write-Section 'Done'
Write-Mark 'v' "Backup and undo info: $backup"
Write-Info 'Next: open a NEW terminal and run  .\04-validate-php.ps1 -Environment  and  where.exe php'
