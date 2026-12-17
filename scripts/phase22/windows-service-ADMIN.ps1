<#
.SYNOPSIS
  Phase 22 (RUN ELEVATED, by the user): sets a Windows service that competes
  with the Workbench (IIS, Apache, MySQL, MariaDB, Nginx) to manual start and
  stops it.

.DESCRIPTION
  Changes only the named service: start type Automatic -> Manual, then
  Stop-Service. Nothing is uninstalled and no file of the service is touched.
  Only the services "wb conflicts" reports are accepted: W3SVC and the names
  that start with apache, httpd, mysql, mariadb or nginx. Services that
  depend on it are not forced to stop: the script stops and says so.

  Without -Apply it only shows the plan. -Apply refuses to run without
  elevation. The backup (actions.json and the output of sc qc) goes to
  C:\workbench\data\backup\<timestamp>-windows-service\.

.PARAMETER Name
  The service, as "wb conflicts" shows it (W3SVC, MySQL80...).

.PARAMETER Undo
  Backup folder of a previous -Apply run: the start type back, and the
  service started again if it was running.

.PARAMETER FakeServices
  For the tests only: a JSON file with a list of services ({name, display,
  startMode, state}). Nothing real is read or changed, and no elevation is
  needed.

.EXAMPLE
  .\windows-service-ADMIN.ps1 -Name W3SVC
  .\windows-service-ADMIN.ps1 -Name W3SVC -Apply
  .\windows-service-ADMIN.ps1 -Undo C:\workbench\data\backup\<timestamp>-windows-service -Apply
