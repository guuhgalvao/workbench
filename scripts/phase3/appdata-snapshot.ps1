<#
.SYNOPSIS
  Snapshots %APPDATA% and %LOCALAPPDATA% to check that Workbench writes
  nothing there.

.DESCRIPTION
  Read-only. -Out saves the first-level entries of both folders and every
  entry, up to 2 levels deep, whose name matches workbench, local.workbench
  or EBWebView (the default WebView2 folder). -Before/-After compares two
  snapshots and lists what appeared.

.EXAMPLE
  .\appdata-snapshot.ps1 -Out C:\workbench\tmp\appdata-before.json
  .\appdata-snapshot.ps1 -Before C:\workbench\tmp\appdata-before.json -After C:\workbench\tmp\appdata-after.json
#>
[CmdletBinding(DefaultParameterSetName = 'Save')]
param(
    [Parameter(ParameterSetName = 'Save', Mandatory = $true)][string]$Out,
    [Parameter(ParameterSetName = 'Compare', Mandatory = $true)][string]$Before,
    [Parameter(ParameterSetName = 'Compare', Mandatory = $true)][string]$After
)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'

$pattern = 'workbench|local\.workbench|EBWebView'
$roots = @($env:APPDATA, $env:LOCALAPPDATA)

if ($PSCmdlet.ParameterSetName -eq 'Save') {
    $top = foreach ($r in $roots) {
        Get-ChildItem -LiteralPath $r -Force -ErrorAction SilentlyContinue |
            ForEach-Object { $_.FullName }
    }
    $found = foreach ($r in $roots) {
        Get-ChildItem -LiteralPath $r -Force -Recurse -Depth 2 -ErrorAction SilentlyContinue |
            Where-Object { $_.Name -match $pattern } |
            ForEach-Object { $_.FullName }
    }
    $snap = [pscustomobject]@{
        taken   = (Get-Date).ToString('s')
        top     = @($top | Sort-Object)
        matches = @($found | Sort-Object)
    }
    $snap | ConvertTo-Json -Depth 3 | Out-File -LiteralPath $Out -Encoding utf8
    Write-Host ("Saved {0}: {1} first-level entries, {2} name match(es)." -f $Out, $snap.top.Count, $snap.matches.Count)
    foreach ($m in $snap.matches) { Write-Host "  match: $m" }
    return
}

$b = Get-Content -LiteralPath $Before -Raw | ConvertFrom-Json
$a = Get-Content -LiteralPath $After -Raw | ConvertFrom-Json
$newTop = @($a.top | Where-Object { $b.top -notcontains $_ })
$newMatches = @($a.matches | Where-Object { $b.matches -notcontains $_ })
Write-Host ("Before: {0}  After: {1}" -f $b.taken, $a.taken)
Write-Host ("New first-level entries: {0}" -f $newTop.Count)
foreach ($e in $newTop) { Write-Host "  + $e" }
Write-Host ("New entries named workbench/local.workbench/EBWebView: {0}" -f $newMatches.Count)
foreach ($e in $newMatches) { Write-Host "  + $e" }
if ($newMatches.Count -gt 0) { exit 1 }
