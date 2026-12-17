<#
.SYNOPSIS
  Phase 8: the MySQL of Laragon before the copy of its data. Inventory
  ("before") and a clean, slow stop. Never starts or configures Laragon.

.DESCRIPTION
  Run it in your own PowerShell, with only the MySQL of Laragon running
  (start it in Laragon first: Menu > MySQL > Start). The MySQL root
  password is asked by wb.exe in this console, without echo; it goes to
  mysql.exe only in its environment (MYSQL_PWD). Nothing is written to
  C:\laragon.

  Status     reads how the last server on C:\laragon\data\mysql-8.4 ended
             (wb mysql migrate-laragon, simulation).
  Inventory  wb mysql inventory against 127.0.0.1:3306 with the client of
             Laragon: databases, tables, exact rows, CHECKSUM TABLE, users
             (no hashes), saved in C:\workbench\data\backup\mysql\<ts>-inventory-laragon-before.
  Shutdown   SET GLOBAL innodb_fast_shutdown = 0, SHUTDOWN, then waits and
             checks: no .pid left and the log ends with "Shutdown complete".
             Only with -Apply.

.EXAMPLE
  .\laragon-mysql.ps1 -Action Status
  .\laragon-mysql.ps1 -Action Inventory
  .\laragon-mysql.ps1 -Action Shutdown
  .\laragon-mysql.ps1 -Action Shutdown -Apply
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidateSet('Status', 'Inventory', 'Shutdown')]
    [string]$Action,
    # The wb.exe to use (default: the one of C:\workbench, else this repository's).
    [string]$Wb = '',
    [string]$DataDir = 'C:\laragon\data\mysql-8.4',
    [string]$Client = 'C:\laragon\bin\mysql\mysql-8.4.3-winx64\bin',
    [int]$Port = 3306,
    [switch]$Apply
)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'

if (-not $Wb) {
    $Wb = 'C:\workbench\bin\wb\wb.exe'
    $repo = Join-Path $PSScriptRoot '..\..\target\release\wb.exe'
    if ((Test-Path $repo) -and ((Get-Item $repo).LastWriteTime -gt (Get-Item $Wb).LastWriteTime)) { $Wb = (Resolve-Path $repo).Path }
}
if (-not (Test-Path $Wb)) { throw "wb.exe not found: $Wb" }
if (-not (Test-Path (Join-Path $Client 'mysql.exe'))) { throw "mysql.exe not found in $Client" }

# Interactive: wb asks the password in this console (stdin and the prompt
# must not be redirected).
function Invoke-WbHere([string[]]$WbArguments) {
    Write-Output "> wb $($WbArguments -join ' ')"
    & $Wb @WbArguments
    if ($LASTEXITCODE -ne 0) { throw "wb exited with $LASTEXITCODE" }
}

switch ($Action) {
    'Status' {
        & $Wb mysql migrate-laragon --from $DataDir
        $running = Get-Process mysqld -ErrorAction SilentlyContinue
        if ($running) {
            foreach ($p in $running) { Write-Output "mysqld.exe running: PID $($p.Id), $($p.Path)" }
        } else {
            Write-Output 'No mysqld.exe is running.'
        }
    }
    'Inventory' {
        Invoke-WbHere @('mysql', 'inventory', '--client', $Client, '--port', "$Port", '--label', 'laragon-before', '--ask')
    }
    'Shutdown' {
        $args2 = @('mysql', 'shutdown-other', '--datadir', $DataDir, '--port', "$Port", '--client', $Client)
        if ($Apply) { $args2 += '--apply' }
        Invoke-WbHere $args2
    }
}
