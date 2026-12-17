<#
.SYNOPSIS
  Phase 1, step 02: downloads the 6 NTS x64 builds and msgpack, checks SHA-256
  and installs each build into C:\workbench\bin\php\<name>.

.DESCRIPTION
  1. Reads releases.json and checks that each target zip is listed, with its SHA-256.
     Stops if a newer patch is listed or a target zip is missing.
  2. Downloads to data\downloads\php\ (via <file>.part) and checks SHA-256.
     A bad file is renamed to <file>.bad-<timestamp> (never deleted) and the script stops.
  3. Extracts to tmp\staging\<name>, checks "php -n -v" (NTS, right version),
     then moves the folder to bin\php\<name> (a rename on the same volume).
  4. Downloads msgpack (profile "pecl") for each version to data\downloads\pecl\.
     There is no published SHA-256: the hash of the first download is stored in
     data\downloads\manifest.json and checked on later runs.
  Existing correct downloads and existing version folders are reused.

.PARAMETER Only
  Limit to some minors, e.g. -Only 8.2,8.5

.PARAMETER Undo
  Backup folder of a previous -Apply run: moves the installed folders to
  C:\workbench\_archive\php-nts-phase1\ (downloads are kept).

.EXAMPLE
  .\02-download-php-nts.ps1
  .\02-download-php-nts.ps1 -Apply
  .\02-download-php-nts.ps1 -Undo C:\workbench\data\backup\20261028-220000-02-download -Apply
#>
[CmdletBinding()]
param(
    [switch]$Apply,
    [string[]]$Only,
    [string]$Undo
)

. "$PSScriptRoot\_common.ps1"
Write-ModeBanner $Apply.IsPresent '02-download-php-nts'

# ---------------------------------------------------------------- undo
if ($Undo) {
    $actions = Read-Json (Join-Path $Undo 'actions.json')
    $dest = Join-Path $ArchiveDir 'php-nts-phase1'
    $current = Get-JunctionTarget $CurrentLink
    Write-Section 'Undo: move installed NTS folders to _archive'
    foreach ($a in @($actions.installed)) {
        if ($current -and (Compare-PathEntry $current $a.path)) { Stop-Script "The junction 'current' points to $($a.path). Change it first." }
        if (-not (Test-Path -LiteralPath $a.path)) { Write-Mark '=' "$($a.path) (not found, skipped)"; continue }
        $to = Join-Path $dest (Split-Path $a.path -Leaf)
        Write-Mark '~' "$($a.path) -> $to"
        if ($Apply) { Move-Entry $a.path $to }
    }
    exit 0
}

$targets = Get-Targets $Only
$profileData = Read-Json $RepoProfile
$pecl = @($profileData.pecl)

# ---------------------------------------------------------------- releases.json
Write-Section 'releases.json'
$releases = (Get-UrlText $ReleasesJsonUrl) | ConvertFrom-Json
$problems = @()
$plan = @()
foreach ($t in $targets) {
    $entry = Get-Prop $releases $t.Minor
    $build = Get-Prop $entry ("nts-{0}-x64" -f $t.Compiler)
    $zipName = "$($t.Name).zip"
    if ($null -eq $entry -or $null -eq $build) {
        $problems += "$($t.Minor): no nts-$($t.Compiler)-x64 build in releases.json"
        continue
    }
    if ($entry.version -ne $t.Release) {
        $problems += ("{0}: releases.json lists {1}, the plan targets {2}. Ask before using a different patch." -f $t.Minor, $entry.version, $t.Release)
        continue
    }
    if ($build.zip.path -ne $zipName) {
        $problems += ("{0}: releases.json zip is {1}, expected {2}" -f $t.Minor, $build.zip.path, $zipName)
        continue
    }
    $zipPath = Join-Path $DownloadDir "php\$zipName"
    $plan += [pscustomobject]@{
        Target  = $t
        Url     = $PhpReleasesBase + $zipName
        Sha256  = ([string]$build.zip.sha256).ToLowerInvariant()
        ZipPath = $zipPath
        Dest    = Join-Path $PhpDir $t.Name
    }
    Write-Mark 'v' ("{0} -> {1} (sha256 {2})" -f $t.Minor, $entry.version, $build.zip.sha256)
}
if ($problems.Count -gt 0) {
    foreach ($p in $problems) { Write-Mark 'x' $p }
    Stop-Script 'releases.json does not match the plan.' 2
}

