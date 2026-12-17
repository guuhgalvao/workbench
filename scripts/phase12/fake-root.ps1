<#
.SYNOPSIS
  Fake Workbench root for the phase 12 tests (the PostgreSQL of Workbench,
  PostGIS, the migration of another server, the screen Bancos), with the
  real downloads and high ports, without touching C:\workbench\bin, the
  PostgreSQL service of Windows, its data or the real environment.

.DESCRIPTION
  Setup creates %TEMP%\workbench-tests\phase12:
    - bin\wb, Workbench.exe (copies of -WbExe and -Exe), tmp, data, www;
    - data\settings.json with high ports: PostgreSQL 47432 (never 5432),
      MySQL 47306, Mailpit 47025/47825, HTTP 47080, HTTPS 47443, the PHP
      groups from 47000, the DNS off;
    - data\downloads copied from %TEMP%\workbench-tests\pg12-real when it
      exists (the zips already checked there: no second download);
    - www\loja-nova with a .env of a Laravel project (sqlite);
    - fake keys HKCU\Software\WorkbenchTest\phase12\{Environment,
      SystemEnvironment,Run}.

  Scenario (REAL downloads when not copied: PostgreSQL 18.7 from
  get.enterprisedb.com, about 370 MB; PostGIS 3.7.0 from download.osgeo.org,
  about 80 MB):
    1. wb postgres install 18.7, postgis install, integrate (fake keys);
    2. wb postgres config --port 47432; wb postgres init (the password on
       the standard input, remembered with DPAPI);
    3. the "other" server, playing the PostgreSQL 17 of Windows: a cluster
       with trust on the loopback, on 47433, with a role, a database with
       PostGIS, unaccent and 2000 rows (started apart from the tray);
    4. wb service start postgresql: the tray of the fake root starts it;
    5. wb postgres migrate dump --from-port 47433, then migrate restore: the
       inventories compared ("The same data", exit 0);
    6. wb db create postgres for www\loja-nova (--write-env), wb db check,
       wb db export and wb db import;
    7. wb postgres backup;
    8. wb service stop postgresql: the log says "database system is shut
       down"; then started again;
    9. Workbench.exe killed: no postgres.exe of the fake root left.

  Quit the Workbench of the tray before the Scenario and Launch: a second
  copy only focuses the first.

  Launch starts Workbench.exe against the root and the keys.
  Wb runs wb.exe against the root and the keys (-WbArgs).
  Cleanup ends the processes of the fake root, sends it to the Recycle Bin
  and removes the fake keys.

  Without -Apply, Setup, Scenario and Cleanup only print what they would do.

.EXAMPLE
  .\fake-root.ps1 -Action Setup -Apply
  .\fake-root.ps1 -Action Scenario -Apply
  .\fake-root.ps1 -Action Wb -WbArgs postgres,status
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
$Root = Join-Path $Temp 'workbench-tests\phase12'
$Cache = Join-Path $Temp 'workbench-tests\pg12-real'
$KeyBase = 'Software\WorkbenchTest\phase12'
$PgPort = 47432
$SourcePort = 47433
$Utf8 = New-Object System.Text.UTF8Encoding $false
# A test password, only for this fake root (never a real one).
$TestPassword = 'Fake-Root-Pass-1234'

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

# Output captured; the exit code is checked (lesson of phase 8). -Lines go
# to the standard input (the passwords of the fake root, never on the
# command line).
function Invoke-Wb([string[]]$WbArguments, [string[]]$Lines = @(), [switch]$AllowFail, [switch]$ExpectFail) {
    $wbPath = (Resolve-Path $WbExe).Path
    Write-Output "> wb $($WbArguments -join ' ')"
    $keyArgs = Get-KeyArgs
    if ($Lines.Count -gt 0) {
        Invoke-NativeText { $Lines | & $wbPath @keyArgs @WbArguments }
    } else {
        Invoke-NativeText { & $wbPath @keyArgs @WbArguments }
    }
    $code = $LASTEXITCODE
    if ($ExpectFail) {
        if ($code -eq 0) { throw "wb should have failed, and exited with 0" }
        Write-Output "  (failed as expected, exit $code)"
        return
    }
    if ($code -ne 0 -and -not $AllowFail) { throw "wb exited with $code" }
}

