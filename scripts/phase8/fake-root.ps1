<#
.SYNOPSIS
  Fake Workbench root for the phase 8 tests (supervisor, MySQL, Mailpit),
  with real downloads, a COPY of the data of Laragon and high ports,
  without touching C:\workbench\bin, C:\laragon or the real environment.

.DESCRIPTION
  Setup creates %TEMP%\workbench-tests\phase8 with:
    - bin\mysql, bin\mailpit, bin\wb, etc\php\profile.json and
      etc\ssl\cacert.pem (copies), tmp and data;
    - data\settings.json with high ports: MySQL 47306, Mailpit SMTP 47025
      and web 47825 (never 3306, 1025 or 8025);
    - Workbench.exe (a copy of target\release\Workbench.exe), which wb
      opens when a service starts with the tray closed;
    - laragon\data\mysql-8.4: a COPY of C:\laragon\data\mysql-8.4 (read
      only; robocopy), and laragon\usr\laragon.ini with [mysql] Use=-1;
    - fake keys HKCU\Software\WorkbenchTest\phase8\{Environment,
      SystemEnvironment,Run}.

  Scenario runs the acceptance criteria with wb.exe. REAL downloads: MySQL
  8.4.13.1 and 8.4.3 (cdn.mysql.com, about 540 MB) and Mailpit (GitHub). The
  MySQL root password of the copied data (the one of Laragon) is asked
  three times by wb in this console, without echo.
    1. installs them (MD5 / digest checked);
    2. integrates the fake environment (junctions, bin\mysql\current\bin);
    3. the "Laragon" stage: the copy runs on MySQL 8.4.3 at 127.0.0.1:47307
       (InnoDB recovers it), inventory "before", clean slow stop;
    4. wb mysql migrate-laragon (copy checked file by file);
    5. wb service start mysql: the tray (Workbench.exe of the fake root)
       starts MySQL 8.4.13.1, which upgrades the copy; inventory "after";
       wb mysql compare;
    6. Mailpit: a mail() of php.exe (-n, SMTP=127.0.0.1, smtp_port=47025)
       shows up in the counter of its API;
    7. Workbench.exe killed (taskkill /F): no mysqld or mailpit of the
       fake root left;
    8. a listener on 47306: the start is refused and names the process;
    9. MySQL starts again (recovery in the log) and stops cleanly
       ("Shutdown complete" in data\logs\mysql.log);
   10. wb doctor.
  -Conflict adds: MySQL 8.4.3 on 0.0.0.0:47306 next to the Workbench one on
  127.0.0.1:47306 (as "Start All" of Laragon would). Windows may show the
  Firewall prompt for that mysqld: choose Cancel.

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
  .\fake-root.ps1 -Action Wb -WbArgs service,list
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
    [string]$LaragonData = 'C:\laragon\data\mysql-8.4',
    [switch]$Conflict,
    [switch]$Apply
)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'

if (-not $Exe) { $Exe = Join-Path $PSScriptRoot '..\..\target\release\Workbench.exe' }
if (-not $WbExe) { $WbExe = Join-Path $PSScriptRoot '..\..\target\release\wb.exe' }

$Temp = (Get-Item -LiteralPath $env:TEMP).FullName
$Root = Join-Path $Temp 'workbench-tests\phase8'
$KeyBase = 'Software\WorkbenchTest\phase8'
$RealRoot = 'C:\workbench'
$MysqlPort = 47306
$LaragonPort = 47307
$SmtpPort = 47025
$WebPort = 47825
$FakeLaragon = Join-Path $Root 'laragon\data\mysql-8.4'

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

# Output captured (no prompt).
function Invoke-Wb([string[]]$WbArguments, [switch]$AllowFail) {
    $wbPath = (Resolve-Path $WbExe).Path
    Write-Output "> wb $($WbArguments -join ' ')"
    $keyArgs = Get-KeyArgs
    Invoke-NativeText { & $wbPath @keyArgs @WbArguments }
    if ($LASTEXITCODE -ne 0 -and -not $AllowFail) { throw "wb exited with $LASTEXITCODE" }
}

# Interactive: wb asks the password in this console.
function Invoke-WbHere([string[]]$WbArguments, [switch]$AllowFail) {
    $wbPath = (Resolve-Path $WbExe).Path
    Write-Host "> wb $($WbArguments -join ' ')"
    $keyArgs = Get-KeyArgs
    & $wbPath @keyArgs @WbArguments
    if ($LASTEXITCODE -ne 0 -and -not $AllowFail) { throw "wb exited with $LASTEXITCODE" }
}

