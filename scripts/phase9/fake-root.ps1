<#
.SYNOPSIS
  Fake Workbench root for the phase 9 tests (Nginx, the PHP groups, the
  sites, HTTPS), with the real download of Nginx and high ports, without
  touching C:\workbench\bin, C:\laragon, the hosts file, the certificate
  store of Windows or the real environment.

.DESCRIPTION
  Setup creates %TEMP%\workbench-tests\phase9 with:
    - bin\php: COPIES of two PHP builds of C:\workbench\bin\php (the newest
      8.4 and 8.5), their php.ini pointing to the fake root, and the
      junction bin\php\current -> the 8.4;
    - bin\wb, Workbench.exe (copies of target\release), etc\php\profile.json
      and etc\ssl\cacert.pem (copies), tmp and data;
    - data\settings.json with high ports: HTTP 47080, HTTPS 47443, the PHP
      groups from 47000 (8.4: 47084, 8.5: 47085), MySQL 47306, Mailpit
      47025/47825 (never 80, 443, 3306, 1025 or 8025);
    - www\alpha, www\beta (public\index.php prints PHP_VERSION and sleeps
      with ?sleep=N) and www\gamma (static, no PHP);
    - fake keys HKCU\Software\WorkbenchTest\phase9\{Environment,
      SystemEnvironment,Run}.

  Scenario runs the acceptance criteria with wb.exe. REAL download: Nginx
  (the newest stable, about 3 MB, from nginx.org/download/).
    1. installs Nginx (size of the listing, SHA-256 to the manifest) and
       integrates the fake environment (junction bin\nginx\current);
    2. nginx -t of the generated configuration (the real nginx.exe);
    3. wb ssl init: a CA of the fake root and the certificates (the CA is
       NOT trusted in Windows: wb site check uses it directly);
    4. beta pinned to PHP 8.5;
    5. wb service start nginx: the tray of the fake root starts the groups
       php-8.4 and php-8.5, then Nginx;
    6. wb site check: alpha answers PHP 8.4, beta PHP 8.5, gamma without PHP,
       over HTTPS checked against the CA;
    7. a long request on alpha (curl, 8 s) while beta goes back to 8.4: the
       group 8.5 stops after the reload, and the request on alpha ends well;
    8. a broken rule (etc\nginx\extra\alpha.conf): nginx -t refuses it and
       etc\nginx does not change;
    9. Workbench.exe killed (taskkill /F): no nginx.exe nor php-cgi.exe of
       the fake root left;
   10. a listener on 47080: the start of Nginx is refused and names it;
   11. Nginx stops cleanly (Global\ngx_quit_<pid>, not forced), and the
       doctor.

  Quit the Workbench of the tray before the Scenario and Launch: a second
  copy only focuses the first. Run everything in your own PowerShell.

  Launch starts Workbench.exe against the root and the keys.
  Wb runs wb.exe against the root and the keys (-WbArgs).
  Cleanup ends the processes of the fake root, sends it to the Recycle Bin
  and removes the fake keys.

  Without -Apply, Setup, Scenario and Cleanup only print what they would do.

.EXAMPLE
  .\fake-root.ps1 -Action Setup -Apply
  .\fake-root.ps1 -Action Scenario -Apply
  .\fake-root.ps1 -Action Wb -WbArgs site,list
  .\fake-root.ps1 -Action Launch
  .\fake-root.ps1 -Action Cleanup -Apply
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidateSet('Setup', 'Scenario', 'Launch', 'Wb', 'Cleanup')]
    [string]$Action,
    [string]$Exe = '',
    [string]$WbExe = '',
    [string[]]$WbArgs = @(),
    [switch]$Apply
)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'

if (-not $Exe) { $Exe = Join-Path $PSScriptRoot '..\..\target\release\Workbench.exe' }
if (-not $WbExe) { $WbExe = Join-Path $PSScriptRoot '..\..\target\release\wb.exe' }