function Get-RootProcesses {
    Get-Process postgres, Workbench -ErrorAction SilentlyContinue |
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

# psql of the fake root against the "other" server (trust: no password).
function Invoke-SourceSql([string]$Db, [string]$Sql) {
    $psql = "$Root\bin\postgresql\current\bin\psql.exe"
    $env:PGPASSFILE = 'NUL'
    $out = Invoke-NativeText { $Sql | & $psql -X -q -h 127.0.0.1 -p $SourcePort -U postgres -d $Db -v ON_ERROR_STOP=1 -f - }
    if ($LASTEXITCODE -ne 0) { throw "psql failed: $($out -join ' ')" }
}

$DotEnv = @'
APP_NAME=Loja
APP_ENV=local
DB_CONNECTION=sqlite
MAIL_MAILER=log
'@

switch ($Action) {
    'Setup' {
        Write-Output "Folder: $Root"
        Write-Output '  bin\wb, Workbench.exe, tmp, data, www\loja-nova (.env of a Laravel project)'
        Write-Output "  data\settings.json: PostgreSQL $PgPort, MySQL 47306, Mailpit 47025/47825, web 47080/47443, DNS off"
        if (Test-Path $Cache) { Write-Output "  data\downloads copied from $Cache (no second download)" }
        Write-Output "Keys: HKCU\$KeyBase"
        if (-not $Apply) { Write-Output 'Simulation: nothing was written. Run again with -Apply.'; return }
        if (Test-Path $Root) { throw "$Root already exists: run Cleanup first." }
        New-Item -ItemType Directory -Force "$Root\bin\wb", "$Root\tmp", "$Root\data", "$Root\www\loja-nova" | Out-Null
        Copy-Item (Resolve-Path $Exe).Path "$Root\Workbench.exe"
        Copy-Item (Resolve-Path $WbExe).Path "$Root\bin\wb\wb.exe"
        if (Test-Path "$Cache\data\downloads") {
            $null = robocopy "$Cache\data\downloads" "$Root\data\downloads" /E /COPY:DT /R:1 /W:1 /NFL /NDL /NJH /NJS /NP /XD catalog
            # The manifest names the zips relative to data\downloads: it holds.
            if ($LASTEXITCODE -ge 8) { throw "robocopy failed ($LASTEXITCODE)" }
        }
        $settings = "{`n  `"schemaVersion`": 1,`n  `"accent`": `"brand`",`n  `"services`": {`n    `"mysql`": { `"autostart`": false, `"port`": 47306 },`n    `"mailpit`": { `"autostart`": false, `"smtpPort`": 47025, `"httpPort`": 47825 },`n    `"postgresql`": { `"autostart`": false, `"port`": $PgPort }`n  },`n  `"web`": { `"httpPort`": 47080, `"httpsPort`": 47443, `"phpPortBase`": 47000, `"phpChildren`": 4, `"phpMaxRequests`": 500 },`n  `"dns`": { `"enabled`": false, `"address`": `"127.0.0.1`", `"port`": 47053 }`n}`n"
        [IO.File]::WriteAllText("$Root\data\settings.json", $settings, $Utf8)
        [IO.File]::WriteAllText("$Root\www\loja-nova\.env", $DotEnv, $Utf8)
        Set-Value 'Environment' 'Path' (@("$Root\bin\wb", 'C:\Users\fake\bin') -join ';')
        Set-Value 'SystemEnvironment' 'Path' 'C:\Windows\System32;C:\Windows'
        [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$KeyBase\Run").Close()
        Write-Output 'Done.'
    }
    'Scenario' {
        Write-Output "Root: $Root. REAL downloads when not copied in Setup: PostgreSQL 18.7 (get.enterprisedb.com) and PostGIS 3.7.0 (download.osgeo.org)."
        if (-not $Apply) { Write-Output 'Simulation: nothing was run. Run again with -Apply.'; return }
        if (-not (Test-Path $Root)) { throw "$Root does not exist: run Setup first." }
        if (Get-Process Workbench -ErrorAction SilentlyContinue | Where-Object { -not $_.Path.StartsWith($Root, [StringComparison]::OrdinalIgnoreCase) }) {
            throw 'The Workbench of the tray is running: quit it first (a second copy only focuses the first).'
        }

        Write-Output "`n== 1. Install PostgreSQL and PostGIS, integrate (fake keys)"
        Invoke-Wb @('postgres', 'install', '18.7', '--apply')
        Invoke-Wb @('postgres', 'use', '18.7')
        Invoke-Wb @('postgres', 'postgis', 'install', '--apply')
        Invoke-Wb @('integrate', '--apply')
        $path = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("$KeyBase\Environment").GetValue('Path')
        if ($path -notlike "*$Root\bin\postgresql\current\bin*") { throw 'the user PATH (fake) has no bin\postgresql\current\bin' }
        Write-Output '  the fake user PATH has bin\postgresql\current\bin'

        Write-Output "`n== 2. The port and the cluster (password on the standard input)"
        Invoke-Wb @('postgres', 'config', '--port', "$PgPort", '--apply')
        Invoke-Wb @('postgres', 'init', '--remember', '--apply') -Lines @($TestPassword, $TestPassword)
        $hba = [IO.File]::ReadAllText("$Root\data\postgresql\18\pg_hba.conf")
        if ($hba -match 'trust') { throw 'pg_hba.conf of Workbench has trust' }
        Write-Output '  pg_hba.conf: the loopback only, scram-sha-256'

        Write-Output "`n== 3. The other server (plays the PostgreSQL 17 of Windows) on $SourcePort"
        $bin = "$Root\bin\postgresql\current\bin"
        $src = "$Root\tmp\source-17"
        $out = Invoke-NativeText { & "$bin\initdb.exe" -D $src -U postgres -E UTF8 --locale=C --lc-messages=C --auth=trust --no-instructions }
        if ($LASTEXITCODE -ne 0) { throw "initdb of the source failed: $($out -join ' ')" }
        $argText = ConvertTo-ArgText @('-D', $src, '-p', "$SourcePort", '-c', 'listen_addresses=127.0.0.1', '-c', 'logging_collector=off')
        Start-Process -FilePath "$bin\postgres.exe" -ArgumentList $argText -WindowStyle Hidden | Out-Null
        $deadline = (Get-Date).AddSeconds(60)
        while ($true) {
            $c = New-Object System.Net.Sockets.TcpClient
            try { $c.Connect('127.0.0.1', $SourcePort); $c.Close(); break } catch { $c.Close() }
            if ((Get-Date) -gt $deadline) { throw 'the source did not start' }
            Start-Sleep -Milliseconds 500
        }
        Start-Sleep -Seconds 2
        Invoke-SourceSql 'postgres' "CREATE ROLE shopapp LOGIN PASSWORD 'Shop-App-Pass-12';`nCREATE DATABASE shop OWNER shopapp;`n"
        Invoke-SourceSql 'shop' @"
CREATE EXTENSION postgis;
CREATE EXTENSION unaccent;
CREATE TABLE public.lojas (id serial PRIMARY KEY, nome text, cidade text, geom geometry(Point, 4326));
INSERT INTO public.lojas (nome, cidade, geom) SELECT 'Loja ' || g, 'Cidade ' || (g % 30), ST_SetSRID(ST_MakePoint(-46 - g / 1000.0, -23 - g / 1000.0), 4326) FROM generate_series(1, 2000) g;
CREATE INDEX lojas_geom ON public.lojas USING gist (geom);
ALTER TABLE public.lojas OWNER TO shopapp;
"@
        Write-Output '  shop: PostGIS, unaccent and 2000 rows'

        try {
            Write-Output "`n== 4. The tray starts PostgreSQL"
            Invoke-Wb @('service', 'start', 'postgresql')
            Invoke-Wb @('postgres', 'status')

            Write-Output "`n== 5. The migration: dump, restore, the inventories compared"
            Invoke-Wb @('postgres', 'migrate', 'dump', '--from-port', "$SourcePort", '--apply')
            $dir = Get-ChildItem "$Root\data\backup\postgresql" -Directory -Filter '*-migrate' | Sort-Object Name | Select-Object -Last 1
            Invoke-Wb @('postgres', 'migrate', 'restore', $dir.FullName, '--apply')

            Write-Output "`n== 6. Bancos: a database for www\loja-nova, its .env, the check, export and import"
            Invoke-Wb @('db', 'create', 'postgres', '--project', "$Root\www\loja-nova", '--write-env', '--apply')
            $envNow = [IO.File]::ReadAllText("$Root\www\loja-nova\.env")
            if ($envNow -notmatch 'DB_CONNECTION=pgsql' -or $envNow -notmatch "DB_PORT=$PgPort") { throw 'the .env was not written' }
            Write-Output '  the .env has DB_CONNECTION=pgsql and the port (the password is not printed)'
            Invoke-Wb @('db', 'check')
            Invoke-Wb @('db', 'export', 'postgres', 'shop', '--out', "$Root\tmp\shop.sql")
            Invoke-Wb @('db', 'import', 'postgres', 'loja_nova', "$Root\tmp\shop.sql", '--apply')
            Invoke-Wb @('db', 'list', '--engine', 'postgres')

            Write-Output "`n== 7. A backup"
            Invoke-Wb @('postgres', 'backup', '--apply')

            Write-Output "`n== 8. The clean stop, then a start again"
            Invoke-Wb @('service', 'stop', 'postgresql')
            # The supervisor keeps its log open for writing: read it shared.
            $fs = New-Object IO.FileStream("$Root\data\logs\postgresql.log", [IO.FileMode]::Open, [IO.FileAccess]::Read, ([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete))
            try { $log = (New-Object IO.StreamReader($fs)).ReadToEnd() } finally { $fs.Close() }
            if ($log -notmatch 'database system is shut down') { throw 'the log has no clean stop' }
            Write-Output '  the log says: database system is shut down'
            Invoke-Wb @('service', 'start', 'postgresql')
        } finally {
            Invoke-NativeText { & "$bin\pg_ctl.exe" stop -D $src -m fast -w } | Out-Null
        }

        Write-Output "`n== 9. The tray killed: no postgres.exe of the fake root left"
        $tray = Get-Process Workbench -ErrorAction SilentlyContinue | Where-Object { $_.Path.StartsWith($Root, [StringComparison]::OrdinalIgnoreCase) }
        $tray | Stop-Process -Force
        Start-Sleep -Seconds 3
        $left = @(Get-RootProcesses)
        Write-Output "  processes of the fake root left: $($left.Count)"
        if ($left.Count) { throw 'processes left after the tray was killed' }
        Write-Output "`nThe phase 12 steps passed."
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
        Write-Output "End the processes of $Root, send it to the Recycle Bin (junctions removed as links first) and remove HKCU\$KeyBase."
        if (-not $Apply) { Write-Output 'Simulation: nothing was removed. Run again with -Apply.'; return }
        if (-not $Root.StartsWith((Join-Path $Temp 'workbench-tests'))) { throw "Unexpected folder: $Root" }
        Get-RootProcesses | Stop-Process -Force
        Start-Sleep -Seconds 2
        foreach ($link in @("$Root\bin\postgresql\current")) {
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