function Get-RootProcesses {
    Get-Process mysqld, mailpit, Workbench -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -and $_.Path.StartsWith($Root, [StringComparison]::OrdinalIgnoreCase) }
}

# Waits for the port; stops at once (with the end of the log) when the
# process it waits for has exited.
function Wait-Port([int]$Port, [bool]$Open, [int]$Seconds = 120, $Process = $null, [string]$Log = '') {
    $deadline = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $deadline) {
        $c = New-Object System.Net.Sockets.TcpClient
        try { $c.Connect('127.0.0.1', $Port); $up = $true } catch { $up = $false } finally { $c.Close() }
        if ($up -eq $Open) { return }
        if ($Open -and $null -ne $Process -and $Process.HasExited) {
            if ($Log -and (Test-Path $Log)) { Get-Content $Log -Tail 15 | ForEach-Object { Write-Host "    $_" } }
            throw "the process exited (code $($Process.ExitCode)) before port $Port opened; see $Log"
        }
        Start-Sleep -Milliseconds 500
    }
    throw "port $Port did not become $(if ($Open) { 'open' } else { 'closed' }) in $Seconds s"
}

# Windows PowerShell 5.1 does not quote the arguments of Start-Process (nor
# of a command line built by hand): the root has a space (C:\Users\<name with
# space>\...), so every value with a space is quoted here.
function ConvertTo-ArgText([string[]]$Values) {
    ($Values | ForEach-Object {
        if ($_ -match '[\s"]') { '"' + ($_ -replace '"', '\"') + '"' } else { $_ }
    }) -join ' '
}

function Start-LaragonStage([string]$Bind, [int]$Port) {
    $mysqld = Join-Path $Root 'bin\mysql\mysql-8.4.3-winx64\bin\mysqld.exe'
    $log = Join-Path $Root "laragon\mysqld-$Port.log"
    # Like Laragon: the error log is mysqld.log in the data folder, where
    # shutdown-other and migrate-laragon look for "Shutdown complete".
    $a = ConvertTo-ArgText @('--no-defaults', "--datadir=$FakeLaragon", "--port=$Port", "--bind-address=$Bind", '--mysqlx=OFF', "--tmpdir=$Root\tmp", "--log-error=$FakeLaragon\mysqld.log")
    # Write-Host: the only output of this function is the process.
    Write-Host "  start $mysqld $a"
    Start-Process -FilePath $mysqld -ArgumentList $a -WindowStyle Hidden -PassThru -RedirectStandardError $log
}

