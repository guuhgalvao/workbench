<#
.SYNOPSIS
  Fake Workbench root for the phase 13 tests ("Compartilhar" and "Novo
  projeto"), with high ports and the real cloudflared, without touching the
  real sites, databases, services or environment.

.DESCRIPTION
  Setup creates %TEMP%\workbench-tests\phase13:
    - bin\wb, Workbench.exe (copies of -WbExe and -Exe), tmp, data, www;
    - bin\php, bin\nginx, bin\mysql: a copy of the active real version
      (without .pdb: the Workbench never takes a junction for a version),
      with the current junction of the fake root; composer.phar copied;
    - data\settings.json with high ports: HTTP 47080, HTTPS 47443, the PHP
      groups from 47000, the shared sites from 47900, MySQL 47306, Mailpit
      47025/47825, PostgreSQL 47432, the DNS off;
    - www\exemplo\public\index.php, which prints the host and the scheme
      PHP sees (the shared listener must say https);
    - fake keys HKCU\Software\WorkbenchTest\phase13\{Environment,
      SystemEnvironment,Run}.

  Scenario (REAL network: cloudflared from the releases of
  cloudflare/cloudflared on GitHub, about 55 MB; a Quick Tunnel of
  trycloudflare.com; Laravel from Packagist by Composer):
    1. wb cloudflared install latest (digest and signature checked);
    2. MySQL: wb mysql init (a new, empty data folder in the fake root);
    3. the tray of the fake root starts Nginx;
    4. wb share exemplo: the public URL answers with host=*.trycloudflare.com
       and https=on; wb share list;
    5. wb share exemplo --stop: the URL stops answering;
    6. wb new blank vazio --apply: www\vazio\index.php, the site answers;
    7. wb service start mysql; wb new laravel loja --db mysql --apply: the
       .env has the database, the site answers (migrations done);
    8. the tray killed: no process of the fake root left (cloudflared,
       nginx, php-cgi, mysqld).

  Quit the Workbench of the tray before the Scenario and Launch: a second
  copy only focuses the first.

  Launch starts Workbench.exe against the root and the keys.
  Wb runs wb.exe against the root and the keys (-WbArgs).
  Cleanup ends the processes of the fake root, removes its junctions as
  links (never their targets), sends it to the Recycle Bin and removes the
  fake keys.

  Without -Apply, Setup, Scenario and Cleanup only print what they would do.

.EXAMPLE
  .\fake-root.ps1 -Action Setup -Apply
  .\fake-root.ps1 -Action Scenario -Apply
  .\fake-root.ps1 -Action Wb -WbArgs share,list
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
$Root = Join-Path $Temp 'workbench-tests\phase13'
$Real = 'C:\workbench'
$KeyBase = 'Software\WorkbenchTest\phase13'
$HttpPort = 47080
$Utf8 = New-Object System.Text.UTF8Encoding $false
# The tools copied from the real root (the active version of each).
$Copied = @('php', 'nginx', 'mysql')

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

# The output is printed and returned; the exit code is checked (lesson of
# phase 8). -Lines go to the standard input.
function Invoke-Wb([string[]]$WbArguments, [string[]]$Lines = @(), [switch]$AllowFail) {
    $wbPath = (Resolve-Path $WbExe).Path
    Write-Output "> wb $($WbArguments -join ' ')"
    $keyArgs = Get-KeyArgs
    if ($Lines.Count -gt 0) {
        $out = Invoke-NativeText { $Lines | & $wbPath @keyArgs @WbArguments }
    } else {
        $out = Invoke-NativeText { & $wbPath @keyArgs @WbArguments }
    }
    $code = $LASTEXITCODE
    $out | ForEach-Object { Write-Output "  $_" }
    if ($code -ne 0 -and -not $AllowFail) { throw "wb exited with $code" }
    $script:LastOutput = $out
}

function Get-RootProcesses {
    Get-Process Workbench, nginx, php-cgi, mysqld, cloudflared -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -and ($_.Path.StartsWith($Root, [StringComparison]::OrdinalIgnoreCase) -or (Test-FakeChild $_)) }
}