#>
[CmdletBinding()]
param(
    [switch]$Apply,
    [string]$Name,
    [string]$Undo,
    [string]$Root = 'C:\workbench',
    [string]$FakeServices
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$BackupRoot = Join-Path $Root 'data\backup'
$Utf8 = New-Object System.Text.UTF8Encoding $false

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

# The services "wb conflicts" reports (doctor::is_competing_service).
function Test-Competing([string]$Service) {
    $n = $Service.ToLowerInvariant()
    if ($n -eq 'w3svc') { return $true }
    foreach ($prefix in 'apache', 'httpd', 'mysql', 'mariadb', 'nginx') {
        if ($n.StartsWith($prefix)) { return $true }
    }
    return $false
}

function Read-Fake {
    return @(Get-Content -Raw -LiteralPath $FakeServices | ConvertFrom-Json | ForEach-Object { $_ })
}

# name, display, startMode (Auto, Manual, Disabled), state (Running, Stopped).
function Get-Target([string]$Service) {
    if ($FakeServices) {
        $s = Read-Fake | Where-Object { $_.name -eq $Service } | Select-Object -First 1
        if ($null -eq $s) { Stop-Script "There is no service named $Service." }
        return [pscustomobject]@{ name = $s.name; display = $s.display; startMode = $s.startMode; state = $s.state; pathName = '' }
    }
    $s = Get-CimInstance Win32_Service -Filter ("Name = '{0}'" -f $Service.Replace("'", "''"))
    if ($null -eq $s) { Stop-Script "There is no service named $Service." }
    return [pscustomobject]@{ name = $s.Name; display = $s.DisplayName; startMode = $s.StartMode; state = $s.State; pathName = $s.PathName }
}

function Set-Fake([string]$Service, [string]$Field, [string]$Value) {
    $all = Read-Fake
    foreach ($s in $all) { if ($s.name -eq $Service) { $s.$Field = $Value } }
    [System.IO.File]::WriteAllText($FakeServices, (ConvertTo-Json -InputObject $all -Depth 4), $Utf8)
}

function Set-TargetStartMode([string]$Service, [string]$Mode) {
    if ($FakeServices) { Set-Fake $Service 'startMode' $Mode; return }
    $type = switch ($Mode) { 'Auto' { 'Automatic' } default { $Mode } }
    Set-Service -Name $Service -StartupType $type
}

function Stop-Target([string]$Service) {
    if ($FakeServices) { Set-Fake $Service 'state' 'Stopped'; return }
    $running = @((Get-Service -Name $Service).DependentServices | Where-Object { $_.Status -eq 'Running' })
    if ($running.Count -gt 0) {
        Stop-Script ("Other services depend on {0} and are running ({1}): stop them first." -f $Service, (($running | ForEach-Object { $_.Name }) -join ', '))
    }
    Stop-Service -Name $Service
    (Get-Service -Name $Service).WaitForStatus('Stopped', [TimeSpan]::FromSeconds(120))
}

function Start-Target([string]$Service) {
    if ($FakeServices) { Set-Fake $Service 'state' 'Running'; return }
    Start-Service -Name $Service
}

function New-BackupDir {
    $dir = Join-Path $BackupRoot ((Get-Date -Format 'yyyyMMdd-HHmmss') + '-windows-service')
    $n = 2
    while (Test-Path -LiteralPath $dir) { $dir = "$dir-$n"; $n++ }
    New-Item -ItemType Directory -Path $dir -Force | Out-Null
    return $dir
}

Write-Host ''
if ($Apply) { Write-Host '== windows-service-ADMIN: APPLY' -ForegroundColor Yellow } else { Write-Host '== windows-service-ADMIN: simulation (nothing is changed; -Apply applies)' }
if ($Apply -and -not $FakeServices -and -not (Test-IsAdmin)) { Stop-Script 'Run this script from an elevated PowerShell (Run as administrator).' }

# ---------------------------------------------------------------- undo
if ($Undo) {
    $a = Get-Content -Raw -LiteralPath (Join-Path $Undo 'actions.json') | ConvertFrom-Json
    $service = [string]$a.service.name
    if (-not (Test-Competing $service)) { Stop-Script "The backup is of $service, which is not a service of this script." }
    if (@('Auto', 'Manual', 'Disabled') -notcontains $a.service.startMode) { Stop-Script ("Unexpected start mode {0} in the backup." -f $a.service.startMode) }
    $now = Get-Target $service
    Write-Host ''
    Write-Host "Undo, service ${service}:"
    Write-Mark '+' ("Start type: {0} -> {1}" -f $now.startMode, $a.service.startMode)
    $start = ($a.service.state -eq 'Running' -and $now.state -ne 'Running')
    if ($start) { Write-Mark '+' "Start the service $service" }
    if (-not $Apply) { exit 0 }
    Set-TargetStartMode $service $a.service.startMode
    if ($start) { Start-Target $service }
    Write-Mark 'v' 'Restored.'
    exit 0
}

# ---------------------------------------------------------------- plan
if (-not $Name) { Stop-Script 'Give the service: -Name <name> (see: wb conflicts).' }
if (-not (Test-Competing $Name)) { Stop-Script "$Name is not a service this script changes (W3SVC, apache*, httpd*, mysql*, mariadb*, nginx*)." }
$svc = Get-Target $Name

Write-Host ''
Write-Host ("Service {0} ({1}):" -f $svc.name, $svc.display)
if ($svc.pathName) { Write-Mark '=' ("Executable: {0}" -f $svc.pathName) }
$changeMode = ($svc.startMode -ne 'Manual' -and $svc.startMode -ne 'Disabled')
$stop = ($svc.state -eq 'Running')
if ($changeMode) { Write-Mark '-' ("Start type {0} -> Manual" -f $svc.startMode) } else { Write-Mark '=' ("Start type {0} (kept)" -f $svc.startMode) }
if ($stop) { Write-Mark '-' ("Stop it (now {0})" -f $svc.state) } else { Write-Mark '=' ("State {0} (nothing to stop)" -f $svc.state) }
Write-Mark '=' 'Not uninstalled; its folder and its data stay as they are.'
if (-not $Apply) { exit 0 }
if (-not $changeMode -and -not $stop) { Write-Mark '=' 'Nothing to change.'; exit 0 }

# ---------------------------------------------------------------- apply
$backup = New-BackupDir
if (-not $FakeServices) {
    $qc = & sc.exe qc $svc.name
    [System.IO.File]::WriteAllText((Join-Path $backup 'sc-qc.txt'), ($qc -join "`r`n"), $Utf8)
}
$record = [ordered]@{
    script  = 'windows-service-ADMIN'
    service = [ordered]@{ name = $svc.name; startMode = $svc.startMode; state = $svc.state; pathName = $svc.pathName }
}
[System.IO.File]::WriteAllText((Join-Path $backup 'actions.json'), ($record | ConvertTo-Json -Depth 4), $Utf8)
if ($changeMode) { Set-TargetStartMode $svc.name 'Manual'; Write-Mark 'v' 'Start type: Manual' }
if ($stop) { Stop-Target $svc.name; Write-Mark 'v' 'Stopped.' }
Write-Host ''
Write-Mark 'v' ("Done. Backup: {0}" -f $backup)
Write-Host ("  Way back: .\windows-service-ADMIN.ps1 -Undo `"{0}`" -Apply" -f $backup)
