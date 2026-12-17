<#
.SYNOPSIS
  Phase 1, step 08: moves the old TS builds to C:\workbench\_archive\php-ts\.

.DESCRIPTION
  Moves every bin\php\php-*-Win32-*-x64 folder without "-nts-" (the TS builds).
  Stops if: the bin\php\current junction points to a TS build, the user or system
  PATH references one, a process is running from one, or the destination exists.
  Nothing is deleted.

.PARAMETER Undo
  Backup folder of a previous -Apply run: moves the folders back to bin\php.

.EXAMPLE
  .\08-archive-ts.ps1
  .\08-archive-ts.ps1 -Apply
#>
[CmdletBinding()]
param(
    [switch]$Apply,
    [string]$Undo
)

. "$PSScriptRoot\_common.ps1"
Write-ModeBanner $Apply.IsPresent '08-archive-ts'
$dest = Join-Path $ArchiveDir 'php-ts'

# ---------------------------------------------------------------- undo
if ($Undo) {
    $a = Read-Json (Join-Path $Undo 'actions.json')
    $moves = @($a.moves)
    [array]::Reverse($moves)
    Write-Section 'Undo'
    foreach ($m in $moves) {
        Write-Mark '~' "$($m.to) -> $($m.from)"
        if ($Apply) { Move-Entry $m.to $m.from }
    }
    exit 0
}

$tsDirs = @(Get-ChildItem -LiteralPath $PhpDir -Directory -Force | Where-Object {
    -not $_.LinkType -and $_.Name -match '^php-.+-Win32-(vc|vs)\d+-x64$' -and $_.Name -notmatch '-nts-'
} | Sort-Object Name)

Write-Section 'TS builds'
if ($tsDirs.Count -eq 0) { Write-Mark '=' 'No TS build left in bin\php.'; exit 0 }
foreach ($d in $tsDirs) { Write-Mark '~' ("{0}  ->  {1}" -f $d.FullName, (Join-Path $dest $d.Name)) }

$problems = @()
$current = Get-JunctionTarget $CurrentLink
$allPath = @((Get-RegPath 'User').Entries) + @((Get-RegPath 'System').Entries)
$procs = @(Get-Process | Where-Object { $_.Path } | Select-Object Name, Id, Path)
foreach ($d in $tsDirs) {
    $n = Get-NormalizedEntry $d.FullName
    if ($current -and ((Get-NormalizedEntry $current) -eq $n)) { $problems += "The junction points to $($d.Name)." }
    foreach ($e in $allPath) {
        $ne = Get-NormalizedEntry $e
        if ($ne -ne '' -and ($ne -eq $n -or $ne.StartsWith($n + '\'))) { $problems += "PATH entry references it: $e" }
    }
    foreach ($p in $procs) {
        if ((Get-NormalizedEntry $p.Path).StartsWith($n + '\')) { $problems += "Process running from it: $($p.Name) ($($p.Id)) $($p.Path)" }
    }
    if (Test-Path -LiteralPath (Join-Path $dest $d.Name)) { $problems += "Destination exists: $(Join-Path $dest $d.Name)" }
}
if ($problems.Count -gt 0) {
    Write-Section 'Problems'
    foreach ($p in $problems) { Write-Mark 'x' $p }
    Stop-Script 'Fix the problems above first.'
}
Write-Mark 'v' 'No junction, PATH entry or process uses these folders.'

if (-not $Apply) { exit 0 }

$backup = New-BackupDir '08-archive-ts'
$actions = [ordered]@{ script = '08-archive-ts'; moves = @() }
foreach ($d in $tsDirs) {
    $to = Join-Path $dest $d.Name
    Move-Entry $d.FullName $to
    $actions.moves += [ordered]@{ from = $d.FullName; to = $to }
    Save-Json $actions (Join-Path $backup 'actions.json')
    Write-Mark 'v' "moved: $to"
}

Write-Section 'Done'
Write-Mark 'v' "Undo info: $backup"
