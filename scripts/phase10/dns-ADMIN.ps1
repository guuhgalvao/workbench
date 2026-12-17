<#
.SYNOPSIS
  Phase 10 (RUN ELEVATED, by the user): the Windows rule (NRPT) that sends
  the names *.test and *.localhost to the DNS of the Workbench tray.

.DESCRIPTION
  Keeps ONE local rule of the Name Resolution Policy Table, named
  "Workbench":

      Namespace   .test, .localhost
      NameServers 127.0.0.53          (-Address)

  Add-DnsClientNrptRule without -GpoName writes it under
  HKLM\SYSTEM\CurrentControlSet\Services\Dnscache\Parameters\DnsPolicyConfig\{GUID}:
  it survives a restart and the updates of Windows. Every other name keeps
  going to the DNS servers of the network (the NextDNS of the Wi-Fi).

  - Other rules are never changed. A rule of someone else for .test or
    .localhost stops the script.
  - When a group policy defines NRPT rules
    (HKLM\SOFTWARE\Policies\Microsoft\Windows NT\DNSClient\DnsPolicyConfig),
    Windows ignores the local ones: the script says so.
  - Chrome and Edge: with any NRPT rule, their "secure DNS" in the default
    automatic mode stops upgrading to DNS over HTTPS and uses the resolver of
    Windows (which follows the rule). With a provider chosen by hand
    ("secure" mode), they do not use the rule.

  Without -Apply it only shows the plan. -Apply refuses to run without
  elevation. Backup (the registry key exported and the rules as JSON) goes to
  <Root>\data\backup\<timestamp>-dns\. The DNS cache of Windows is cleared at
  the end.

.PARAMETER Address
  The loopback address of the DNS (data\settings.json, "dns"). The rule
  cannot name a port: the DNS must be on 53.

.PARAMETER Remove
  Takes out the rule of the Workbench (and only it).

.PARAMETER Undo
  Backup folder of a previous -Apply run: the local rules go back to the
  saved ones (rules added since are removed; rules removed since are added
  again with the same namespaces, servers, name and comment).

.EXAMPLE
  .\dns-ADMIN.ps1
  .\dns-ADMIN.ps1 -Apply
  .\dns-ADMIN.ps1 -Remove -Apply
  .\dns-ADMIN.ps1 -Undo C:\workbench\data\backup\<timestamp>-dns -Apply
