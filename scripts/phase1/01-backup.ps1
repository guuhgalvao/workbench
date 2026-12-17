<#
.SYNOPSIS
  Phase 1, step 01: snapshot of the current state before any change.

.DESCRIPTION
  Saves to C:\workbench\data\backup\<timestamp>-01-backup\:
    path-user.json / path-system.json   raw PATH value, value kind and entries
    env-user.reg / env-system.reg       "reg export" of both Environment keys
    composer-home.json                  COMPOSER_HOME (user, system, process)
    php-ini\<dir>\php.ini*              php.ini and php.ini.bak* of every version
    where.txt                           where php / where composer
    inventory.json                      size + SHA-256 of C:\composer and %APPDATA%\Composer
                                        (auth.json is hashed only, never copied)
  Simulation by default. Changes nothing outside the backup folder.

.EXAMPLE
  .\01-backup.ps1
  .\01-backup.ps1 -Apply
#>
[CmdletBinding()]
param([switch]$Apply)

. "$PSScriptRoot\_common.ps1"
Write-ModeBanner $Apply.IsPresent '01-backup'

$userPath = Get-RegPath 'User'
$systemPath = Get-RegPath 'System'

Write-Section 'Environment'
Write-Info ("User PATH:   {0}, {1} entries, {2} chars" -f $userPath.Kind, $userPath.Entries.Count, $userPath.Raw.Length)
Write-Info ("System PATH: {0}, {1} entries, {2} chars" -f $systemPath.Kind, $systemPath.Entries.Count, $systemPath.Raw.Length)

$composerHome = [ordered]@{
    user    = (Get-EnvValue 'User' 'COMPOSER_HOME')
    system  = (Get-EnvValue 'System' 'COMPOSER_HOME')
    process = [Environment]::GetEnvironmentVariable('COMPOSER_HOME', 'Process')
}
Write-Info ("COMPOSER_HOME: user={0} system={1} process={2}" -f $composerHome.user.Raw, $composerHome.system.Raw, $composerHome.process)

# php.ini files of every version folder (junctions skipped).
Write-Section 'php.ini files'
$iniFiles = @()
if (Test-Path -LiteralPath $PhpDir) {
    foreach ($dir in (Get-ChildItem -LiteralPath $PhpDir -Directory -Force | Sort-Object Name)) {
        if ($dir.LinkType) { continue }
        foreach ($f in (Get-ChildItem -LiteralPath $dir.FullName -File -Force | Where-Object { $_.Name -eq 'php.ini' -or $_.Name -like 'php.ini.bak*' })) {
            $iniFiles += [pscustomobject]@{ Dir = $dir.Name; File = $f }
            Write-Mark '+' ("{0}\{1} ({2})" -f $dir.Name, $f.Name, (Format-Size $f.Length))
        }
    }
}
$profileCopy = Join-Path $EtcPhpDir 'profile.json'
if (Test-Path -LiteralPath $profileCopy) { Write-Mark '+' "etc\php\profile.json" }

Write-Section 'Inventory (hash only)'
$inventory = [ordered]@{}
foreach ($dir in @($OldComposerDir, $AppDataComposer)) {
    $items = Get-FileInventory $dir
    $inventory[$dir] = $items
    $total = ($items | Measure-Object -Property Size -Sum).Sum
    if ($null -eq $total) { $total = 0 }
    Write-Mark '=' ("{0}: {1} files, {2}" -f $dir, $items.Count, (Format-Size $total))
}

$whereOut = New-Object System.Text.StringBuilder
foreach ($cmd in @('php', 'composer')) {
    $r = Invoke-Native -FilePath 'where.exe' -Arguments @($cmd)
    [void]$whereOut.AppendLine("> where $cmd")
    [void]$whereOut.AppendLine(($r.StdOut + $r.StdErr).Trim())
}
Write-Section 'where'
Write-Host ($whereOut.ToString().TrimEnd())

if (-not $Apply) {
    Write-Host ''
    Write-Host "Would create: $BackupRoot\<timestamp>-01-backup\" -ForegroundColor Cyan
    exit 0
}

$dest = New-BackupDir '01-backup'
Save-Json $userPath (Join-Path $dest 'path-user.json')
Save-Json $systemPath (Join-Path $dest 'path-system.json')
Save-Json $composerHome (Join-Path $dest 'composer-home.json')
Write-TextFile (Join-Path $dest 'where.txt') $whereOut.ToString()
Save-Json $inventory (Join-Path $dest 'inventory.json')

$regExports = @(
    @{ Key = 'HKCU\Environment'; File = 'env-user.reg' },
    @{ Key = 'HKLM\' + $SystemEnvSubKey; File = 'env-system.reg' }
)
foreach ($x in $regExports) {
    $r = Invoke-Native -FilePath 'reg.exe' -Arguments @('export', $x.Key, (Join-Path $dest $x.File), '/y')
    if ($r.ExitCode -ne 0) { Stop-Script "reg export failed for $($x.Key): $($r.StdErr)" }
}

foreach ($i in $iniFiles) {
    $target = Join-Path $dest ("php-ini\{0}\{1}" -f $i.Dir, $i.File.Name)
    New-Item -ItemType Directory -Path (Split-Path $target -Parent) -Force | Out-Null
    Copy-Item -LiteralPath $i.File.FullName -Destination $target
}
if (Test-Path -LiteralPath $profileCopy) { Copy-Item -LiteralPath $profileCopy -Destination (Join-Path $dest 'profile.json') }

# Hashes of everything saved, to check the backup later.
$files = Get-FileInventory $dest
Save-Json $files (Join-Path $dest 'backup-files.json')

Write-Section 'Done'
Write-Mark 'v' ("Backup saved: {0} ({1} files)" -f $dest, $files.Count)