$Temp = (Get-Item -LiteralPath $env:TEMP).FullName
$Root = Join-Path $Temp 'workbench-tests\phase9'
$KeyBase = 'Software\WorkbenchTest\phase9'
$RealRoot = 'C:\workbench'
$HttpPort = 47080
$HttpsPort = 47443
$PhpBase = 47000
$Utf8 = New-Object System.Text.UTF8Encoding $false

function Get-KeyArgs {
    @('--root', $Root, '--user-env-key', "HKCU\$KeyBase\Environment", '--system-env-key', "HKCU\$KeyBase\SystemEnvironment", '--run-key', "HKCU\$KeyBase\Run")
}

function Set-Value([string]$Sub, [string]$Name, [string]$Value, [string]$Kind = 'String') {
    $k = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$KeyBase\$Sub")
    try { $k.SetValue($Name, $Value, [Microsoft.Win32.RegistryValueKind]$Kind) }
    finally { $k.Close() }
}

function Invoke-NativeText([scriptblock]$Block) {
    $old = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        & $Block 2>&1 | ForEach-Object {
            if ($_ -is [System.Management.Automation.ErrorRecord]) { $_.Exception.Message } else { "$_" }
        }
    } finally { $ErrorActionPreference = $old }
}

# Output captured; the exit code is checked (lesson of phase 8).
function Invoke-Wb([string[]]$WbArguments, [switch]$AllowFail, [switch]$ExpectFail) {
    $wbPath = (Resolve-Path $WbExe).Path
    Write-Output "> wb $($WbArguments -join ' ')"
    $keyArgs = Get-KeyArgs
    Invoke-NativeText { & $wbPath @keyArgs @WbArguments }
    $code = $LASTEXITCODE
    if ($ExpectFail) {
        if ($code -eq 0) { throw "wb should have failed, and exited with 0" }
        Write-Output "  (failed as expected, exit $code)"
        return
    }
    if ($code -ne 0 -and -not $AllowFail) { throw "wb exited with $code" }
}

function Get-RootProcesses {
    Get-Process nginx, php-cgi, Workbench -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -and $_.Path.StartsWith($Root, [StringComparison]::OrdinalIgnoreCase) }
}

# Windows PowerShell 5.1 does not quote the arguments of Start-Process: the
# root has a space (C:\Users\<name with space>\...), so every value with a
# space is quoted here.
function ConvertTo-ArgText([string[]]$Values) {
    ($Values | ForEach-Object {
        if ($_ -match '[\s"]') { '"' + ($_ -replace '"', '\"') + '"' } else { $_ }
    }) -join ' '
}

function Get-NewestBuild([string]$Line) {
    Get-ChildItem "$RealRoot\bin\php" -Directory -Filter "php-$Line.*-nts-*" |
        Where-Object { -not ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) } |
        Sort-Object { [version](($_.Name -replace '^php-([0-9.]+).*$', '$1')) } |
        Select-Object -Last 1
}

$IndexPhp = @'
<?php
if (isset($_GET['sleep'])) { sleep((int) $_GET['sleep']); }
header('Content-Type: text/plain');
echo 'PHP ', PHP_VERSION, ' at ', $_SERVER['HTTP_HOST'] ?? '?', "\n";
'@

