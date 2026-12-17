<#
.SYNOPSIS
  Writes the release notes of a tag from the Conventional Commit subjects
  since the previous tag.

.EXAMPLE
  .\scripts\release\notes.ps1 -Tag v0.15.0 -Out notes.md
  .\scripts\release\notes.ps1 -Tag HEAD            # preview, printed
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Tag,
    [string]$Out
)

$ErrorActionPreference = 'Stop'

# The previous tag reachable from this one; none means the whole history.
# (Windows PowerShell 5.1 turns a native command's stderr into an error under
# 'Stop', so the expected "no names found" is read under 'Continue'.)
$ErrorActionPreference = 'Continue'
# A final release lists everything since the previous final one: its own
# pre-releases (v0.23.0-rc.1) do not cut the list.
$exclude = @()
if ($Tag -notmatch '-') { $exclude = @('--exclude', '*-*') }
$previous = & git describe --tags --abbrev=0 @exclude "${Tag}^" 2>$null
if ($LASTEXITCODE -ne 0) { $previous = $null }
$ErrorActionPreference = 'Stop'
$range = if ($previous) { "${previous}..${Tag}" } else { $Tag }

$lines = & git log --no-merges --format='%h%x09%s' $range
if ($LASTEXITCODE -ne 0) { throw "git log failed for ${range}" }

$sections = [ordered]@{
    'feat'     = 'Features'
    'fix'      = 'Fixes'
    'perf'     = 'Performance'
    'refactor' = 'Refactoring'
    'test'     = 'Tests'
    'docs'     = 'Documentation'
    'build'    = 'Build'
    'ci'       = 'CI'
    'chore'    = 'Chores'
    'other'    = 'Other changes'
}
$groups = @{}
foreach ($k in $sections.Keys) { $groups[$k] = New-Object System.Collections.Generic.List[string] }
$breaking = New-Object System.Collections.Generic.List[string]

foreach ($line in @($lines)) {
    if (-not $line) { continue }
    $hash, $subject = $line -split "`t", 2
    $m = [regex]::Match($subject, '^(?<type>[a-z]+)(\((?<scope>[^)]+)\))?(?<bang>!)?:\s*(?<desc>.+)$')
    if ($m.Success) {
        $type = $m.Groups['type'].Value
        $desc = $m.Groups['desc'].Value
        if ($m.Groups['scope'].Success) { $desc = "**$($m.Groups['scope'].Value):** $desc" }
        if (-not $groups.ContainsKey($type)) { $type = 'other' }
        if ($m.Groups['bang'].Success) { $breaking.Add("- $desc ($hash)") }
    }
    else {
        $type = 'other'
        $desc = $subject
    }
    $groups[$type].Add("- $desc ($hash)")
}

$sb = New-Object System.Text.StringBuilder
if ($previous) { [void]$sb.AppendLine("Changes since ${previous}.") } else { [void]$sb.AppendLine("First release: every change so far.") }
[void]$sb.AppendLine()
if ($breaking.Count -gt 0) {
    [void]$sb.AppendLine("## Breaking changes")
    $breaking | ForEach-Object { [void]$sb.AppendLine($_) }
    [void]$sb.AppendLine()
}
foreach ($k in $sections.Keys) {
    if ($groups[$k].Count -eq 0) { continue }
    [void]$sb.AppendLine("## $($sections[$k])")
    $groups[$k] | ForEach-Object { [void]$sb.AppendLine($_) }
    [void]$sb.AppendLine()
}
[void]$sb.AppendLine("Check the downloads with ``SHA256SUMS`` (``Get-FileHash <file> -Algorithm SHA256``).")

if ($Out) {
    [IO.File]::WriteAllText($Out, $sb.ToString(), (New-Object System.Text.UTF8Encoding($false)))
    Write-Host "Notes written to ${Out} ($(@($lines).Count) commits, range ${range})."
}
else {
    $sb.ToString()
}
