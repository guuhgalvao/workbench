<#
.SYNOPSIS
  Measures the opening time of the Workbench window and the memory with the
  window open, over several open/close cycles.

.DESCRIPTION
  Needs Workbench.exe running in the tray, with the window closed. Each cycle:
    1. starts a second copy, which opens the window of the first one;
    2. waits for the line the app appends to <root>\tmp\workbench-window.log
       when the page shows its first data (time since "open", in ms);
    3. waits -SettleSeconds and measures the memory with
       ..\phase3\measure-idle.ps1 (Workbench.exe + its WebView2 processes);
    4. closes the window with WM_CLOSE (the same message as the X button) and
       waits until no WebView2 of the Workbench is left.
  Prints each cycle and the medians. Writes nothing but what the app itself
  writes (the log line).

.EXAMPLE
  .\measure-window.ps1 -Cycles 3
#>
[CmdletBinding()]
param(
    [int]$Cycles = 3,
    [int]$SettleSeconds = 10,
    [string]$Exe = 'C:\workbench\Workbench.exe',
    [string]$Root = 'C:\workbench'
)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'

Add-Type -Namespace WbMeasure -Name Win -MemberDefinition @'
[DllImport("user32.dll")]
public static extern bool PostMessage(System.IntPtr hWnd, uint msg, System.IntPtr w, System.IntPtr l);
'@

$log = Join-Path $Root 'tmp\workbench-window.log'
$measure = Join-Path $PSScriptRoot '..\phase3\measure-idle.ps1'
$webviewDir = Join-Path $Root 'data\webview2'

function Get-Median([double[]]$values) {
    $s = @($values | Sort-Object)
    $m = [int][Math]::Floor($s.Count / 2)
    if ($s.Count % 2 -eq 1) { return $s[$m] }
    return ($s[$m - 1] + $s[$m]) / 2
}

function Get-LogLines {
    if (Test-Path $log) { return @(Get-Content $log) }
    return @()
}

# The window is found through the process (FindWindow may not see the
# desktop of the session from every shell). With the window closed, the main
# window of the process is a hidden one of the single-instance plugin.
function Get-MainWindow {
    $p = Get-Process Workbench -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($null -ne $p -and $p.MainWindowTitle -eq 'Workbench') { return $p.MainWindowHandle }
    return [IntPtr]::Zero
}

function Get-WebViewCount {
    @(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" |
        Where-Object { $_.CommandLine -and $_.CommandLine.IndexOf($webviewDir, [StringComparison]::OrdinalIgnoreCase) -ge 0 }).Count
}

if (-not (Get-Process Workbench -ErrorAction SilentlyContinue)) { throw 'Workbench.exe is not running.' }
if ((Get-MainWindow) -ne [IntPtr]::Zero) { throw 'Close the Workbench window first.' }

$results = @()
for ($i = 1; $i -le $Cycles; $i++) {
    $before = (Get-LogLines).Count
    Start-Process -FilePath $Exe -WorkingDirectory (Split-Path $Exe)
    $deadline = (Get-Date).AddSeconds(30)
    do {
        Start-Sleep -Milliseconds 200
        $lines = Get-LogLines
    } while ($lines.Count -le $before -and (Get-Date) -lt $deadline)
    if ($lines.Count -le $before) { throw "cycle ${i}: no new line in $log" }
    $ms = [int]([regex]::Match($lines[-1], 'open_ms=(\d+)').Groups[1].Value)

    Start-Sleep -Seconds $SettleSeconds
    $mem = & $measure -Label "cycle $i, window open" -Samples 3 -IntervalSeconds 2 6>$null

    $hwnd = Get-MainWindow
    if ($hwnd -eq [IntPtr]::Zero) { throw "cycle ${i}: window not found" }
    [void][WbMeasure.Win]::PostMessage($hwnd, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
    $deadline = (Get-Date).AddSeconds(30)
    while ((Get-WebViewCount) -gt 0 -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 500 }
    $left = Get-WebViewCount

    $row = [pscustomobject]@{
        Cycle        = $i
        OpenMs       = $ms
        Processes    = $mem.Processes
        WorkingSetMB = $mem.WorkingSetMB
        PrivateMB    = $mem.PrivateMB
        WebViewLeft  = $left
    }
    $row | Format-Table -AutoSize | Out-String | Write-Host
    $results += $row
    Start-Sleep -Seconds 3
}

[pscustomobject]@{
    Cycles             = $Cycles
    MedianOpenMs       = Get-Median ($results | ForEach-Object { $_.OpenMs })
    MedianWorkingSetMB = Get-Median ($results | ForEach-Object { $_.WorkingSetMB })
    MedianPrivateMB    = Get-Median ($results | ForEach-Object { $_.PrivateMB })
    WebViewLeftAfter   = ($results | Measure-Object WebViewLeft -Maximum).Maximum
}