switch ($Action) {
    'Setup' {
        $b84 = Get-NewestBuild '8.4'
        $b85 = Get-NewestBuild '8.5'
        Write-Output "Folder: $Root"
        Write-Output "  bin\php: copies of $($b84.Name) and $($b85.Name) (php.ini pointing to the fake root); current -> 8.4"
        Write-Output '  bin\wb, Workbench.exe, etc (profile.json, cacert.pem), tmp, data'
        Write-Output "  data\settings.json: HTTP $HttpPort, HTTPS $HttpsPort, PHP groups from $PhpBase"
        Write-Output '  www\alpha, www\beta (public\index.php), www\gamma (static)'
        Write-Output "Keys: HKCU\$KeyBase"
        if (-not $Apply) { Write-Output 'Simulation: nothing was written. Run again with -Apply.'; return }
        if (Test-Path $Root) { throw "$Root already exists: run Cleanup first." }
        if (-not $b84 -or -not $b85) { throw 'No PHP 8.4 or 8.5 in C:\workbench\bin\php to copy.' }
        New-Item -ItemType Directory -Force "$Root\bin\php", "$Root\bin\wb", "$Root\etc\php", "$Root\etc\ssl", "$Root\tmp", "$Root\data", "$Root\www" | Out-Null
        $fakeSlash = $Root.Replace('\', '/')
        foreach ($b in @($b84, $b85)) {
            $dest = "$Root\bin\php\$($b.Name)"
            $null = robocopy $b.FullName $dest /E /COPY:DT /R:1 /W:1 /NFL /NDL /NJH /NJS /NP
            if ($LASTEXITCODE -ge 8) { throw "robocopy failed ($LASTEXITCODE)" }
            $ini = "$dest\php.ini"
            $text = [IO.File]::ReadAllText($ini)
            $text = $text.Replace('C:/workbench/', "$fakeSlash/").Replace('C:\workbench\', "$Root\")
            [IO.File]::WriteAllText($ini, $text, $Utf8)
        }
        cmd /c mklink /J "$Root\bin\php\current" "$Root\bin\php\$($b84.Name)" | Out-Null
        Copy-Item "$RealRoot\etc\php\profile.json" "$Root\etc\php\profile.json"
        Copy-Item "$RealRoot\etc\ssl\cacert.pem" "$Root\etc\ssl\cacert.pem"
        Copy-Item (Resolve-Path $Exe).Path "$Root\Workbench.exe"
        Copy-Item (Resolve-Path $WbExe).Path "$Root\bin\wb\wb.exe"
        $settings = "{`n  `"schemaVersion`": 1,`n  `"accent`": `"brand`",`n  `"services`": {`n    `"mysql`": { `"autostart`": false, `"port`": 47306 },`n    `"mailpit`": { `"autostart`": false, `"smtpPort`": 47025, `"httpPort`": 47825 }`n  },`n  `"web`": { `"httpPort`": $HttpPort, `"httpsPort`": $HttpsPort, `"phpPortBase`": $PhpBase, `"phpChildren`": 4, `"phpMaxRequests`": 500 }`n}`n"
        [IO.File]::WriteAllText("$Root\data\settings.json", $settings, $Utf8)
        foreach ($s in @('alpha', 'beta')) {
            New-Item -ItemType Directory -Force "$Root\www\$s\public" | Out-Null
            [IO.File]::WriteAllText("$Root\www\$s\public\index.php", $IndexPhp, $Utf8)
        }
        New-Item -ItemType Directory -Force "$Root\www\gamma" | Out-Null
        [IO.File]::WriteAllText("$Root\www\gamma\index.html", "<h1>gamma</h1>`n", $Utf8)
        Set-Value 'Environment' 'Path' (@("$Root\bin\wb", "$Root\bin\php\current", 'C:\Users\fake\bin') -join ';')
        Set-Value 'SystemEnvironment' 'Path' 'C:\Windows\System32;C:\Windows'
        [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$KeyBase\Run").Close()
        Write-Output 'Done.'
    }
    'Scenario' {
        Write-Output "Root: $Root. REAL download: Nginx (nginx.org, about 3 MB)."
        if (-not $Apply) { Write-Output 'Simulation: nothing was run. Run again with -Apply.'; return }
        if (-not (Test-Path $Root)) { throw "$Root does not exist: run Setup first." }
        if (Get-Process Workbench -ErrorAction SilentlyContinue | Where-Object { -not $_.Path.StartsWith($Root, [StringComparison]::OrdinalIgnoreCase) }) {
            throw 'The Workbench of the tray is running: quit it first (a second copy only focuses the first).'
        }
        $curl = Join-Path $env:SystemRoot 'System32\curl.exe'

        Write-Output "`n== 1. Install Nginx and integrate (fake keys)"
        Invoke-Wb @('nginx', 'available', '--refresh')
        if (Get-ChildItem "$Root\bin\nginx" -Directory -Filter 'nginx-*' -ErrorAction SilentlyContinue) { Write-Output '  Nginx already installed' }
        else { Invoke-Wb @('nginx', 'install', 'latest', '--apply') }
        Invoke-Wb @('integrate', '--apply')
        $nginxExe = (Get-ChildItem "$Root\bin\nginx" -Directory -Filter 'nginx-*' | Select-Object -First 1).FullName + '\nginx.exe'
        Invoke-NativeText { & $nginxExe -V }

        Write-Output "`n== 2. nginx -t of the generated configuration"
        Invoke-Wb @('nginx', 'config', '--apply')
        Invoke-Wb @('nginx', 'test')

        Write-Output "`n== 3. The CA of the fake root and the certificates (not trusted in Windows)"
        Invoke-Wb @('ssl', 'init', '--apply')

        Write-Output "`n== 4. beta on PHP 8.5"
        Invoke-Wb @('site', 'set', 'beta', '--php', '8.5', '--apply')
        Invoke-Wb @('site', 'list')

        Write-Output "`n== 5. Start through the tray: the PHP groups, then Nginx"
        Invoke-Wb @('service', 'start', 'nginx')
        Invoke-Wb @('service', 'list')

        Write-Output "`n== 6. Each site with its PHP (HTTPS checked against the CA)"
        Invoke-Wb @('site', 'check')

        Write-Output "`n== 7. A long request on alpha while beta changes its PHP"
        $out = Join-Path $Root 'tmp\long.txt'
        $a = ConvertTo-ArgText @('-s', '-o', $out, '-w', '%{http_code}', '--resolve', "alpha.test:${HttpPort}:127.0.0.1", "http://alpha.test:$HttpPort/?sleep=8")
        $long = Start-Process -FilePath $curl -ArgumentList $a -WindowStyle Hidden -PassThru
        Start-Sleep -Seconds 2
        Invoke-Wb @('site', 'set', 'beta', '--php', 'active', '--apply')
        $long.WaitForExit(30000) | Out-Null
        Write-Output "  curl exit: $($long.ExitCode); answer: $(Get-Content $out -Raw)"
        if ($long.ExitCode -ne 0) { throw 'the long request on alpha did not end well' }
        Invoke-Wb @('service', 'list')
        Invoke-Wb @('site', 'check')

        Write-Output "`n== 8. A broken rule: nginx -t refuses it and etc\nginx does not change"
        $extra = "$Root\etc\nginx\extra\alpha.conf"
        New-Item -ItemType Directory -Force (Split-Path $extra) | Out-Null
        [IO.File]::WriteAllText($extra, "broken_directive on;`r`n", $Utf8)
        $before = (Get-FileHash "$Root\etc\nginx\sites\alpha.conf").Hash
        Invoke-Wb @('nginx', 'config', '--apply') -ExpectFail
        if ((Get-FileHash "$Root\etc\nginx\sites\alpha.conf").Hash -ne $before) { throw 'etc\nginx changed' }
        Write-Output '  etc\nginx did not change'
        [IO.File]::WriteAllText($extra, "# no rules`r`n", $Utf8)
        Invoke-Wb @('nginx', 'config', '--apply')
        Invoke-Wb @('nginx', 'reload')

        Write-Output "`n== 9. Workbench.exe killed: no nginx nor php-cgi left"
        Get-RootProcesses | Format-Table Id, ProcessName, Path -AutoSize | Out-String | Write-Output
        Invoke-NativeText { taskkill.exe /F /IM Workbench.exe }
        Start-Sleep -Seconds 3
        $left = @(Get-RootProcesses)
        Write-Output "  processes of the fake root left: $($left.Count)"
        if ($left.Count) { throw 'processes left after the tray was killed' }

        Write-Output "`n== 10. Busy port"
        $l = New-Object System.Net.Sockets.TcpListener ([System.Net.IPAddress]::Loopback), $HttpPort
        $l.Start()
        try { Invoke-Wb @('service', 'start', 'nginx') -ExpectFail } finally { $l.Stop() }

        Write-Output "`n== 11. Start again, clean stop (the quit event), doctor"
        Invoke-Wb @('service', 'start', 'nginx')
        Invoke-Wb @('service', 'stop', 'nginx')
        Start-Sleep -Seconds 1
        $left = @(Get-Process nginx, php-cgi -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith($Root, [StringComparison]::OrdinalIgnoreCase) })
        Write-Output "  nginx/php-cgi of the fake root after the stop: $($left.Count)"
        Invoke-NativeText { Select-String -Path "$Root\data\logs\nginx.log" -Pattern 'stop requested|no .*event|ended without|exited with code' | Select-Object -Last 6 | ForEach-Object { $_.Line } }
        Invoke-Wb @('doctor') -AllowFail
        Invoke-NativeText { taskkill.exe /F /IM Workbench.exe } | Out-Null
        Write-Output "`nThe acceptance steps passed. For the real nginx -t test of the core: `$env:WB_NGINX_EXE='$nginxExe'; cargo test -p workbench-core real_nginx -- --ignored"
    }
    'Launch' {
        $exePath = "$Root\Workbench.exe"
        if (Get-Process Workbench -ErrorAction SilentlyContinue) {
            throw 'Workbench.exe is running: quit it from the tray first (a second copy only focuses the first).'
        }
        $keyArgs = ConvertTo-ArgText (Get-KeyArgs)
        $cmd = "`"$exePath`" $keyArgs"
        Write-Output $cmd
        $r = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = $cmd; CurrentDirectory = $Root }
        if ($r.ReturnValue -ne 0) { throw "Win32_Process.Create returned $($r.ReturnValue)" }
        Start-Sleep -Seconds 2
        Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = $cmd; CurrentDirectory = $Root } | Out-Null
    }
    'Wb' {
        $wbPath = (Resolve-Path $WbExe).Path
        $keyArgs = Get-KeyArgs
        & $wbPath @keyArgs @WbArgs
        exit $LASTEXITCODE
    }
    'Cleanup' {
        Write-Output "End the processes of $Root, send it to the Recycle Bin (junctions removed as links first) and remove HKCU\$KeyBase."
        if (-not $Apply) { Write-Output 'Simulation: nothing was removed. Run again with -Apply.'; return }
        if (-not $Root.StartsWith((Join-Path $Temp 'workbench-tests'))) { throw "Unexpected folder: $Root" }
        Get-RootProcesses | Stop-Process -Force
        Start-Sleep -Seconds 2
        foreach ($link in @("$Root\bin\php\current", "$Root\bin\nginx\current")) {
            if ((Test-Path -LiteralPath $link) -and ((Get-Item -LiteralPath $link -Force).LinkType)) { [System.IO.Directory]::Delete($link) }
        }
        if (Test-Path $Root) {
            Add-Type -AssemblyName Microsoft.VisualBasic
            [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory($Root, 'OnlyErrorDialogs', 'SendToRecycleBin')
        }
        [Microsoft.Win32.Registry]::CurrentUser.DeleteSubKeyTree($KeyBase, $false)
        $parent = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\WorkbenchTest')
        if ($null -ne $parent) {
            $empty = $parent.SubKeyCount -eq 0 -and $parent.ValueCount -eq 0
            $parent.Close()
            if ($empty) { [Microsoft.Win32.Registry]::CurrentUser.DeleteSubKey('Software\WorkbenchTest', $false) }
        }
        Write-Output 'Done.'
    }
}
