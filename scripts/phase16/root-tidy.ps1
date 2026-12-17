<#
.SYNOPSIS
  Phase 16 (part 2): tidies the root of the Workbench. Only moves, never
  deletes.

.DESCRIPTION
  - heidiSQL.config.txt          -> _archive\heidisql\heidiSQL.config.txt
  - tools\ (Cmder, unused)       -> _archive\tools\
  - _archive\wb-exe-* and _archive\workbench-exe-* (the executables kept
    at each phase)               -> _archive\builds\

  Simulation by default; -Apply moves and writes the list of what moved to
  data\backup\<ts>-root-tidy\moves.json; -Undo <moves.json> moves it back.
  Refuses a destination that exists. Nothing here needs administrator.

.EXAMPLE
  powershell -File scripts\phase16\root-tidy.ps1
  powershell -File scripts\phase16\root-tidy.ps1 -Apply
  powershell -File scripts\phase16\root-tidy.ps1 -Undo C:\workbench\data\backup\20261204-120000-root-tidy\moves.json -Apply
#>
[CmdletBinding()]
param(
    [string]$Root = 'C:\workbench',
    [switch]$Apply,
    [string]$Undo
)

$ErrorActionPreference = 'Stop'

function Test-Entry([string]$Path) {
    return (Test-Path -LiteralPath $Path)
}

function Move-Entry([string]$From, [string]$To) {
    $parent = Split-Path -Parent $To
    if (-not (Test-Path -LiteralPath $parent)) {
        New-Item -ItemType Directory -Path $parent | Out-Null
    }
    if (Test-Path -LiteralPath $From -PathType Container) {
        [System.IO.Directory]::Move($From, $To)
    } else {
        [System.IO.File]::Move($From, $To)
    }
}

function Get-Plan {
    $moves = @()
    $archive = Join-Path $Root '_archive'
    $heidi = Join-Path $Root 'heidiSQL.config.txt'
    if (Test-Entry $heidi) {
        $moves += [pscustomobject]@{ from = $heidi; to = (Join-Path $archive 'heidisql\heidiSQL.config.txt') }
    }
    $tools = Join-Path $Root 'tools'
    if (Test-Entry $tools) {
        $moves += [pscustomobject]@{ from = $tools; to = (Join-Path $archive 'tools') }
    }
    if (Test-Entry $archive) {
        Get-ChildItem -LiteralPath $archive -Directory |
            Where-Object { $_.Name -match '^(wb|workbench)-exe-' } |
            Sort-Object Name |
            ForEach-Object {
                $moves += [pscustomobject]@{ from = (Join-Path $archive $_.Name); to = (Join-Path $archive ('builds\' + $_.Name)) }
            }
    }
    return ,$moves
}

function Get-Relative([string]$Path) {
    if ($Path.StartsWith($Root + '\', [System.StringComparison]::OrdinalIgnoreCase)) {
        return $Path.Substring($Root.Length + 1)
    }
    return $Path
}

function Write-Moves($moves, [string]$Title, [switch]$Back) {
    Write-Host $Title
    foreach ($m in $moves) {
        $flag = ''
        if (Test-Entry $m.to) { $flag = '   ! exists' }
        if ($Back -and -not (Test-Entry $m.from)) { $flag = '   ! gone' }
        Write-Host ("  {0} -> {1}{2}" -f (Get-Relative $m.from), (Get-Relative $m.to), $flag)
    }
}

function Invoke-Moves($moves, [string]$Journal) {
    $done = @()
    foreach ($m in $moves) {
        try {
            Move-Entry $m.from $m.to
            $done += $m
        } catch {
            Write-Host ("Stopped at {0}: {1}" -f $m.from, $_.Exception.Message)
            break
        }
        if ($Journal) {
            ConvertTo-Json -InputObject @($done) | Set-Content -LiteralPath $Journal -Encoding ASCII
        }
    }
    return ,$done
}

if (-not (Test-Path -LiteralPath $Root -PathType Container)) {
    throw "Root not found: $Root"
}
$Root = (Resolve-Path -LiteralPath $Root).Path.TrimEnd('\')

if ($Undo) {
    # Windows PowerShell 5.1 returns a JSON array as one object: unroll it.
    $parsed = Get-Content -LiteralPath $Undo -Raw | ConvertFrom-Json
    $list = @($parsed | ForEach-Object { $_ })
    [array]::Reverse($list)
    $back = @()
    foreach ($m in $list) {
        $back += [pscustomobject]@{ from = $m.to; to = $m.from }
    }
    $ready = @($back | Where-Object { (Test-Entry $_.from) -and -not (Test-Entry $_.to) })
    Write-Moves $back 'Back to where they were:' -Back
    if ($ready.Count -lt $back.Count) {
        Write-Host ('{0} item(s) cannot go back (gone, or the old place is taken).' -f ($back.Count - $ready.Count))
    }
    if (-not $Apply) {
        Write-Host 'Simulation: nothing was moved. Run again with -Apply.'
        exit 0
    }
    $done = Invoke-Moves $ready $null
    Write-Host ('Moved back {0} item(s).' -f $done.Count)
    if ($done.Count -lt $ready.Count) { exit 1 }
    exit 0
}

$plan = Get-Plan
if ($plan.Count -eq 0) {
    Write-Host 'Nothing to do: the root is already tidy.'
    exit 0
}
Write-Moves $plan 'Moves (nothing is deleted):'
$taken = @($plan | Where-Object { Test-Entry $_.to })
if ($taken.Count -gt 0) {
    Write-Host 'Refused: a destination exists. Move it aside by hand first.'
    exit 1
}
if (-not $Apply) {
    Write-Host 'Simulation: nothing was moved. Run again with -Apply.'
    exit 0
}
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$dir = Join-Path $Root ("data\backup\{0}-root-tidy" -f $stamp)
New-Item -ItemType Directory -Path $dir -Force | Out-Null
$journal = Join-Path $dir 'moves.json'
$done = Invoke-Moves $plan $journal
Write-Host ('Moved {0} of {1} item(s). The list is in {2}' -f $done.Count, $plan.Count, $journal)
Write-Host ('To undo: powershell -File scripts\phase16\root-tidy.ps1 -Root "{0}" -Undo "{1}" -Apply' -f $Root, $journal)
if ($done.Count -lt $plan.Count) { exit 1 }
exit 0
