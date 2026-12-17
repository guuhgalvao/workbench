<#
.SYNOPSIS
  Phase 9 (the user runs it): moves the projects of Laragon to the
  Workbench, C:\laragon\www\<project> -> C:\workbench\www\<project>.

.DESCRIPTION
  Each folder directly under -From is moved to -To with the same name, so
  its site keeps the same domain (<project>.test). Same disk: a move is a
  rename, instant, and nothing is copied or deleted. Files at the root of
  -From stay there (they go with C:\laragon to _archive).

  Per project, the move is refused (the others go on) when:
    - the destination already exists;
    - a file inside is open (an editor, a dev server, php artisan serve):
      close it and run again.
  -From and -To on different disks refuse the whole run.

  Before moving, each project is scanned (junctions and symlinks are never
  followed) for links whose target is an ABSOLUTE path inside the project,
  like public\storage of "php artisan storage:link" or the junctions of
  pnpm in node_modules. After the move they would point to the old place.
  -FixLinks recreates each of them pointing to the same place under the new
  folder (only the link is replaced, never its target). Links to outside
  the project are only listed.

  Docker: a project with docker-compose.yml / compose.yml keeps its
  containers bound to the old absolute paths; run "docker compose up -d"
  again in the new folder.

  Without -Apply it only shows the plan. The log of what moved goes to
  <root>\data\backup\<timestamp>-move-projects\moves.json (<root> is the
  parent of -To), and -Undo <that file> moves everything back.

.EXAMPLE
  .\move-projects.ps1
  .\move-projects.ps1 -FixLinks -Apply
  .\move-projects.ps1 -Only blog,bakery-cms -Apply
  .\move-projects.ps1 -Undo C:\workbench\data\backup\<timestamp>-move-projects\moves.json -Apply
