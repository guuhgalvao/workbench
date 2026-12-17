<#
.SYNOPSIS
  Fake Workbench root for the phase 10 tests (the DNS of the local domains,
  the .localhost alias, the CA for PHP and Node), with the real download of
  Nginx and high ports, without touching C:\workbench\bin, the Windows rule
  (NRPT), the hosts file, the certificate store of Windows, the real
  cacert.pem or the real environment.

.DESCRIPTION
  Setup creates %TEMP%\workbench-tests\phase10 like the phase 9 one:
    - bin\php: COPIES of the newest PHP 8.4 and 8.5 (php.ini pointing to the
      fake root), bin\php\current -> the 8.4;
    - bin\wb, Workbench.exe (copies of target\release), etc\php\profile.json
      and etc\ssl\cacert.pem (copies), tmp and data;
    - data\settings.json with high ports: HTTP 47080, HTTPS 47443, the PHP
      groups from 47000, MySQL 47306, Mailpit 47025/47825, and the DNS on
      127.0.0.1:47053 (never 53, 80, 443, 3306, 1025 or 8025);
    - www\alpha, www\beta (public\index.php) and www\gamma (static);
    - fake keys HKCU\Software\WorkbenchTest\phase10\{Environment,
      SystemEnvironment,Run}.

  Scenario (REAL download: Nginx, about 3 MB, from nginx.org/download/):
    1. installs Nginx and integrates the fake environment;
    2. wb ssl init: the CA of the fake root, the certificates with
       <site>.localhost and *.<site>.localhost, and the bundle of PHP;
    3. wb php profile ca-bundle on --all --apply: both php.ini point to
       etc\ssl\cacert-workbench.pem (a dated backup of each);
    4. wb integrate --apply: NODE_EXTRA_CA_CERTS in the FAKE user key;
    5. wb service start nginx: the tray of the fake root starts, with its
       DNS on 127.0.0.1:47053;
    6. wb dns test: tenant.alpha.test and beta.localhost answer 127.0.0.1
       and ::1; example.com is refused (never forwarded);
    7. HTTPS checked against the CA: PHP cURL (the php.ini of the fake root)
       and Node (NODE_EXTRA_CA_CERTS) call https://tenant.alpha.test and
       https://alpha.localhost on 47443, the names pinned to 127.0.0.1 (the
       Windows rule only knows the real DNS);
    8. wb dns config --enabled off, then on: the tray stops and starts it;
    9. the address taken by another socket: the tray refuses to start the
       DNS and the doctor names the process (dns-port-conflict);
   10. Workbench.exe killed: nothing answers on 47053 any more.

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
  .\fake-root.ps1 -Action Wb -WbArgs dns,status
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
$Root = Join-Path $Temp 'workbench-tests\phase10'
$KeyBase = 'Software\WorkbenchTest\phase10'
$RealRoot = 'C:\workbench'
$HttpPort = 47080
$HttpsPort = 47443
$PhpBase = 47000
$DnsPort = 47053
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
        Write-Output "  data\settings.json: HTTP $HttpPort, HTTPS $HttpsPort, PHP groups from $PhpBase, DNS 127.0.0.1:$DnsPort"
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
        $settings = "{`n  `"schemaVersion`": 1,`n  `"accent`": `"brand`",`n  `"services`": {`n    `"mysql`": { `"autostart`": false, `"port`": 47306 },`n    `"mailpit`": { `"autostart`": false, `"smtpPort`": 47025, `"httpPort`": 47825 }`n  },`n  `"web`": { `"httpPort`": $HttpPort, `"httpsPort`": $HttpsPort, `"phpPortBase`": $PhpBase, `"phpChildren`": 4, `"phpMaxRequests`": 500 },`n  `"dns`": { `"enabled`": true, `"address`": `"127.0.0.1`", `"port`": $DnsPort }`n}`n"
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
        $dns = "127.0.0.1:$DnsPort"

        Write-Output "`n== 1. Install Nginx and integrate (fake keys)"
        Invoke-Wb @('nginx', 'available', '--refresh')
        if (Get-ChildItem "$Root\bin\nginx" -Directory -Filter 'nginx-*' -ErrorAction SilentlyContinue) { Write-Output '  Nginx already installed' }
        else { Invoke-Wb @('nginx', 'install', 'latest', '--apply') }
        Invoke-Wb @('integrate', '--apply')

        Write-Output "`n== 2. The CA, the certificates with .localhost, the bundle of PHP"
        Invoke-Wb @('ssl', 'init', '--apply')
        Invoke-Wb @('ssl', 'bundle')
        Invoke-Wb @('nginx', 'config', '--apply')
        Invoke-Wb @('nginx', 'test')
        $conf = [IO.File]::ReadAllText("$Root\etc\nginx\sites\alpha.conf")
        if ($conf -notmatch 'server_name alpha\.test \*\.alpha\.test alpha\.localhost \*\.alpha\.localhost;') { throw 'alpha.conf has no .localhost alias' }
        Write-Output '  alpha.conf: server_name alpha.test *.alpha.test alpha.localhost *.alpha.localhost'

        Write-Output "`n== 3. The PHP profile on the bundle (both php.ini, with backups)"
        Invoke-Wb @('php', 'profile', 'ca-bundle', 'on', '--all', '--apply')

        Write-Output "`n== 4. NODE_EXTRA_CA_CERTS in the fake user key"
        Invoke-Wb @('integrate', '--apply')
        $k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("$KeyBase\Environment")
        $nodeCa = $k.GetValue('NODE_EXTRA_CA_CERTS')
        $k.Close()
        Write-Output "  NODE_EXTRA_CA_CERTS = $nodeCa"
        if ($nodeCa -ne "$Root\etc\ssl\ca\workbench-ca.crt") { throw 'NODE_EXTRA_CA_CERTS is not the CA of the fake root' }

        Write-Output "`n== 5. The tray (and its DNS on $dns), Nginx and the PHP groups"
        Invoke-Wb @('service', 'start', 'nginx')
        Invoke-Wb @('dns', 'status')

        Write-Output "`n== 6. The DNS answers the local names and refuses the rest"
        Invoke-Wb @('dns', 'test', 'tenant.alpha.test', '--server', $dns)
        Invoke-Wb @('dns', 'test', 'beta.localhost', '--server', $dns)
        Invoke-Wb @('dns', 'test', 'example.com', '--type', 'a', '--server', $dns) -ExpectFail

        Write-Output "`n== 7. HTTPS from PHP and Node, checked against the CA"
        $php = "$Root\bin\php\current\php.exe"
        $phpFile = "$Root\tmp\phase10-https.php"
        $phpLines = @(
            '<?php',
            'foreach ([''tenant.alpha.test'', ''alpha.localhost''] as $h) {',
            '    $c = curl_init("https://$h:47443/");',
            '    curl_setopt_array($c, [CURLOPT_RETURNTRANSFER => true, CURLOPT_RESOLVE => ["$h:47443:127.0.0.1"]]);',
            '    $body = curl_exec($c);',
            '    $code = curl_getinfo($c, CURLINFO_HTTP_CODE);',
            '    echo "  PHP cURL $h: $code ", trim((string) $body), '' '', curl_error($c), "\n";',
            '    if ($code !== 200) { exit(1); }',
            '}',
            'echo ''  curl.cainfo = '', ini_get(''curl.cainfo''), "\n";'
        )
        [IO.File]::WriteAllText($phpFile, (($phpLines -join "`n") + "`n"), $Utf8)
        Invoke-NativeText { & $php $phpFile }
        if ($LASTEXITCODE -ne 0) { throw 'PHP did not trust the site' }
        $node = Get-Command node.exe -ErrorAction SilentlyContinue
        if ($node) {
            $jsFile = "$Root\tmp\phase10-https.js"
            $jsLines = @(
                "const https = require('https');",
                'let left = 2, bad = 0;',
                "for (const h of ['tenant.alpha.test', 'alpha.localhost']) {",
                "  https.get({ host: '127.0.0.1', port: 47443, servername: h, headers: { host: h } }, (r) => {",
                "    console.log('  Node ' + h + ': ' + r.statusCode); r.resume(); if (r.statusCode !== 200) bad++;",
                '    if (--left === 0) process.exit(bad);',
                "  }).on('error', (e) => { console.log('  Node ' + h + ': ' + (e.code || e.message)); process.exit(1); });",
                '}'
            )
            [IO.File]::WriteAllText($jsFile, (($jsLines -join "`n") + "`n"), $Utf8)
            $env:NODE_EXTRA_CA_CERTS = $nodeCa
            Remove-Item Env:NODE_USE_SYSTEM_CA -ErrorAction SilentlyContinue
            try { Invoke-NativeText { & $node.Source $jsFile } } finally { Remove-Item Env:NODE_EXTRA_CA_CERTS -ErrorAction SilentlyContinue }
            if ($LASTEXITCODE -ne 0) { throw 'Node did not trust the site' }
        } else { Write-Output '  (no node.exe in the PATH: skipped)' }

        Write-Output "`n== 8. Off and on through the tray"
        Invoke-Wb @('dns', 'config', '--enabled', 'off', '--apply')
        Invoke-Wb @('dns', 'test', 'alpha.test', '--server', $dns) -ExpectFail
        Invoke-Wb @('dns', 'config', '--enabled', 'on', '--apply')
        Invoke-Wb @('dns', 'test', 'alpha.test', '--server', $dns)

        Write-Output "`n== 9. The address taken by another program"
        Invoke-Wb @('dns', 'config', '--enabled', 'off', '--apply')
        $u = New-Object System.Net.Sockets.UdpClient ((New-Object System.Net.IPEndPoint ([System.Net.IPAddress]::Loopback), $DnsPort))
        try {
            Invoke-Wb @('dns', 'config', '--enabled', 'on', '--apply') -ExpectFail
            $wbPath = (Resolve-Path $WbExe).Path
            $keyArgs = Get-KeyArgs
            Invoke-NativeText { & $wbPath @keyArgs doctor } | Select-String 'dns-' | ForEach-Object { "  $($_.Line.Trim())" }
        } finally { $u.Close() }
        Invoke-Wb @('dns', 'config', '--enabled', 'off', '--apply')
        Invoke-Wb @('dns', 'config', '--enabled', 'on', '--apply')
        Invoke-Wb @('dns', 'test', 'alpha.test', '--server', $dns)

        Write-Output "`n== 10. The tray killed: nothing answers"
        Invoke-NativeText { taskkill.exe /F /IM Workbench.exe }
        Start-Sleep -Seconds 3
        Invoke-Wb @('dns', 'test', 'alpha.test', '--server', $dns) -ExpectFail
        $left = @(Get-RootProcesses)
        Write-Output "  processes of the fake root left: $($left.Count)"
        if ($left.Count) { throw 'processes left after the tray was killed' }
        Write-Output "`nThe phase 10 steps passed."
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
