<#
.SYNOPSIS
  Phase 1, step 07: moves Composer into C:\workbench and sets COMPOSER_HOME.

.DESCRIPTION
  1. Moves C:\composer to C:\workbench\bin\composer (a rename on the same volume).
  2. Sets HKCU\Environment\COMPOSER_HOME = C:\workbench\data\composer (REG_SZ).
  3. Moves every item of %APPDATA%\Composer (auth.json included) into
     C:\workbench\data\composer. The empty %APPDATA%\Composer folder is kept.
  4. Broadcasts the environment change.
  5. Checks the SHA-256 of every moved file, then runs "composer --version",
     "composer config --global home" and "composer global show" in a child
     process that already has the new PATH and COMPOSER_HOME.
  Needs 06 applied first (bin\php\current). Nothing is deleted.

.PARAMETER Undo
  Backup folder of a previous -Apply run: moves everything back and restores
  COMPOSER_HOME to its previous state.

.EXAMPLE
  .\07-composer.ps1
  .\07-composer.ps1 -Apply
#>
[CmdletBinding()]
param(
    [switch]$Apply,
    [string]$Undo
)

. "$PSScriptRoot\_common.ps1"
Write-ModeBanner $Apply.IsPresent '07-composer'

# ---------------------------------------------------------------- undo
if ($Undo) {
    $a = Read-Json (Join-Path $Undo 'actions.json')
    $moves = @($a.moves)
    [array]::Reverse($moves)
    Write-Section 'Undo'
    foreach ($m in $moves) {
        Write-Mark '~' "$($m.to) -> $($m.from)"
        if (-not (Test-Path -LiteralPath $m.to)) { Stop-Script "$($m.to) not found." }
        if (Test-Path -LiteralPath $m.from) { Stop-Script "$($m.from) already exists." }
    }
    if ($a.composerHome.before.exists) { Write-Mark '~' "COMPOSER_HOME -> $($a.composerHome.before.raw)" } else { Write-Mark '-' 'COMPOSER_HOME (removed)' }
    if ($Apply) {
        foreach ($m in $moves) { Move-Entry $m.to $m.from }
        if ($a.composerHome.before.exists) { Set-EnvValue 'User' 'COMPOSER_HOME' $a.composerHome.before.raw $a.composerHome.before.kind }
        else { Remove-EnvValue 'User' 'COMPOSER_HOME' }
        Send-SettingChange
        Write-Mark 'v' 'Undo done.'
    }
    exit 0
}

# ---------------------------------------------------------------- checks
$problems = @()
if (-not (Test-Path -LiteralPath $OldComposerDir)) { $problems += "$OldComposerDir not found." }
if (Test-Path -LiteralPath $ComposerDir) { $problems += "$ComposerDir already exists." }
if (-not (Test-IsJunction $CurrentLink)) { $problems += "$CurrentLink not found: apply 06 first." }
$ch = Get-EnvValue 'User' 'COMPOSER_HOME'
if ($ch.Exists -and -not (Compare-PathEntry $ch.Raw $ComposerHome)) { $problems += "COMPOSER_HOME is already set to $($ch.Raw)." }
$sysCh = Get-EnvValue 'System' 'COMPOSER_HOME'
if ($sysCh.Exists) { $problems += "COMPOSER_HOME is set in the system environment ($($sysCh.Raw))." }

$appItems = @()
if (Test-Path -LiteralPath $AppDataComposer) { $appItems = @(Get-ChildItem -LiteralPath $AppDataComposer -Force) }
foreach ($i in $appItems) {
    if (Test-Path -LiteralPath (Join-Path $ComposerHome $i.Name)) { $problems += "$ComposerHome\$($i.Name) already exists." }
}

# ---------------------------------------------------------------- plan
$moves = @()
$moves += [pscustomobject]@{ from = $OldComposerDir; to = $ComposerDir }
foreach ($i in $appItems) { $moves += [pscustomobject]@{ from = $i.FullName; to = (Join-Path $ComposerHome $i.Name) } }

