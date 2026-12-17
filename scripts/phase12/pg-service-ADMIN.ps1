<#
.SYNOPSIS
  Phase 12 (RUN ELEVATED, by the user): after the migration, sets the
  PostgreSQL service of Windows to manual start and stops it.

.DESCRIPTION
  Changes only the service (default postgresql-x64-17): start type
  Automatic -> Manual, then Stop-Service (the service stops PostgreSQL
  cleanly, a fast shutdown). Nothing is uninstalled; the folder of the
  service and its data stay as they are: they are the way back (-Undo).

  Its bin folder is not in the system PATH of this PC (only in the user
  PATH, after the entries of Workbench, which win): no PATH is changed.

  Before anything, it checks that the migration was compared: a folder
  C:\workbench\data\backup\postgresql\<ts>-migrate with after\inventory.json.
  Without it, it stops (-SkipMigrationCheck goes on anyway).

  Without -Apply it only shows the plan. -Apply refuses to run without
  elevation. The backup (actions.json and the output of sc qc) goes to
  C:\workbench\data\backup\<timestamp>-pg-service\.

.PARAMETER Undo
  Backup folder of a previous -Apply run: the start type back, and the
  service started again if it was running (only when port 5432 is free:
  stop the PostgreSQL of Workbench or change its port first).

.EXAMPLE
  .\pg-service-ADMIN.ps1
  .\pg-service-ADMIN.ps1 -Apply
  .\pg-service-ADMIN.ps1 -Undo C:\workbench\data\backup\<timestamp>-pg-service -Apply
#>
[CmdletBinding()]
param(
    [switch]$Apply,
    [string]$Undo,
    [string]$ServiceName = 'postgresql-x64-17',
    [switch]$SkipMigrationCheck,
    [string]$Root = 'C:\workbench'
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$BackupRoot = Join-Path $Root 'data\backup'

function Write-Mark([string]$Mark, [string]$Text) { Write-Host ("  [{0}] {1}" -f $Mark, $Text) }
function Stop-Script([string]$Message, [int]$Code = 1) {
    Write-Host ''
    Write-Host "STOP: $Message" -ForegroundColor Red
    exit $Code
}
function Test-IsAdmin {
    $id = [Security.Principal.WindowsIdentity]::GetCurrent()
    return (New-Object Security.Principal.WindowsPrincipal $id).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

function New-BackupDir {
    $dir = Join-Path $BackupRoot ((Get-Date -Format 'yyyyMMdd-HHmmss') + '-pg-service')
    $n = 2
    while (Test-Path -LiteralPath $dir) { $dir = "$dir-$n"; $n++ }
    New-Item -ItemType Directory -Path $dir -Force | Out-Null
    return $dir
}

function Save-Json($Object, [string]$Path) {
    $json = $Object | ConvertTo-Json -Depth 6
    [System.IO.File]::WriteAllText($Path, $json, (New-Object System.Text.UTF8Encoding $false))
}

function Get-PgService {
    $s = Get-CimInstance Win32_Service -Filter ("Name = '{0}'" -f $ServiceName.Replace("'", "''"))
    if ($null -eq $s) { Stop-Script "There is no service named $ServiceName." }
    return $s
}

# The PIDs listening on a TCP port (IPv4 and IPv6).
function Get-PortOwners([int]$Port) {
    $owners = @()
    foreach ($line in @(netstat -ano -p TCP) + @(netstat -ano -p TCPv6)) {
        if ($line -match ('^\s*TCP\s+(\S+):' + $Port + '\s+\S+\s+LISTENING\s+(\d+)')) { $owners += [int]$Matches[2] }
    }
    return @($owners | Select-Object -Unique)
}

Write-Host ''
if ($Apply) { Write-Host '== pg-service-ADMIN: APPLY' -ForegroundColor Yellow } else { Write-Host '== pg-service-ADMIN: simulation (nothing is changed; -Apply applies)' }
Write-Host "  Service: $ServiceName"
if ($Apply -and -not (Test-IsAdmin)) { Stop-Script 'Run this script from an elevated PowerShell (Run as administrator).' }

$svc = Get-PgService

# ---------------------------------------------------------------- undo
if ($Undo) {
    $a = Get-Content -Raw -LiteralPath (Join-Path $Undo 'actions.json') | ConvertFrom-Json
    if ($a.service.name -ne $ServiceName) { Stop-Script ("The backup is of the service {0}." -f $a.service.name) }
    $mode = switch ($a.service.startMode) { 'Auto' { 'Automatic' } 'Manual' { 'Manual' } 'Disabled' { 'Disabled' } default { $null } }
    if ($null -eq $mode) { Stop-Script ("Unexpected start mode {0} in the backup." -f $a.service.startMode) }
    Write-Host ''
    Write-Host 'Undo:'
    Write-Mark '+' ("Start type: {0} -> {1}" -f $svc.StartMode, $mode)
    $start = ($a.service.state -eq 'Running' -and $svc.State -ne 'Running')
    if ($start) {
        $owners = @(Get-PortOwners 5432)
        if ($owners.Count -gt 0) {
            Write-Mark '!' ("Port 5432 is in use (PID {0}): the service is not started. Stop the PostgreSQL of Workbench or change its port (wb postgres config --port), then: Start-Service {1}" -f ($owners -join ', '), $ServiceName)
            $start = $false
        } else {
            Write-Mark '+' "Start the service $ServiceName"
        }
    }
    if (-not $Apply) { exit 0 }
    Set-Service -Name $ServiceName -StartupType $mode
    if ($start) { Start-Service -Name $ServiceName }
    Write-Mark 'v' 'Restored.'
    exit 0
}

# ---------------------------------------------------------------- checks
Write-Host ''
Write-Host 'The migration:'
$migrated = @()
$pgBackups = Join-Path $Root 'data\backup\postgresql'
if (Test-Path -LiteralPath $pgBackups) {
    $migrated = @(Get-ChildItem -LiteralPath $pgBackups -Directory -Filter '*-migrate*' | Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName 'after\inventory.json') })
}
if ($migrated.Count -gt 0) {
    Write-Mark 'v' ("Compared: {0}" -f ($migrated | Sort-Object Name | Select-Object -Last 1).FullName)
} elseif ($SkipMigrationCheck) {
    Write-Mark '!' 'No compared migration in data\backup\postgresql (going on: -SkipMigrationCheck).'
} else {
    Stop-Script 'No compared migration in data\backup\postgresql (wb postgres migrate dump / restore first). -SkipMigrationCheck goes on anyway.' 2
}