switch ($Action) {
    'Setup' {
        $userPath = @("$Root\bin\wb", "$Root\bin\php\current", 'C:\Users\fake\bin') -join ';'
        Write-Output "Folder: $Root"
        Write-Output '  bin\mysql, bin\mailpit, bin\wb, etc (profile.json, cacert.pem), tmp, data'
        Write-Output "  data\settings.json: MySQL $MysqlPort, Mailpit SMTP $SmtpPort and web $WebPort"
        Write-Output "  Workbench.exe: copy of $Exe"
        Write-Output "  laragon\data\mysql-8.4: COPY of $LaragonData (robocopy, read only); laragon\usr\laragon.ini"
        Write-Output "Keys: HKCU\$KeyBase (Environment\Path = $userPath; SystemEnvironment\Path; Run)"
        if (-not $Apply) { Write-Output 'Simulation: nothing was written. Run again with -Apply.'; return }
        if (Test-Path $Root) { throw "$Root already exists: run Cleanup first." }
        if (Get-Process mysqld -ErrorAction SilentlyContinue | Where-Object { $_.Path -like 'C:\laragon\*' }) {
            throw 'The MySQL of Laragon is running: the copy must be taken with it stopped.'
        }
        New-Item -ItemType Directory -Force "$Root\bin\mysql", "$Root\bin\mailpit", "$Root\bin\php", "$Root\bin\wb", "$Root\etc\php", "$Root\etc\ssl", "$Root\tmp", "$Root\data", "$Root\laragon\usr" | Out-Null
        Copy-Item "$RealRoot\etc\php\profile.json" "$Root\etc\php\profile.json"
        Copy-Item "$RealRoot\etc\ssl\cacert.pem" "$Root\etc\ssl\cacert.pem"
        Copy-Item (Resolve-Path $Exe).Path "$Root\Workbench.exe"
        Copy-Item (Resolve-Path $WbExe).Path "$Root\bin\wb\wb.exe"
        $settings = "{`n  `"schemaVersion`": 1,`n  `"accent`": `"brand`",`n  `"services`": {`n    `"mysql`": { `"autostart`": false, `"port`": $MysqlPort },`n    `"mailpit`": { `"autostart`": false, `"smtpPort`": $SmtpPort, `"httpPort`": $WebPort }`n  }`n}`n"
        [System.IO.File]::WriteAllText("$Root\data\settings.json", $settings, (New-Object System.Text.UTF8Encoding $false))
        Set-Content -LiteralPath "$Root\laragon\usr\laragon.ini" -Value "[mysql]`r`nUse=-1" -Encoding ASCII
        $null = robocopy $LaragonData $FakeLaragon /E /COPY:DT /R:1 /W:1 /NFL /NDL /NJH /NJS /NP
        if ($LASTEXITCODE -ge 8) { throw "robocopy failed ($LASTEXITCODE)" }
        Set-Value 'Environment' 'Path' $userPath
        Set-Value 'SystemEnvironment' 'Path' 'C:\Windows\System32;C:\Windows'
        [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$KeyBase\Run").Close()
        Write-Output 'Done.'
    }
    'Scenario' {
        Write-Output "Root: $Root. REAL downloads: MySQL 8.4.13.1 and 8.4.3 (about 540 MB), Mailpit (GitHub)."
        Write-Output 'The MySQL root password of the copy (the one of Laragon) is asked three times, in this console.'
        if (-not $Apply) { Write-Output 'Simulation: nothing was run. Run again with -Apply.'; return }
        if (-not (Test-Path $Root)) { throw "$Root does not exist: run Setup first." }
        if (Get-Process Workbench -ErrorAction SilentlyContinue | Where-Object { -not $_.Path.StartsWith($Root, [StringComparison]::OrdinalIgnoreCase) }) {
            throw 'The Workbench of the tray is running: quit it first (a second copy only focuses the first).'
        }

        Write-Output "`n== 1. Install"
        # A second run skips what is already installed.
        foreach ($v in @('8.4.13.1', '8.4.3')) {
            if (Test-Path "$Root\bin\mysql\mysql-$v-winx64") { Write-Output "  MySQL $v already installed" }
            else { Invoke-Wb @('mysql', 'install', $v, '--apply') }
        }
        if (Get-ChildItem "$Root\bin\mailpit" -Directory -Filter 'mailpit-*' -ErrorAction SilentlyContinue) { Write-Output '  Mailpit already installed' }
        else { Invoke-Wb @('mailpit', 'install', 'latest', '--apply') }
        Invoke-Wb @('mysql', 'use', '8.4.13.1')
        Invoke-Wb @('mailpit', 'use', 'latest') -AllowFail

        Write-Output "`n== 2. Integrate (fake keys)"
        Invoke-Wb @('integrate', '--apply')

        # A second run keeps the copy made by the first (and its inventory
        # "before"): steps 3 and 4 are skipped.
        $copied = (Test-Path "$Root\data\mysql\8.4\mysql") -and [bool](Get-ChildItem "$Root\data\backup\mysql" -Directory -Filter '*inventory-before' -ErrorAction SilentlyContinue)
        if ($copied) {
            Write-Output "`n== 3 and 4. Already copied: $Root\data\mysql\8.4 (the inventory before is kept)"
        } else {
            Write-Output "`n== 3. The Laragon stage: the copy on MySQL 8.4.3, 127.0.0.1:$LaragonPort"
            $stage = Start-LaragonStage '127.0.0.1' $LaragonPort
            Wait-Port $LaragonPort $true 180 $stage (Join-Path $FakeLaragon 'mysqld.log')
            $client843 = Join-Path $Root 'bin\mysql\mysql-8.4.3-winx64\bin'
            Invoke-WbHere @('mysql', 'inventory', '--client', $client843, '--port', "$LaragonPort", '--label', 'before', '--ask')
            Invoke-WbHere @('mysql', 'shutdown-other', '--datadir', $FakeLaragon, '--port', "$LaragonPort", '--client', $client843, '--apply')
            $stage.WaitForExit(60000) | Out-Null
            Write-Output "  mysqld 8.4.3 exited: $($stage.HasExited)"

            Write-Output "`n== 4. Copy"
            Invoke-Wb @('mysql', 'migrate-laragon', '--from', $FakeLaragon, '--apply')
        }

        Write-Output "`n== 5. Start through the tray (upgrade of the copy), inventory after, compare"
        Invoke-Wb @('service', 'start', 'mysql')
        Invoke-WbHere @('mysql', 'inventory', '--label', 'after', '--ask')
        $inv = Get-ChildItem "$Root\data\backup\mysql" -Directory | Sort-Object Name
        $before = ($inv | Where-Object Name -like '*inventory-before' | Select-Object -Last 1).FullName
        $after = ($inv | Where-Object Name -like '*inventory-after' | Select-Object -Last 1).FullName
        Invoke-Wb @('mysql', 'compare', "$before\inventory.json", "$after\inventory.json") -AllowFail

        Write-Output "`n== 6. Mailpit and mail() of PHP"
        Invoke-Wb @('service', 'start', 'mailpit')
        $php = Join-Path $RealRoot 'bin\php\current\php.exe'
        $code = "var_dump(mail('dev@workbench.test', 'Workbench fase 8', 'teste do mail() do PHP'));"
        Invoke-NativeText { & $php -n -d SMTP=127.0.0.1 -d smtp_port=$SmtpPort -d sendmail_from=php@workbench.test -r $code }
        Start-Sleep -Seconds 1
        Invoke-Wb @('mailpit', 'count')

        Write-Output "`n== Optional: two MySQL on the same port"
        if ($Conflict) {
            $second = Start-LaragonStage '0.0.0.0' $MysqlPort
            Start-Sleep -Seconds 15
            Write-Output "  the 8.4.3 on 0.0.0.0:$MysqlPort is running: $(-not $second.HasExited)"
            Invoke-NativeText { Get-NetTCPConnection -LocalPort $MysqlPort -State Listen | Format-Table LocalAddress, LocalPort, OwningProcess -AutoSize | Out-String }
            Invoke-Wb @('service', 'list')
            if (-not $second.HasExited) { Stop-Process -Id $second.Id -Force }
        } else {
            Write-Output '  skipped (-Conflict runs it)'
        }

        Write-Output "`n== 7. Workbench.exe killed: no service left"
        Get-RootProcesses | Format-Table Id, ProcessName, Path -AutoSize | Out-String | Write-Output
        Invoke-NativeText { taskkill.exe /F /IM Workbench.exe }
        Start-Sleep -Seconds 3
        $left = @(Get-RootProcesses)
        Write-Output "  processes of the fake root left: $($left.Count)"

        Write-Output "`n== 8. Busy port"
        $l = New-Object System.Net.Sockets.TcpListener ([System.Net.IPAddress]::Loopback), $MysqlPort
        $l.Start()
        try { Invoke-Wb @('service', 'start', 'mysql') -AllowFail } finally { $l.Stop() }

        Write-Output "`n== 9. Start again (recovery), clean stop"
        Invoke-Wb @('service', 'start', 'mysql')
        Invoke-Wb @('service', 'stop', 'mysql')
        Invoke-NativeText { Select-String -Path "$Root\data\logs\mysql.log" -Pattern 'not clean|crash recovery|Database was not shutdown normally|Shutdown complete' | ForEach-Object { $_.Line } }

        Write-Output "`n== 10. Doctor"
        Invoke-Wb @('doctor') -AllowFail
        Invoke-NativeText { taskkill.exe /F /IM Workbench.exe } | Out-Null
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
        Invoke-WbHere $WbArgs -AllowFail
        exit $LASTEXITCODE
    }
    'Cleanup' {
        Write-Output "End the processes of $Root, send it to the Recycle Bin (junctions removed as links first) and remove HKCU\$KeyBase."
        if (-not $Apply) { Write-Output 'Simulation: nothing was removed. Run again with -Apply.'; return }
        if (-not $Root.StartsWith((Join-Path $Temp 'workbench-tests'))) { throw "Unexpected folder: $Root" }
        Get-RootProcesses | Stop-Process -Force
        Start-Sleep -Seconds 2
        foreach ($link in @("$Root\bin\php\current", "$Root\bin\mysql\current", "$Root\bin\mailpit\current")) {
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
