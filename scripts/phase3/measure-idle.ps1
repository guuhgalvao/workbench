<#
.SYNOPSIS
  Measures the memory of a running Workbench.exe and its WebView2 processes.

.DESCRIPTION
  Read-only. Finds Workbench.exe, every descendant process (by
  ParentProcessId) and every msedgewebview2.exe whose command line uses the
  Workbench WebView2 folder. Prints the count, the working set and the private
  bytes of each process and the total, for several samples, then the median
  of the totals.

.EXAMPLE
  .\measure-idle.ps1 -Label "A: idle, window never opened"
#>
[CmdletBinding()]
param(
    [string]$Label = 'sample',
    [int]$Samples = 3,
    [int]$IntervalSeconds = 5,
    [string]$WebViewDir = 'C:\workbench\data\webview2'
)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'

function Get-WorkbenchProcesses {
    $all = @(Get-CimInstance Win32_Process)
    $roots = @($all | Where-Object { $_.Name -eq 'Workbench.exe' })
    if ($roots.Count -eq 0) { throw 'Workbench.exe is not running.' }

    $ids = New-Object 'System.Collections.Generic.HashSet[uint32]'
    foreach ($r in $roots) { [void]$ids.Add([uint32]$r.ProcessId) }
    do {
        $added = $false
        foreach ($p in $all) {
            if ($ids.Contains([uint32]$p.ParentProcessId) -and -not $ids.Contains([uint32]$p.ProcessId)) {
                [void]$ids.Add([uint32]$p.ProcessId)
                $added = $true
            }
        }
    } while ($added)
    foreach ($p in $all) {
        if ($p.Name -eq 'msedgewebview2.exe' -and $p.CommandLine -and
            $p.CommandLine.IndexOf($WebViewDir, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
            [void]$ids.Add([uint32]$p.ProcessId)
        }
    }
    $all | Where-Object { $ids.Contains([uint32]$_.ProcessId) }
}

function Get-Median([double[]]$values) {
    $s = @($values | Sort-Object)
    if ($s.Count -eq 0) { return 0 }
    $m = [int][Math]::Floor($s.Count / 2)
    if ($s.Count % 2 -eq 1) { return $s[$m] }
    return ($s[$m - 1] + $s[$m]) / 2
}

$mb = 1MB
$totalsWs = @()
$totalsPriv = @()
$counts = @()
for ($i = 1; $i -le $Samples; $i++) {
    $rows = foreach ($p in Get-WorkbenchProcesses) {
        $gp = Get-Process -Id $p.ProcessId -ErrorAction SilentlyContinue
        if ($null -eq $gp) { continue }
        [pscustomobject]@{
            Pid        = $p.ProcessId
            Name       = $p.Name
            WorkingSet = [Math]::Round($gp.WorkingSet64 / $mb, 1)
            Private    = [Math]::Round($gp.PrivateMemorySize64 / $mb, 1)
        }
    }
    $rows = @($rows)
    $ws = ($rows | Measure-Object WorkingSet -Sum).Sum
    $priv = ($rows | Measure-Object Private -Sum).Sum
    if ($null -eq $ws) { $ws = 0 }
    if ($null -eq $priv) { $priv = 0 }
    $webviews = @($rows | Where-Object { $_.Name -eq 'msedgewebview2.exe' }).Count
    Write-Host ("[{0}] sample {1}/{2}: {3} process(es), {4} msedgewebview2, working set {5} MB, private {6} MB" -f
        $Label, $i, $Samples, $rows.Count, $webviews, $ws, $priv)
    $rows | Format-Table -AutoSize | Out-String | Write-Host
    $totalsWs += $ws
    $totalsPriv += $priv
    $counts += $rows.Count
    if ($i -lt $Samples) { Start-Sleep -Seconds $IntervalSeconds }
}

[pscustomobject]@{
    Label             = $Label
    Processes         = Get-Median $counts
    WorkingSetMB      = Get-Median $totalsWs
    PrivateMB         = Get-Median $totalsPriv
}