# ---------------------------------------------------------------- plan
Write-Host ''
Write-Host "Service $ServiceName ($($svc.DisplayName)):"
Write-Mark '=' ("Account: {0}" -f $svc.StartName)
Write-Mark '=' ("Executable: {0}" -f $svc.PathName)
$changeMode = ($svc.StartMode -ne 'Manual' -and $svc.StartMode -ne 'Disabled')
$stop = ($svc.State -eq 'Running')
if ($changeMode) { Write-Mark '-' ("Start type {0} -> Manual" -f $svc.StartMode) } else { Write-Mark '=' ("Start type {0} (kept)" -f $svc.StartMode) }
if ($stop) { Write-Mark '-' ("Stop it (now {0}, PID {1})" -f $svc.State, $svc.ProcessId) } else { Write-Mark '=' ("State {0} (nothing to stop)" -f $svc.State) }
Write-Mark '=' 'Not uninstalled; its folder and its data stay as they are (the way back).'
if (-not $Apply) { exit 0 }
if (-not $changeMode -and -not $stop) { Write-Mark '=' 'Nothing to change.'; exit 0 }

# ---------------------------------------------------------------- apply
$backup = New-BackupDir
$qc = & sc.exe qc $ServiceName 2>&1
[System.IO.File]::WriteAllText((Join-Path $backup 'sc-qc.txt'), ($qc -join "`r`n"), (New-Object System.Text.UTF8Encoding $false))
Save-Json ([ordered]@{
    script  = 'pg-service-ADMIN'
    service = [ordered]@{ name = $ServiceName; startMode = $svc.StartMode; state = $svc.State; pathName = $svc.PathName }
}) (Join-Path $backup 'actions.json')
if ($changeMode) { Set-Service -Name $ServiceName -StartupType Manual; Write-Mark 'v' 'Start type: Manual' }
if ($stop) {
    Stop-Service -Name $ServiceName
    (Get-Service -Name $ServiceName).WaitForStatus('Stopped', [TimeSpan]::FromSeconds(120))
    Write-Mark 'v' 'Stopped.'
}
Write-Host ''
Write-Mark 'v' ("Done. Backup: {0}" -f $backup)
Write-Host '  Next: wb postgres config --port 5432 --apply, then restart PostgreSQL in the tray.'
Write-Host ("  Way back: .\pg-service-ADMIN.ps1 -Undo `"{0}`" -Apply" -f $backup)