#>
[CmdletBinding()]
param(
    [switch]$Apply,
    [string]$Root = 'C:\workbench',
    [string]$Address = '127.0.0.53',
    [switch]$Remove,
    [string]$Undo
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$DisplayName = 'Workbench'
$Comment = 'Workbench: *.test and *.localhost to the DNS of the tray (scripts\phase10\dns-ADMIN.ps1)'
$Namespaces = @('.test', '.localhost')
$LocalKey = 'HKLM\SYSTEM\CurrentControlSet\Services\Dnscache\Parameters\DnsPolicyConfig'
$PolicyKey = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows NT\DNSClient\DnsPolicyConfig'
$BackupRoot = Join-Path $Root 'data\backup'
$Utf8 = New-Object Text.UTF8Encoding $false

function Stop-Script([string]$Message, [int]$Code = 1) {
    Write-Host ''
    Write-Host "STOP: $Message" -ForegroundColor Red
    exit $Code
}
function Test-IsAdmin {
    $id = [Security.Principal.WindowsIdentity]::GetCurrent()
    return (New-Object Security.Principal.WindowsPrincipal $id).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

# A rule as plain data (the cmdlet objects do not round-trip through JSON).
function ConvertTo-RuleData($r) {
    return [pscustomobject]@{
        Name        = [string]$r.Name
        Namespace   = @($r.Namespace | ForEach-Object { [string]$_ })
        NameServers = @($r.NameServers | ForEach-Object { [string]$_ })
        DisplayName = [string]$r.DisplayName
        Comment     = [string]$r.Comment
    }
}
function Get-LocalRules {
    return @(Get-DnsClientNrptRule | ForEach-Object { ConvertTo-RuleData $_ })
}
function Format-Rule($r) {
    $label = $r.DisplayName
    if (-not $label) { $label = $r.Name }
    return ("{0}: {1} -> {2}" -f $label, (($r.Namespace) -join ', '), (($r.NameServers) -join ', '))
}
function Test-SameSet([string[]]$A, [string[]]$B) {
    $a = @($A | ForEach-Object { $_.ToLowerInvariant() } | Sort-Object -Unique)
    $b = @($B | ForEach-Object { $_.ToLowerInvariant() } | Sort-Object -Unique)
    if ($a.Count -ne $b.Count) { return $false }
    for ($i = 0; $i -lt $a.Count; $i++) { if ($a[$i] -ne $b[$i]) { return $false } }
    return $true
}
function Get-RuleKey($r) {
    # The content of a rule, without its GUID (a rule added again by -Undo
    # gets a new one).
    $ns = @($r.Namespace | ForEach-Object { $_.ToLowerInvariant() } | Sort-Object) -join ','
    $sv = @($r.NameServers | Sort-Object) -join ','
    return "$ns|$sv|$($r.DisplayName)|$($r.Comment)"
}

function New-Backup {
    $ts = Get-Date -Format 'yyyyMMdd-HHmmss'
    $dir = Join-Path $BackupRoot "$ts-dns"
    $n = 2
    while (Test-Path -LiteralPath $dir) { $dir = Join-Path $BackupRoot "$ts-dns-$n"; $n++ }
    New-Item -ItemType Directory -Path $dir -Force | Out-Null
    $rules = @(Get-LocalRules)
    [IO.File]::WriteAllText((Join-Path $dir 'rules.json'), (ConvertTo-Json -InputObject @($rules) -Depth 4), $Utf8)
    $reg = Join-Path $dir 'DnsPolicyConfig.reg'
    & reg.exe export $LocalKey $reg /y | Out-Null
    if ($LASTEXITCODE -ne 0) { Stop-Script "reg export $LocalKey failed (exit $LASTEXITCODE); nothing was changed." }
    [IO.File]::WriteAllText((Join-Path $dir 'source.txt'), $LocalKey, $Utf8)
    return $dir
}

function Add-Rule($r) {
    $args1 = @{ Namespace = @($r.Namespace); NameServers = @($r.NameServers) }
    if ($r.DisplayName) { $args1.DisplayName = $r.DisplayName }
    if ($r.Comment) { $args1.Comment = $r.Comment }
    Add-DnsClientNrptRule @args1
}

# ------------------------------------------------------------------ checks
$ip = $null
if (-not [Net.IPAddress]::TryParse($Address, [ref]$ip) -or -not [Net.IPAddress]::IsLoopback($ip)) {
    Stop-Script "-Address $Address is not a loopback address (127.0.0.0/8 or ::1)."
}
if (-not (Get-Command Get-DnsClientNrptRule -ErrorAction SilentlyContinue)) {
    Stop-Script 'the DnsClient module (Get-DnsClientNrptRule) is not available in this PowerShell.'
}
if ($Apply -and -not (Test-IsAdmin)) {
    Stop-Script 'run this in an elevated PowerShell (Run as administrator) to change the NRPT.'
}

$current = @(Get-LocalRules)
$policy = @()
if (Test-Path -LiteralPath $PolicyKey) { $policy = @(Get-ChildItem -LiteralPath $PolicyKey) }

Write-Host "NRPT, local rules ($LocalKey):"
if ($current.Count -eq 0) { Write-Host '  (none)' }
foreach ($r in $current) { Write-Host ("  {0}" -f (Format-Rule $r)) }
if ($policy.Count -gt 0) {
    Write-Host ''
    Write-Host ("WARNING: a group policy defines {0} NRPT rule(s); while it does, Windows ignores the local rules (this one included)." -f $policy.Count) -ForegroundColor Yellow
}
Write-Host ''

# ------------------------------------------------------------------ undo
if ($Undo) {
    $saved = Join-Path $Undo 'rules.json'
    if (-not (Test-Path -LiteralPath $saved)) { Stop-Script "$Undo has no rules.json (not a backup of this script)." }
    $want = @()
    $raw = [IO.File]::ReadAllText($saved).Trim()
    if ($raw.Length -gt 0) { $want = @(ConvertFrom-Json $raw | ForEach-Object { $_ }) }
    $wantKeys = @($want | ForEach-Object { Get-RuleKey $_ })
    $haveKeys = @($current | ForEach-Object { Get-RuleKey $_ })
    $out = @($current | Where-Object { $wantKeys -notcontains (Get-RuleKey $_) })
    $in = @($want | Where-Object { $haveKeys -notcontains (Get-RuleKey $_) })
    Write-Host "Back to the rules of $Undo :"
    foreach ($r in $out) { Write-Host ("  - {0}" -f (Format-Rule $r)) -ForegroundColor Red }
    foreach ($r in $in) { Write-Host ("  + {0}" -f (Format-Rule $r)) -ForegroundColor Green }
    if ($out.Count -eq 0 -and $in.Count -eq 0) { Write-Host 'Nothing to do: the local rules are the saved ones.'; exit 0 }
    if (-not $Apply) { Write-Host ''; Write-Host 'Simulation: nothing was changed. Run again with -Apply (elevated) to restore.'; exit 0 }
    $b = New-Backup
    Write-Host "Backup of the current state: $b"
    foreach ($r in $out) { Remove-DnsClientNrptRule -Name $r.Name -Force }
    foreach ($r in $in) { Add-Rule $r | Out-Null }
    Clear-DnsClientCache
    Write-Host 'Restored. Local rules now:'
    foreach ($r in @(Get-LocalRules)) { Write-Host ("  {0}" -f (Format-Rule $r)) }
    exit 0
}

# ------------------------------------------------------------------ the rule
$mine = @($current | Where-Object { $_.DisplayName -eq $DisplayName })
$others = @($current | Where-Object { $_.DisplayName -ne $DisplayName })
foreach ($r in $others) {
    foreach ($ns in $r.Namespace) {
        if ($Namespaces -contains $ns.ToLowerInvariant()) {
            Stop-Script ("the rule '{0}' already sends {1} somewhere else. Take it out first (it is not one of the Workbench)." -f (Format-Rule $r), $ns)
        }
    }
}

$toRemove = @()
$add = $null
if ($Remove) {
    $toRemove = $mine
} else {
    $ok = @($mine | Where-Object { (Test-SameSet $_.Namespace $Namespaces) -and (Test-SameSet $_.NameServers @($Address)) })
    if ($ok.Count -eq 1 -and $mine.Count -eq 1) {
        Write-Host ("The rule is there: {0}" -f (Format-Rule $ok[0]))
        Write-Host ''
        Write-Host 'Nothing to do.'
        exit 0
    }
    $toRemove = $mine
    $add = [pscustomobject]@{ Name = ''; Namespace = $Namespaces; NameServers = @($Address); DisplayName = $DisplayName; Comment = $Comment }
}

Write-Host 'Plan:'
foreach ($r in $toRemove) { Write-Host ("  - {0}" -f (Format-Rule $r)) -ForegroundColor Red }
if ($add) { Write-Host ("  + {0}" -f (Format-Rule $add)) -ForegroundColor Green }
if ($toRemove.Count -eq 0 -and -not $add) { Write-Host '  (no rule of the Workbench)'; Write-Host ''; Write-Host 'Nothing to do.'; exit 0 }
Write-Host ''
Write-Host 'Every other name keeps going to the DNS servers of the network.'

if (-not $Apply) {
    Write-Host ''
    Write-Host 'Simulation: nothing was changed. Run again with -Apply (in an elevated PowerShell) to write it.'
    exit 0
}

$b = New-Backup
Write-Host "Backup: $b"
foreach ($r in $toRemove) { Remove-DnsClientNrptRule -Name $r.Name -Force }
if ($add) { Add-Rule $add | Out-Null }
Clear-DnsClientCache
Write-Host 'Done. Local rules now:'
$now = @(Get-LocalRules)
if ($now.Count -eq 0) { Write-Host '  (none)' }
foreach ($r in $now) { Write-Host ("  {0}" -f (Format-Rule $r)) }
Write-Host ''
Write-Host "To check: wb dns status   (the tray must be open for the names to resolve)"
Write-Host "To undo:  .\dns-ADMIN.ps1 -Undo `"$b`" -Apply"