Write-Section 'Moves'
foreach ($m in $moves) { Write-Mark '~' "$($m.from)  ->  $($m.to)" }
Write-Section 'Environment'
if ($ch.Exists) { Write-Mark '=' "COMPOSER_HOME = $($ch.Raw)" } else { Write-Mark '+' "HKCU COMPOSER_HOME = $ComposerHome (REG_SZ)" }
Write-Info "$AppDataComposer stays (empty)."

if ($problems.Count -gt 0) {
    Write-Section 'Problems'
    foreach ($p in $problems) { Write-Mark 'x' $p }
    Stop-Script 'Fix the problems above first.'
}
if (-not $Apply) { exit 0 }

# ---------------------------------------------------------------- apply
$backup = New-BackupDir '07-composer'
$inventory = [ordered]@{}
foreach ($m in $moves) {
    if ((Get-Item -LiteralPath $m.from -Force).PSIsContainer) { $inventory[$m.from] = Get-FileInventory $m.from }
    else { $inventory[$m.from] = @([pscustomobject]@{ Path = ''; Size = (Get-Item -LiteralPath $m.from -Force).Length; Sha256 = Get-Sha256 $m.from }) }
}
Save-Json $inventory (Join-Path $backup 'inventory-before.json')

$actions = [ordered]@{
    script = '07-composer'
    moves = @()
    composerHome = [ordered]@{ before = [ordered]@{ exists = $ch.Exists; raw = $ch.Raw; kind = $ch.Kind }; after = $ComposerHome }
}
if (-not (Test-Path -LiteralPath $ComposerHome)) { New-Item -ItemType Directory -Path $ComposerHome -Force | Out-Null }
foreach ($m in $moves) {
    Move-Entry $m.from $m.to
    $actions.moves += [ordered]@{ from = $m.from; to = $m.to }
    Save-Json $actions (Join-Path $backup 'actions.json')
    Write-Mark 'v' "moved: $($m.to)"
}

if (-not $ch.Exists) { Set-EnvValue 'User' 'COMPOSER_HOME' $ComposerHome 'String' }
Save-Json $actions (Join-Path $backup 'actions.json')
Send-SettingChange

Write-Section 'Hash check'
$bad = 0
foreach ($m in $moves) {
    foreach ($f in $inventory[$m.from]) {
        $p = $m.to
        if ($f.Path -ne '') { $p = Join-Path $m.to $f.Path }
        if (-not (Test-Path -LiteralPath $p) -or (Get-Sha256 $p) -ne $f.Sha256) { $bad++; Write-Mark 'x' "mismatch: $p" }
    }
}
if ($bad -gt 0) { Stop-Script "$bad file(s) do not match. Undo with: .\07-composer.ps1 -Undo $backup -Apply" }
Write-Mark 'v' 'All moved files match.'

Write-Section 'Composer check (new PATH and COMPOSER_HOME)'
$envOverride = @{
    PATH = ("{0};{1};{2};{3}" -f $CurrentLink, $ComposerDir, (Join-Path $ComposerHome 'vendor\bin'), [Environment]::GetEnvironmentVariable('PATH', 'Process'))
    COMPOSER_HOME = $ComposerHome
}
$bat = Join-Path $ComposerDir 'composer.bat'
foreach ($cmdArgs in @(@('--version'), @('config', '--global', 'home'), @('global', 'show', '--direct'))) {
    $r = Invoke-Native -FilePath 'cmd.exe' -Arguments (@('/c', $bat) + $cmdArgs + @('--no-ansi')) -Environment $envOverride
    $mark = 'v'
    if ($r.ExitCode -ne 0) { $mark = 'x' }
    Write-Mark $mark ("composer {0} (exit {1})" -f ($cmdArgs -join ' '), $r.ExitCode)
    foreach ($line in (($r.StdOut + $r.StdErr) -split "`r?`n")) { if ($line.Trim() -ne '') { Write-Info "    $line" } }
}

Write-Section 'Done'
Write-Mark 'v' "Backup and undo info: $backup"
Write-Info 'Next: open a NEW terminal and run  .\04-validate-php.ps1 -Environment -Composer'