# ---------------------------------------------------------------- report
$manifest = Get-Manifest
Write-Section 'PHP builds'
foreach ($p in $plan) {
    $zipState = 'to download'
    if (Test-Path -LiteralPath $p.ZipPath) {
        if ((Get-Sha256 $p.ZipPath) -eq $p.Sha256) { $zipState = 'downloaded, sha256 ok' } else { $zipState = 'downloaded, SHA256 MISMATCH' }
    }
    $dirState = 'to install'
    if (Test-Path -LiteralPath $p.Dest) { $dirState = 'already installed' }
    $mark = '+'
    if ($dirState -eq 'already installed') { $mark = '=' }
    Write-Mark $mark ("{0}  [{1}; {2}]" -f $p.Target.Name, $zipState, $dirState)
    Write-Info ("     {0}" -f $p.Url)
}

Write-Section 'PECL'
$peclPlan = @()
foreach ($t in $targets) {
    foreach ($x in $pecl) {
        $zipPath = Get-PeclZipPath $x $t.Minor $t.Compiler
        $key = Get-ManifestKey $zipPath
        $known = $manifest[$key]
        $state = 'to download (hash recorded on first download)'
        if (Test-Path -LiteralPath $zipPath) {
            if ($known -and (Get-Sha256 $zipPath) -eq $known.sha256) { $state = 'downloaded, sha256 matches manifest' }
            elseif ($known) { $state = 'downloaded, SHA256 DIFFERS FROM MANIFEST' }
            else { $state = 'downloaded, not in manifest yet' }
        } elseif ($known) { $state = 'to download (check against manifest)' }
        $peclPlan += [pscustomobject]@{ Target = $t; Pecl = $x; Url = (Get-PeclUrl $x $t.Minor $t.Compiler); ZipPath = $zipPath; Key = $key }
        Write-Mark '+' ("{0} {1} for {2}  [{3}]" -f $x.name, $x.version, $t.Minor, $state)
    }
}

if (-not $Apply) { exit 0 }

# ---------------------------------------------------------------- apply
$backup = New-BackupDir '02-download'
$installed = @()
Add-Type -AssemblyName System.IO.Compression.FileSystem

function Get-VerifiedDownload([string]$Url, [string]$ZipPath, [string]$Expected) {
    if (Test-Path -LiteralPath $ZipPath) {
        $h = Get-Sha256 $ZipPath
        if ($h -eq $Expected) { Write-Mark '=' "$(Split-Path $ZipPath -Leaf): already downloaded, sha256 ok"; return }
        $bad = "$ZipPath.bad-$(Get-Timestamp)"
        Move-Entry $ZipPath $bad
        Stop-Script "SHA-256 mismatch for the existing $ZipPath (got $h, expected $Expected). Renamed to $bad."
    }
    $part = "$ZipPath.part"
    if (Test-Path -LiteralPath $part) { Move-Entry $part "$part.old-$(Get-Timestamp)" }
    Write-Mark '+' "Downloading $Url"
    Invoke-Download $Url $part
    $h = Get-Sha256 $part
    if ($h -ne $Expected) {
        $bad = "$ZipPath.bad-$(Get-Timestamp)"
        Move-Entry $part $bad
        Stop-Script "SHA-256 mismatch for $Url (got $h, expected $Expected). Kept as $bad."
    }
    Move-Entry $part $ZipPath
    Write-Mark 'v' "sha256 ok: $h"
}