# A process started by the tray of the fake root runs a real binary through
# a junction: its path is the fake one (the junction), so the test above
# finds it. This one also catches a path reported through the target.
function Test-FakeChild($p) {
    try {
        $cmd = (Get-CimInstance Win32_Process -Filter "ProcessId = $($p.Id)").CommandLine
        return $cmd -and $cmd.Contains($Root)
    } catch { return $false }
}

# Windows PowerShell 5.1 does not quote the arguments of Start-Process: the
# root has a space (C:\Users\<name with space>\...), so every value with a
# space is quoted here.
function ConvertTo-ArgText([string[]]$Values) {
    ($Values | ForEach-Object {
        if ($_ -match '[\s"]') { '"' + ($_ -replace '"', '\"') + '"' } else { $_ }
    }) -join ' '
}

# GET a URL; the status (0 when it does not answer) and the body.
function Get-Url([string]$Url) {
    try {
        $r = Invoke-WebRequest -Uri $Url -UseBasicParsing -TimeoutSec 20 -MaximumRedirection 0
        return @{ Status = [int]$r.StatusCode; Body = [string]$r.Content }
    } catch {
        $resp = $_.Exception.Response
        if ($null -ne $resp) { return @{ Status = [int]$resp.StatusCode; Body = '' } }
        return @{ Status = 0; Body = '' }
    }
}

# The removal of the junctions of the fake root, as links only.
function Remove-Junctions {
    if (-not (Test-Path -LiteralPath "$Root\bin")) { return }
    foreach ($d in @(Get-ChildItem -LiteralPath "$Root\bin" -Force)) {
        # A folder of bin that is itself a junction (an older setup pointed
        # bin\<tool> at the real folder): removed as a link, never entered.
        if ($d.LinkType) { [System.IO.Directory]::Delete($d.FullName); continue }
        if (-not $d.PSIsContainer) { continue }
        foreach ($i in @(Get-ChildItem -LiteralPath $d.FullName -Force)) {
            if ($i.LinkType) { [System.IO.Directory]::Delete($i.FullName) }
        }
    }
}

$Index = @'
<?php
header('Content-Type: text/plain');
echo "exemplo ok\n";
echo 'host=' . ($_SERVER['HTTP_HOST'] ?? '') . "\n";
echo 'https=' . ($_SERVER['HTTPS'] ?? '') . "\n";
echo 'port=' . ($_SERVER['SERVER_PORT'] ?? '') . "\n";
echo 'scheme=' . ($_SERVER['REQUEST_SCHEME'] ?? '') . "\n";
'@

