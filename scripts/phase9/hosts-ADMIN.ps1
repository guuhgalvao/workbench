<#
.SYNOPSIS
  Phase 9 (RUN ELEVATED, by the user): writes the block of the Workbench in
  the hosts file of Windows.

.DESCRIPTION
  Reads the names the sites need from <Root>\etc\hosts.workbench (written
  by the Workbench when the sites change: one name per line) and keeps, in
  C:\Windows\System32\drivers\etc\hosts, one block

      # BEGIN Workbench
      127.0.0.1  <name>
      # END Workbench

  rewritten in place (or added at the end). Everything outside the block is
  kept as it is, including the lines of Laragon ("#laragon magic!"): the
  same names twice with the same address do no harm.

  -RemoveLaragon also takes out the lines that end with "#laragon magic!"
  (after Laragon is turned off).

  -RestoreAcl takes out the EXPLICIT permission that gives BUILTIN\Users
  (S-1-5-32-545) write or full control on the hosts file (Laragon added it;
  the inherited permissions stay: Users can read, only administrators write).

  Without -Apply it only shows the plan (the lines that change and the
  permissions). -Apply on the real hosts file refuses to run without
  elevation. Backup (the file and its ACL as SDDL) goes to
  <Root>\data\backup\<timestamp>-hosts\. Nothing is deleted.

.PARAMETER Undo
  Backup folder of a previous -Apply run: writes back the saved hosts file
  and its ACL (after a new backup of the current state).

.PARAMETER HostsPath
  Another file instead of the real hosts file (tests; no elevation needed).

.EXAMPLE
  .\hosts-ADMIN.ps1
  .\hosts-ADMIN.ps1 -Apply
  .\hosts-ADMIN.ps1 -RemoveLaragon -RestoreAcl -Apply
  .\hosts-ADMIN.ps1 -Undo C:\workbench\data\backup\<timestamp>-hosts -Apply