foreach ($p in $plan) {
    Write-Section $p.Target.Name
    Get-VerifiedDownload $p.Url $p.ZipPath $p.Sha256
    $manifest[(Get-ManifestKey $p.ZipPath)] = [ordered]@{ url = $p.Url; sha256 = $p.Sha256; size = (Get-Item -LiteralPath $p.ZipPath).Length; source = 'releases.json'; recordedAt = (Get-Date).ToString('s') }
    Save-Manifest $manifest

    if (Test-Path -LiteralPath $p.Dest) { Write-Mark '=' "$($p.Dest) already exists, skipped"; continue }

    $staging = Join-Path $StagingDir $p.Target.Name
    if (Test-Path -LiteralPath $staging) { Move-Entry $staging "$staging.old-$(Get-Timestamp)" }
    New-Item -ItemType Directory -Path $staging -Force | Out-Null
    Write-Mark '+' "Extracting to $staging"
    [System.IO.Compression.ZipFile]::ExtractToDirectory($p.ZipPath, $staging)

    $phpExe = Get-PhpExe $staging
    if (-not (Test-Path -LiteralPath $phpExe)) { Stop-Script "php.exe not found after extracting $($p.ZipPath)" }
    $v = Invoke-Native -FilePath $phpExe -Arguments @('-n', '-v')
    $first = (($v.StdOut -split "`r?`n") | Select-Object -First 1)
    if ($v.ExitCode -ne 0 -or $first -notmatch ("^PHP {0} " -f [regex]::Escape($p.Target.Version)) -or $v.StdOut -notmatch 'NTS') {
        Stop-Script "Unexpected php -v output in staging: $first $($v.StdErr)"
    }
    Write-Mark 'v' $first

    Move-Entry $staging $p.Dest
    $installed += [ordered]@{ path = $p.Dest; zip = $p.ZipPath; sha256 = $p.Sha256 }
    Save-Json ([ordered]@{ script = '02-download-php-nts'; installed = $installed }) (Join-Path $backup 'actions.json')
    Write-Mark 'v' "Installed: $($p.Dest)"
}

Write-Section 'PECL downloads'
foreach ($x in $peclPlan) {
    Assert-AllowedUrl $x.Url
    $known = $manifest[$x.Key]
    if (Test-Path -LiteralPath $x.ZipPath) {
        $h = Get-Sha256 $x.ZipPath
        if ($known) {
            if ($h -ne $known.sha256) { Stop-Script "$($x.ZipPath): sha256 $h differs from manifest $($known.sha256)." }
            Write-Mark '=' "$(Split-Path $x.ZipPath -Leaf): matches manifest"
            continue
        }
        Write-Mark '!' "$(Split-Path $x.ZipPath -Leaf): already present, recording its hash"
    } else {
        $part = "$($x.ZipPath).part"
        if (Test-Path -LiteralPath $part) { Move-Entry $part "$part.old-$(Get-Timestamp)" }
        Write-Mark '+' "Downloading $($x.Url)"
        Invoke-Download $x.Url $part
        $h = Get-Sha256 $part
        if ($known -and $h -ne $known.sha256) {
            $bad = "$($x.ZipPath).bad-$(Get-Timestamp)"
            Move-Entry $part $bad
            Stop-Script "$($x.Url): sha256 $h differs from manifest $($known.sha256). Kept as $bad."
        }
        Move-Entry $part $x.ZipPath
    }
    if (-not $known) {
        $manifest[$x.Key] = [ordered]@{ url = $x.Url; sha256 = $h; size = (Get-Item -LiteralPath $x.ZipPath).Length; source = 'computed on first download (no published checksum)'; recordedAt = (Get-Date).ToString('s') }
        Save-Manifest $manifest
        Write-Mark 'v' "Recorded sha256 $h"
    } else {
        Write-Mark 'v' "sha256 matches manifest: $h"
    }
}

Save-Json ([ordered]@{ script = '02-download-php-nts'; installed = $installed }) (Join-Path $backup 'actions.json')
Write-Section 'Done'
Write-Mark 'v' ("Installed {0} folder(s). Undo info: {1}" -f $installed.Count, $backup)
