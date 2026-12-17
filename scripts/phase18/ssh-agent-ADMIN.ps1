<#
.SYNOPSIS
  Phase 18 (RUN ELEVATED, by the user): turns on the ssh-agent service of
  Windows, the agent that "Use the OpenSSH of Windows" (core.sshCommand) and
  "Add to the agent" in the Git page talk to.

.DESCRIPTION
  The service ships with Windows (OpenSSH Authentication Agent, "ssh-agent")
  but is Disabled by default. This sets its start type (Automatic by default,
  or Manual) and starts it. Nothing else is touched: no key is read, added or
  copied, and nothing is written to the user profile.

  Without -Apply it only shows the plan (and works without elevation: reading
  a service needs no administrator). -Apply refuses to run without elevation.
  Before changing anything it saves the start type and the state to
  <Root>\data\backup\<timestamp>-ssh-agent\state.json.

.PARAMETER StartType
  Automatic (default) or Manual.

.PARAMETER Undo
  Backup folder of a previous -Apply run: puts the start type back and stops
  the service when it was stopped before. Needs -Apply and elevation too.

.PARAMETER Root
  The Workbench root (default C:\workbench).

.EXAMPLE
  .\ssh-agent-ADMIN.ps1
  .\ssh-agent-ADMIN.ps1 -Apply
  .\ssh-agent-ADMIN.ps1 -Apply -StartType Manual
  .\ssh-agent-ADMIN.ps1 -Undo C:\workbench\data\backup\<timestamp>-ssh-agent -Apply
#>
[CmdletBinding()]
param(
    [switch]$Apply,
    [ValidateSet('Automatic', 'Manual')]
    [string]$StartType = 'Automatic',
    [string]$Undo,
    [string]$Root = 'C:\workbench'
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$ServiceName = 'ssh-agent'
$BackupRoot = Join-Path $Root 'data\backup'

function Write-Mark([string]$Mark, [string]$Text) { Write-Host ("  [{0}] {1}" -f $Mark, $Text) }
function Stop-Script([string]$Message, [int]$Code = 1) {
    Write-Host ''
    Write-Host "STOP: $Message" -ForegroundColor Red
    exit $Code
}
function Test-IsAdmin {
    $id = [Security.Principal.WindowsIdentity]::GetCurrent()
    return (New-Object Security.Principal.WindowsPrincipal($id)).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}
function Get-AgentState {
    $svc = Get-CimInstance -ClassName Win32_Service -Filter "Name='$ServiceName'" -ErrorAction SilentlyContinue
    if (-not $svc) { return $null }
    return [pscustomobject]@{
        StartMode = [string]$svc.StartMode   # Auto, Manual, Disabled
        State     = [string]$svc.State       # Running, Stopped...
    }
}
function ConvertTo-StartupType([string]$Mode) {
    switch ($Mode) {
        'Auto' { return 'Automatic' }
        'Manual' { return 'Manual' }
        'Disabled' { return 'Disabled' }
        default { return $Mode }
    }
}

Write-Host ''
Write-Host 'ssh-agent service of Windows' -ForegroundColor Cyan
$state = Get-AgentState
if (-not $state) {
    Stop-Script ('The service "{0}" does not exist: the OpenSSH client is an optional Windows feature (Settings > Apps > Optional features > OpenSSH Client).' -f $ServiceName)
}
Write-Mark 'i' ("now: start type {0}, {1}" -f $state.StartMode, $state.State)

if ($Undo) {
    $file = Join-Path $Undo 'state.json'
    if (-not (Test-Path -LiteralPath $file)) { Stop-Script "No state.json in $Undo" }
    $saved = Get-Content -LiteralPath $file -Raw | ConvertFrom-Json
    Write-Mark 'i' ("undo: start type back to {0}, {1}" -f $saved.StartMode, $saved.State)
    if (-not $Apply) {
        Write-Host ''
        Write-Host 'Simulation: nothing was changed. Run again with -Apply (elevated) to put it back.'
        exit 0
    }
    if (-not (Test-IsAdmin)) { Stop-Script 'Run this in an elevated PowerShell (Run as administrator).' }
    Set-Service -Name $ServiceName -StartupType (ConvertTo-StartupType $saved.StartMode)
    if ($saved.State -ne 'Running' -and $state.State -eq 'Running') { Stop-Service -Name $ServiceName -Force }
    Write-Mark '+' 'Done.'
    exit 0
}

Write-Mark '>' ("plan: start type {0}{1}, and start it" -f $StartType, $(if ($state.StartMode -eq 'Disabled') { ' (it is Disabled now)' } else { '' }))
if ($state.StartMode -ne 'Disabled' -and (ConvertTo-StartupType $state.StartMode) -eq $StartType -and $state.State -eq 'Running') {
    Write-Mark '=' 'Nothing to do: the service is already on.'
    exit 0
}
if (-not $Apply) {
    Write-Host ''
    Write-Host 'Simulation: nothing was changed. Run again with -Apply (elevated) to do it.'
    exit 0
}
if (-not (Test-IsAdmin)) { Stop-Script 'Run this in an elevated PowerShell (Run as administrator).' }

$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$backup = Join-Path $BackupRoot ("{0}-ssh-agent" -f $stamp)
New-Item -ItemType Directory -Path $backup -Force | Out-Null
[pscustomobject]@{ StartMode = $state.StartMode; State = $state.State } |
    ConvertTo-Json | Set-Content -LiteralPath (Join-Path $backup 'state.json') -Encoding ASCII
Write-Mark 'i' "backup: $backup"

Set-Service -Name $ServiceName -StartupType $StartType
if ($state.State -ne 'Running') { Start-Service -Name $ServiceName }
$after = Get-AgentState
Write-Mark '+' ("now: start type {0}, {1}" -f $after.StartMode, $after.State)
Write-Host ''
Write-Host ('To go back: .\ssh-agent-ADMIN.ps1 -Undo "{0}" -Apply' -f $backup)