#>
[CmdletBinding()]
param(
    [switch]$Apply,
    [string]$HostsPath = 'C:\Windows\System32\drivers\etc\hosts',
    [string]$Root = 'C:\workbench',
    [switch]$RemoveLaragon,
    [switch]$RestoreAcl,
    [string]$Undo
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$RealHosts = 'C:\Windows\System32\drivers\etc\hosts'
$IsReal = ([IO.Path]::GetFullPath($HostsPath)).ToLowerInvariant() -eq $RealHosts.ToLowerInvariant()
$ListPath = Join-Path $Root 'etc\hosts.workbench'
$BackupRoot = Join-Path $Root 'data\backup'
$Begin = '# BEGIN Workbench'
$End = '# END Workbench'
$UsersSid = New-Object Security.Principal.SecurityIdentifier 'S-1-5-32-545'
$Utf8 = New-Object Text.UTF8Encoding $false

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
function Get-Lines([string]$Text) {
    if ($Text.Length -eq 0) { return ,@() }
    $t = $Text -replace "`r`n", "`n"
    if ($t.EndsWith("`n")) { $t = $t.Substring(0, $t.Length - 1) }
    return ,($t -split "`n")
}
function Join-Lines([string[]]$Lines) {
    if ($Lines.Count -eq 0) { return '' }
    return (($Lines -join "`r`n") + "`r`n")
}

# The explicit rules of the ACL that let Users write.
function Get-UsersWriteRules($Acl) {
    $write = [Security.AccessControl.FileSystemRights]::Write -bor [Security.AccessControl.FileSystemRights]::Modify -bor [Security.AccessControl.FileSystemRights]::FullControl
    $out = @()
    foreach ($r in $Acl.GetAccessRules($true, $false, [Security.Principal.SecurityIdentifier])) {
        if ($r.IdentityReference -eq $UsersSid -and $r.AccessControlType -eq 'Allow' -and (($r.FileSystemRights -band $write) -ne 0)) {
            $out += $r
        }
    }
    return ,$out
}

function New-Backup {
    $ts = Get-Date -Format 'yyyyMMdd-HHmmss'
    $dir = Join-Path $BackupRoot "$ts-hosts"
    $n = 2
    while (Test-Path -LiteralPath $dir) { $dir = Join-Path $BackupRoot "$ts-hosts-$n"; $n++ }
    New-Item -ItemType Directory -Path $dir -Force | Out-Null
    Copy-Item -LiteralPath $HostsPath -Destination (Join-Path $dir 'hosts')
    [IO.File]::WriteAllText((Join-Path $dir 'acl.sddl'), (Get-Acl -LiteralPath $HostsPath).Sddl, $Utf8)
    [IO.File]::WriteAllText((Join-Path $dir 'source.txt'), $HostsPath, $Utf8)
    return $dir
}

function Show-Diff([string[]]$Old, [string[]]$New) {
    $changed = $false
    foreach ($l in $Old) { if ($New -notcontains $l) { Write-Host "  - $l" -ForegroundColor Red; $changed = $true } }
    foreach ($l in $New) { if ($Old -notcontains $l) { Write-Host "  + $l" -ForegroundColor Green; $changed = $true } }
    return $changed
}

if ($Apply -and $IsReal -and -not (Test-IsAdmin)) {
    Stop-Script 'run this in an elevated PowerShell (Run as administrator) to change the hosts file.'
}
if (-not (Test-Path -LiteralPath $HostsPath)) { Stop-Script "$HostsPath not found." }

Write-Host "hosts file: $HostsPath"

# ------------------------------------------------------------------ undo
if ($Undo) {
    $saved = Join-Path $Undo 'hosts'
    $sddl = Join-Path $Undo 'acl.sddl'
    if (-not (Test-Path -LiteralPath $saved) -or -not (Test-Path -LiteralPath $sddl)) {
        Stop-Script "$Undo has no hosts and acl.sddl (not a backup of this script)."
    }
    $old = Get-Lines ([IO.File]::ReadAllText($HostsPath))
    $new = Get-Lines ([IO.File]::ReadAllText($saved))
    Write-Host "Restore from $Undo :"
    $changed = Show-Diff $old $new
    $acl = Get-Acl -LiteralPath $HostsPath
    $wantSddl = ([IO.File]::ReadAllText($sddl)).Trim()
    $aclChanged = $acl.Sddl -ne $wantSddl
    if ($aclChanged) { Write-Mark 'acl' 'the permissions go back to the saved ones' }
    if (-not $changed -and -not $aclChanged) { Write-Host 'Nothing to do: the file and its permissions are the saved ones.'; exit 0 }
    if (-not $Apply) { Write-Host ''; Write-Host 'Simulation: nothing was changed. Run again with -Apply to restore.'; exit 0 }
    $b = New-Backup
    Write-Host "Backup of the current state: $b"
    [IO.File]::WriteAllBytes($HostsPath, [IO.File]::ReadAllBytes($saved))
    if ($aclChanged) {
        $acl.SetSecurityDescriptorSddlForm($wantSddl)
        Set-Acl -LiteralPath $HostsPath -AclObject $acl
    }
    Write-Host 'Restored.'
    exit 0
}

# ------------------------------------------------------------------ the block
if (-not (Test-Path -LiteralPath $ListPath)) {
    Stop-Script "$ListPath not found: apply the sites first (wb nginx config --apply)."
}
$names = @()
foreach ($l in (Get-Lines ([IO.File]::ReadAllText($ListPath)))) {
    $n = $l.Trim()
    if ($n.Length -eq 0 -or $n.StartsWith('#')) { continue }
    if ($n -notmatch '^[a-z0-9._-]+$') { Stop-Script "bad name in ${ListPath}: $n" }
    if ($names -notcontains $n) { $names += $n }
}

$text = [IO.File]::ReadAllText($HostsPath)
$old = Get-Lines $text
$kept = @()
$at = -1
$inBlock = $false
$laragonOut = 0
foreach ($l in $old) {
    $t = $l.Trim()
    if ($t -eq $Begin) { $inBlock = $true; if ($at -lt 0) { $at = $kept.Count }; continue }
    if ($inBlock) { if ($t -eq $End) { $inBlock = $false }; continue }
    if ($RemoveLaragon -and $t -match '#\s*laragon magic!\s*$') { $laragonOut++; continue }
    $kept += $l
}
if ($inBlock) { Stop-Script "the hosts file has '$Begin' without '$End': fix it by hand first." }
$block = @($Begin, '# Generated by Workbench (scripts\phase9\hosts-ADMIN.ps1) from etc\hosts.workbench.')
$width = 15
foreach ($n in $names) { $block += ('127.0.0.1'.PadRight($width) + ' ' + $n) }
$block += $End
if ($at -lt 0) {
    $new = @($kept)
    if ($new.Count -gt 0 -and $new[$new.Count - 1].Trim().Length -gt 0) { $new += '' }
    $new += $block
} else {
    $new = @()
    if ($at -gt 0) { $new += $kept[0..($at - 1)] }
    $new += $block
    if ($at -lt $kept.Count) { $new += $kept[$at..($kept.Count - 1)] }
}

Write-Host ("Names of the sites: {0} (from {1})" -f $names.Count, $ListPath)
if ($RemoveLaragon) { Write-Host "Lines of Laragon taken out: $laragonOut" }
$newText = Join-Lines $new
$changed = $newText -ne $text
if ($changed) { [void](Show-Diff $old $new) } else { Write-Host '  the hosts file is already as it should be' }

# ------------------------------------------------------------------ the ACL
$acl = Get-Acl -LiteralPath $HostsPath
$rules = @()
if ($RestoreAcl) {
    $rules = Get-UsersWriteRules $acl
    if ($rules.Count -eq 0) {
        Write-Host '  permissions: no explicit write permission for Users (nothing to take out)'
    } else {
        foreach ($r in $rules) { Write-Mark 'acl' ("take out: BUILTIN\Users {0} (explicit)" -f $r.FileSystemRights) }
        Write-Host '  the inherited permissions stay (Users read, administrators write)'
    }
}

if (-not $changed -and $rules.Count -eq 0) { Write-Host ''; Write-Host 'Nothing to do.'; exit 0 }
if (-not $Apply) {
    Write-Host ''
    Write-Host 'Simulation: nothing was changed. Run again with -Apply (in an elevated PowerShell) to write it.'
    exit 0
}

$b = New-Backup
Write-Host "Backup: $b"
if ($changed) {
    $enc = $Utf8
    if ($newText -match '^[\x00-\x7F]*$') { $enc = [Text.Encoding]::ASCII }
    [IO.File]::WriteAllText($HostsPath, $newText, $enc)
    Write-Host 'hosts file written.'
}
if ($rules.Count -gt 0) {
    foreach ($r in $rules) { [void]$acl.RemoveAccessRuleSpecific($r) }
    Set-Acl -LiteralPath $HostsPath -AclObject $acl
    Write-Host 'Permissions restored (only the inherited ones).'
}
Write-Host "To undo: .\hosts-ADMIN.ps1 -Undo `"$b`" -Apply"