switch ($Action) {
    'Setup' {
        Write-Output "Folder: $Root"
        Write-Output '  bin\wb, Workbench.exe, tmp, data, www\exemplo (prints the host and the scheme PHP sees)'
        foreach ($t in $Copied) {
            Write-Output ("  bin\{0}: a copy of the active real version, with its current junction (no .pdb)" -f $t)
        }
        Write-Output '  bin\composer\composer.phar copied'
        Write-Output "  data\settings.json: web $HttpPort/47443, PHP groups from 47000, shares from 47900, MySQL 47306, Mailpit 47025/47825, DNS off"
        Write-Output "Keys: HKCU\$KeyBase"
        if (-not $Apply) { Write-Output 'Simulation: nothing was written. Run again with -Apply.'; return }
        if (Test-Path $Root) { throw "$Root already exists: run Cleanup first." }
        New-Item -ItemType Directory -Force "$Root\bin\wb", "$Root\bin\composer", "$Root\tmp", "$Root\data", "$Root\www\exemplo\public" | Out-Null
        Copy-Item (Resolve-Path $Exe).Path "$Root\Workbench.exe"
        Copy-Item (Resolve-Path $WbExe).Path "$Root\bin\wb\wb.exe"
        Copy-Item "$Real\bin\composer\composer.phar" "$Root\bin\composer\composer.phar"
        foreach ($t in $Copied) {
            $cur = Get-Item -LiteralPath "$Real\bin\$t\current"
            $src = [string]($cur.Target | Select-Object -First 1)
            $name = Split-Path $src -Leaf
            Write-Output "  copying $src"
            $null = robocopy $src "$Root\bin\$t\$name" /E /COPY:DT /R:1 /W:1 /NFL /NDL /NJH /NJS /NP /XF *.pdb /XD debug
            if ($LASTEXITCODE -ge 8) { throw "robocopy of $src failed ($LASTEXITCODE)" }
            # The junction of the fake root, to its own copy.
            New-Item -ItemType Junction -Path "$Root\bin\$t\current" -Target "$Root\bin\$t\$name" | Out-Null
        }
        # The apps (02/12/2026): the newest real Node 20+ and the active pnpm,
        # copied (the scaffolders run with them).
        $node = Get-ChildItem "$Real\bin\node" -Directory | Where-Object { -not $_.LinkType -and $_.Name -match '^node-v(\d+)\.' -and [int]$Matches[1] -ge 20 } | Sort-Object { [version]($_.Name -replace '^node-v(\d+\.\d+\.\d+).*', '$1') } | Select-Object -Last 1
        $pnpm = [string]((Get-Item -LiteralPath "$Real\bin\pnpm\current").Target | Select-Object -First 1)
        foreach ($pair in @(@('node', $node.FullName), @('pnpm', $pnpm))) {
            $t = $pair[0]; $src = $pair[1]; $name = Split-Path $src -Leaf
            Write-Output "  copying $src"
            $null = robocopy $src "$Root\bin\$t\$name" /E /COPY:DT /R:1 /W:1 /NFL /NDL /NJH /NJS /NP
            if ($LASTEXITCODE -ge 8) { throw "robocopy of $src failed ($LASTEXITCODE)" }
            New-Item -ItemType Junction -Path "$Root\bin\$t\current" -Target "$Root\bin\$t\$name" | Out-Null
        }
        New-Item -ItemType Directory -Force "$Root\apps" | Out-Null
        $settings = "{`n  `"schemaVersion`": 1,`n  `"accent`": `"brand`",`n  `"services`": {`n    `"mysql`": { `"autostart`": false, `"port`": 47306 },`n    `"mailpit`": { `"autostart`": false, `"smtpPort`": 47025, `"httpPort`": 47825 },`n    `"postgresql`": { `"autostart`": false, `"port`": 47432 }`n  },`n  `"web`": { `"httpPort`": $HttpPort, `"httpsPort`": 47443, `"phpPortBase`": 47000, `"phpChildren`": 2, `"phpMaxRequests`": 500, `"sharePortBase`": 47900 },`n  `"dns`": { `"enabled`": false, `"address`": `"127.0.0.1`", `"port`": 47053 }`n}`n"
        [IO.File]::WriteAllText("$Root\data\settings.json", $settings, $Utf8)
        [IO.File]::WriteAllText("$Root\www\exemplo\public\index.php", $Index, $Utf8)
        Set-Value 'Environment' 'Path' (@("$Root\bin\wb", 'C:\Users\fake\bin') -join ';')
        Set-Value 'SystemEnvironment' 'Path' 'C:\Windows\System32;C:\Windows'
        [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$KeyBase\Run").Close()
        Write-Output 'Done.'
    }
    'Scenario' {
        Write-Output "Root: $Root. REAL network: cloudflared (github.com), a Quick Tunnel (trycloudflare.com), Laravel (Packagist, by Composer)."
        if (-not $Apply) { Write-Output 'Simulation: nothing was run. Run again with -Apply.'; return }
        if (-not (Test-Path $Root)) { throw "$Root does not exist: run Setup first." }
        if (Get-Process Workbench -ErrorAction SilentlyContinue | Where-Object { -not $_.Path.StartsWith($Root, [StringComparison]::OrdinalIgnoreCase) }) {
            throw 'The Workbench of the tray is running: quit it first (a second copy only focuses the first).'
        }

        Write-Output "`n== 1. cloudflared (the digest and the signature of Cloudflare)"
        # A second run (after a failure) keeps what the first one made.
        if (-not (Get-ChildItem "$Root\bin\cloudflared" -Directory -Filter 'cloudflared-*' -ErrorAction SilentlyContinue)) {
            Invoke-Wb @('cloudflared', 'install', 'latest', '--apply')
        }
        Invoke-Wb @('cloudflared', 'list')

        Write-Output "`n== 2. MySQL: an empty data folder of the fake root"
        if (-not (Test-Path "$Root\data\mysql\8.4\mysql.ibd")) {
            Invoke-Wb @('mysql', 'init', '--apply')
        }

        Write-Output "`n== 3. The tray of the fake root starts Nginx"
        Invoke-Wb @('service', 'start', 'nginx')
        $local = Get-Url "http://127.0.0.1:$HttpPort/"
        Write-Output "  the default server answers $($local.Status) (404 expected)"

        Write-Output "`n== 4. Share www\exemplo"
        Invoke-Wb @('share', 'exemplo')
        $url = ($script:LastOutput | Select-String -Pattern 'https://[a-z0-9-]+\.trycloudflare\.com' | Select-Object -First 1).Matches[0].Value
        if (-not $url) { throw 'no public URL in the output' }
        Write-Output "  public URL: $url"
        $deadline = (Get-Date).AddSeconds(90)
        do {
            $r = Get-Url "$url/"
            if ($r.Status -eq 200) { break }
            Start-Sleep -Seconds 3
        } while ((Get-Date) -lt $deadline)
        if ($r.Status -ne 200) { throw "the public URL answered $($r.Status)" }
        $r.Body -split "`n" | Where-Object { $_ } | ForEach-Object { Write-Output "    $_" }
        if ($r.Body -notmatch 'host=[a-z0-9-]+\.trycloudflare\.com') { throw 'PHP did not see the public host' }
        if ($r.Body -notmatch 'https=on') { throw 'PHP did not see HTTPS' }
        if ($r.Body -notmatch 'port=443') { throw 'PHP did not see the port 443' }
        Invoke-Wb @('share', 'list')

        Write-Output "`n== 5. Stop sharing: the URL stops answering"
        Invoke-Wb @('share', 'exemplo', '--stop')
        $deadline = (Get-Date).AddSeconds(60)
        do {
            $r = Get-Url "$url/"
            if ($r.Status -ne 200) { break }
            Start-Sleep -Seconds 3
        } while ((Get-Date) -lt $deadline)
        if ($r.Status -eq 200) { throw 'the public URL still answers' }
        Write-Output "  the public URL now answers $($r.Status)"

        Write-Output "`n== 6. A blank project"
        if (-not (Test-Path "$Root\www\vazio")) {
            Invoke-Wb @('new', 'blank', 'vazio', '--apply')
        }
        if (-not (Test-Path "$Root\www\vazio\index.php")) { throw 'www\vazio\index.php is missing' }

        Write-Output "`n== 7. A Laravel with MySQL (Composer downloads from Packagist)"
        Invoke-Wb @('service', 'start', 'mysql')
        if (-not (Test-Path "$Root\www\loja")) {
            Invoke-Wb @('new', 'laravel', 'loja', '--db', 'mysql', '--apply') -Lines @('')
            # On a list, -notmatch returns the lines that do not match: test
            # whether any line matches instead.
            if (-not @($script:LastOutput | Where-Object { $_ -match 'answered 200' }).Count) {
                throw 'the site of loja did not answer 200'
            }
        }
        $envText = [IO.File]::ReadAllText("$Root\www\loja\.env")
        foreach ($want in @('DB_CONNECTION=mysql', 'DB_PORT=47306', 'DB_DATABASE=loja', 'DB_USERNAME=workbench', 'APP_URL=', 'MAIL_PORT=47025')) {
            if ($envText -notmatch [regex]::Escape($want)) { throw ".env has no $want" }
        }
        if ($envText -notmatch 'APP_KEY=base64:') { throw '.env has no APP_KEY' }
        Write-Output '  the .env has the database, the key and Mailpit (values not printed)'
        Invoke-Wb @('site', 'check', 'loja')
        Invoke-Wb @('site', 'list')

        Write-Output "`n== 7b. Apps in apps: Next with pnpm, Vite + Vue with npm (the npm registry)"
        if (-not (Test-Path "$Root\apps\painel")) {
            Invoke-Wb @('new', 'next', 'painel', '--apply')
        }
        if (-not (Test-Path "$Root\apps\loja-vue")) {
            Invoke-Wb @('new', 'vite', 'loja-vue', '--template', 'vue-ts', '--npm', '--apply')
        }
        foreach ($a in @('painel', 'loja-vue')) {
            foreach ($f in @('package.json', 'node_modules', '.nvmrc')) {
                if (-not (Test-Path "$Root\apps\$a\$f")) { throw "apps\$a has no $f" }
            }
            $pkg = Get-Content "$Root\apps\$a\package.json" -Raw | ConvertFrom-Json
            if ($pkg.name -ne $a) { throw "apps\$a\package.json is named $($pkg.name)" }
        }
        if (-not (Test-Path "$Root\apps\painel\pnpm-lock.yaml")) { throw 'painel has no pnpm-lock.yaml' }
        if (-not (Test-Path "$Root\apps\loja-vue\package-lock.json")) { throw 'loja-vue has no package-lock.json' }
        Write-Output '  painel (Next, pnpm) and loja-vue (Vite + Vue, npm): package.json named after them, node_modules, .nvmrc'
        Invoke-Wb @('project', 'list')

        Write-Output "`n== 8. The tray killed: no process of the fake root left"
        $tray = Get-Process Workbench -ErrorAction SilentlyContinue | Where-Object { $_.Path.StartsWith($Root, [StringComparison]::OrdinalIgnoreCase) }
        $tray | Stop-Process -Force
        Start-Sleep -Seconds 3
        $left = @(Get-RootProcesses)
        Write-Output "  processes of the fake root left: $($left.Count)"
        if ($left.Count) { $left | ForEach-Object { Write-Output "    $($_.Name) $($_.Id)" }; throw 'processes left after the tray was killed' }
        Write-Output "`nThe phase 13 steps passed."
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
    }
    'Wb' {
        $wbPath = (Resolve-Path $WbExe).Path
        $keyArgs = Get-KeyArgs
        & $wbPath @keyArgs @WbArgs
        exit $LASTEXITCODE
    }
    'Cleanup' {
        Write-Output "End the processes of $Root, remove its junctions (as links), send it to the Recycle Bin and remove HKCU\$KeyBase."
        if (-not $Apply) { Write-Output 'Simulation: nothing was removed. Run again with -Apply.'; return }
        if (-not $Root.StartsWith((Join-Path $Temp 'workbench-tests'))) { throw "Unexpected folder: $Root" }
        Get-RootProcesses | Stop-Process -Force
        Start-Sleep -Seconds 2
        Remove-Junctions
        foreach ($d in @(Get-ChildItem -LiteralPath "$Root\bin" -Force -ErrorAction SilentlyContinue)) {
            if ($d.LinkType) { throw "a junction is left: $($d.FullName)" }
            if ($d.PSIsContainer -and @(Get-ChildItem -LiteralPath $d.FullName -Force | Where-Object { $_.LinkType }).Count) {
                throw "a junction is left in $($d.FullName)"
            }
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