#>
[CmdletBinding()]
param(
    [string]$From = 'C:\laragon\www',
    [string]$To = 'C:\workbench\www',
    [string[]]$Only,
    [switch]$FixLinks,
    [switch]$Apply,
    [string]$Undo
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$Utf8 = New-Object Text.UTF8Encoding $false
$SkipDirs = @('.git', 'vendor', '.idea', '.vscode')
$MaxDepth = 6

function Write-Mark([string]$Mark, [string]$Text) { Write-Host ("  [{0}] {1}" -f $Mark, $Text) }
function Stop-Script([string]$Message, [int]$Code = 1) {
    Write-Host ''
    Write-Host "STOP: $Message" -ForegroundColor Red
    exit $Code
}
function Get-Full([string]$Path) { return [IO.Path]::GetFullPath($Path).TrimEnd('\') }
function Test-Under([string]$Path, [string]$Dir) {
    $p = (Get-Full $Path).ToLowerInvariant()
    $d = (Get-Full $Dir).ToLowerInvariant()
    return ($p -eq $d) -or $p.StartsWith($d + '\')
}

# The links under $Dir (not followed), with their targets.
function Get-Links([string]$Dir) {
    $out = New-Object System.Collections.ArrayList
    $stack = New-Object System.Collections.Stack
    $stack.Push(@($Dir, 0))
    while ($stack.Count -gt 0) {
        $item = $stack.Pop()
        $d = [IO.DirectoryInfo]$item[0]
        $depth = $item[1]
        try { $children = $d.GetFileSystemInfos() } catch { continue }
        foreach ($c in $children) {
            $isLink = ($c.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0
            if ($isLink) {
                $target = $null
                $kind = 'link'
                try {
                    $gi = Get-Item -LiteralPath $c.FullName -Force
                    $kind = [string]$gi.LinkType
                    if ($gi.Target) { $target = [string](@($gi.Target)[0]) }
                } catch { }
                [void]$out.Add([pscustomobject]@{
                    Path = $c.FullName; Kind = $kind; Target = $target
                    IsDir = ($c -is [IO.DirectoryInfo])
                })
                continue
            }
            if ($c -is [IO.DirectoryInfo] -and $depth -lt $MaxDepth -and ($SkipDirs -notcontains $c.Name)) {
                if ($c.Name -eq 'node_modules') {
                    # Only its direct entries (pnpm links them); not deeper.
                    try {
                        foreach ($n in $c.GetFileSystemInfos()) {
                            if (($n.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) {
                                $t = $null; $k = 'link'
                                try { $g = Get-Item -LiteralPath $n.FullName -Force; $k = [string]$g.LinkType; if ($g.Target) { $t = [string](@($g.Target)[0]) } } catch { }
                                [void]$out.Add([pscustomobject]@{ Path = $n.FullName; Kind = $k; Target = $t; IsDir = $true })
                            }
                        }
                    } catch { }
                    continue
                }
                $stack.Push(@($c.FullName, ($depth + 1)))
            }
        }
    }
    return $out.ToArray()
}

# Recreates the link $Path (kind $Kind) to $Target; removes only the link.
function Set-Link([string]$Path, [string]$Kind, [string]$Target, [bool]$IsDir) {
    $gi = Get-Item -LiteralPath $Path -Force
    if (($gi.Attributes -band [IO.FileAttributes]::ReparsePoint) -eq 0) { throw "$Path is not a link" }
    if ($IsDir) { [IO.Directory]::Delete($Path, $false) } else { [IO.File]::Delete($Path) }
    $flag = '/J'
    if ($Kind -eq 'SymbolicLink') { if ($IsDir) { $flag = '/D' } else { $flag = '' } }
    $mk = @("/c", "mklink")
    if ($flag) { $mk += $flag }
    $mk += @("`"$Path`"", "`"$Target`"")
    $o = & cmd.exe $mk 2>&1
    if ($LASTEXITCODE -ne 0) { throw "mklink $flag `"$Path`" `"$Target`" failed: $o (a symlink needs Developer Mode or an elevated PowerShell)" }
}

function Get-Root { return (Split-Path -Parent (Get-Full $To)) }

function New-LogDir {
    $ts = Get-Date -Format 'yyyyMMdd-HHmmss'
    $base = Join-Path (Get-Root) 'data\backup'
    $dir = Join-Path $base "$ts-move-projects"
    $n = 2
    while (Test-Path -LiteralPath $dir) { $dir = Join-Path $base "$ts-move-projects-$n"; $n++ }
    New-Item -ItemType Directory -Path $dir -Force | Out-Null
    return $dir
}

# ------------------------------------------------------------------ undo
if ($Undo) {
    if (-not (Test-Path -LiteralPath $Undo)) { Stop-Script "$Undo not found." }
    $log = [IO.File]::ReadAllText($Undo) | ConvertFrom-Json
    Write-Host "Move back (from $Undo):"
    $plan = @()
    foreach ($m in @($log.moves)) {
        if (-not (Test-Path -LiteralPath $m.to)) { Write-Mark 'skip' "$($m.to) is not there"; continue }
        if (Test-Path -LiteralPath $m.from) { Write-Mark 'skip' "$($m.from) exists again"; continue }
        Write-Mark 'move' "$($m.to) -> $($m.from)"
        $plan += $m
    }
    if ($plan.Count -eq 0) { Write-Host 'Nothing to do.'; exit 0 }
    if (-not $Apply) { Write-Host ''; Write-Host 'Simulation: nothing was changed. Run again with -Apply to move them back.'; exit 0 }
    $failed = 0
    foreach ($m in $plan) {
        try {
            Move-Item -LiteralPath $m.to -Destination $m.from
            foreach ($l in @($m.links)) {
                if ($l.fixed) {
                    $p = Join-Path $m.from $l.relative
                    Set-Link $p $l.kind $l.oldTarget ([bool]$l.isDir)
                }
            }
            Write-Mark 'ok' "$($m.from)"
        } catch {
            Write-Mark 'FAIL' "$($m.to): $($_.Exception.Message)"
            $failed++
        }
    }
    if ($failed) { exit 1 }
    exit 0
}

# ------------------------------------------------------------------ plan
if (-not (Test-Path -LiteralPath $From)) { Stop-Script "$From not found." }
$fromRoot = [IO.Path]::GetPathRoot((Get-Full $From)).ToLowerInvariant()
$toRoot = [IO.Path]::GetPathRoot((Get-Full $To)).ToLowerInvariant()
if ($fromRoot -ne $toRoot) { Stop-Script "$From and $To are on different disks: a move would be a copy. Not done." }

Write-Host "From: $From"
Write-Host "To:   $To"
$items = Get-ChildItem -LiteralPath $From -Force
$dirs = @($items | Where-Object { $_.PSIsContainer -and (($_.Attributes -band [IO.FileAttributes]::ReparsePoint) -eq 0) })
$files = @($items | Where-Object { -not $_.PSIsContainer })
if ($Only) { $dirs = @($dirs | Where-Object { $Only -contains $_.Name }) }

$plan = @()
$docker = @()
foreach ($d in $dirs) {
    $dest = Join-Path $To $d.Name
    if (Test-Path -LiteralPath $dest) {
        Write-Mark 'skip' "$($d.Name): $dest already exists"
        continue
    }
    $links = @(Get-Links $d.FullName)
    $inside = @()
    foreach ($l in $links) {
        $abs = $l.Target -and [IO.Path]::IsPathRooted($l.Target)
        # GetFullPath gives the same form (long names) on both sides.
        $rel = (Get-Full $l.Path).Substring((Get-Full $d.FullName).Length).TrimStart('\')
        if ($abs -and (Test-Under $l.Target $d.FullName)) {
            $newTarget = Join-Path $dest ((Get-Full $l.Target).Substring((Get-Full $d.FullName).Length).TrimStart('\'))
            $inside += [pscustomobject]@{ relative = $rel; kind = $l.Kind; oldTarget = $l.Target; newTarget = $newTarget; isDir = $l.IsDir; fixed = $false }
        } elseif ($l.Target) {
            Write-Mark 'link' "$($d.Name)\$rel -> $($l.Target) (outside the project: stays as it is)"
        }
    }
    Write-Mark 'move' "$($d.Name)"
    foreach ($l in $inside) {
        Write-Mark ' fix' ("{0}\{1} ({2}) -> {3}{4}" -f $d.Name, $l.relative, $l.kind, $l.newTarget, $(if ($FixLinks) { '' } else { '   (needs -FixLinks)' }))
    }
    foreach ($c in @('docker-compose.yml', 'docker-compose.yaml', 'compose.yml', 'compose.yaml')) {
        if (Test-Path -LiteralPath (Join-Path $d.FullName $c)) { $docker += $d.Name; break }
    }
    $plan += [pscustomobject]@{ name = $d.Name; from = $d.FullName; to = $dest; links = $inside }
}
foreach ($f in $files) { Write-Mark 'stay' "$($f.Name) (a file at the root of $From)" }
if ($docker.Count) {
    Write-Host ''
    Write-Host ("Docker: {0} - run 'docker compose up -d' in the new folder after the move." -f ($docker -join ', '))
}
Write-Host ''
Write-Host ("{0} project(s) to move." -f $plan.Count)
if ($plan.Count -eq 0) { exit 0 }
if (-not $Apply) {
    Write-Host ''
    Write-Host 'Simulation: nothing was changed. Run again with -Apply (and -FixLinks for the links above).'
    exit 0
}

# ------------------------------------------------------------------ apply
if (-not (Test-Path -LiteralPath $To)) { New-Item -ItemType Directory -Path $To -Force | Out-Null }
$logDir = New-LogDir
$done = @()
$failed = 0
foreach ($p in $plan) {
    try {
        Move-Item -LiteralPath $p.from -Destination $p.to
    } catch {
        Write-Mark 'FAIL' ("{0}: {1} (close what has a file of it open and run again)" -f $p.name, $_.Exception.Message)
        $failed++
        continue
    }
    if ($FixLinks) {
        foreach ($l in $p.links) {
            try {
                Set-Link (Join-Path $p.to $l.relative) $l.kind $l.newTarget $l.isDir
                $l.fixed = $true
            } catch {
                Write-Mark 'warn' ("{0}\{1}: {2}" -f $p.name, $l.relative, $_.Exception.Message)
            }
        }
    }
    Write-Mark 'ok' $p.name
    $done += $p
    $json = (@{ from = (Get-Full $From); to = (Get-Full $To); moves = $done } | ConvertTo-Json -Depth 6)
    [IO.File]::WriteAllText((Join-Path $logDir 'moves.json'), $json, $Utf8)
}
Write-Host ''
Write-Host ("Moved: {0}. Failed: {1}." -f $done.Count, $failed)
if ($done.Count) {
    Write-Host "Log: $(Join-Path $logDir 'moves.json')"
    Write-Host "To undo: .\move-projects.ps1 -Undo `"$(Join-Path $logDir 'moves.json')`" -Apply"
}
if ($failed) { exit 1 }
exit 0
