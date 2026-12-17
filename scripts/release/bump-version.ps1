<#
.SYNOPSIS
  Shows, checks or changes the Workbench version in every place it lives.

.DESCRIPTION
  The version has one source: [workspace.package] in Cargo.toml (the crates
  inherit it, and Tauri reads it because tauri.conf.json has no "version").
  package.json and package-lock.json follow it.

  Without -Apply the script only shows what would change (simulation).
  With -Check it only compares the files and fails when they differ (used by CI).

.EXAMPLE
  .\scripts\release\bump-version.ps1                    # current version
  .\scripts\release\bump-version.ps1 -Check             # fails if the files differ
  .\scripts\release\bump-version.ps1 -Version 0.16.0    # simulation
  .\scripts\release\bump-version.ps1 -Version 0.16.0 -Apply
#>
[CmdletBinding()]
param(
    [string]$Version,
    [switch]$Apply,
    [switch]$Check,
    [string]$Tag
)

$ErrorActionPreference = 'Stop'
$repo = Resolve-Path (Join-Path $PSScriptRoot '..\..')
$cargoToml = Join-Path $repo 'Cargo.toml'
$packageJson = Join-Path $repo 'package.json'
$tauriConf = Join-Path $repo 'src-tauri\tauri.conf.json'
$utf8 = New-Object System.Text.UTF8Encoding($false)
$semver = '^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(-[0-9A-Za-z.-]+)?(\+[0-9A-Za-z.-]+)?$'
$sectionRegex = '(?ms)(^\[workspace\.package\][^\[]*?^version\s*=\s*")([^"]+)(")'

function Get-CargoVersion {
    $text = [IO.File]::ReadAllText($cargoToml)
    $m = [regex]::Match($text, $sectionRegex)
    if (-not $m.Success) { throw "No version in [workspace.package] of Cargo.toml" }
    return $m.Groups[2].Value
}

function Get-PackageVersion {
    $text = [IO.File]::ReadAllText($packageJson)
    $m = [regex]::Match($text, '(?m)^\s*"version"\s*:\s*"([^"]+)"')
    if (-not $m.Success) { throw "No version in package.json" }
    return $m.Groups[1].Value
}

function Get-TauriVersion {
    $text = [IO.File]::ReadAllText($tauriConf)
    $m = [regex]::Match($text, '(?m)^\s{2}"version"\s*:\s*"([^"]+)"')
    if ($m.Success) { return $m.Groups[1].Value }
    return $null
}

$current = Get-CargoVersion
$pkg = Get-PackageVersion
$tauri = Get-TauriVersion

if ($Check) {
    $problems = @()
    if ($pkg -ne $current) { $problems += "package.json has ${pkg}, Cargo.toml has ${current}" }
    if ($tauri) { $problems += "tauri.conf.json has its own version (${tauri}); remove it so Tauri reads Cargo.toml" }
    if ($Tag) {
        # v0.15.0 matches 0.15.0; a pre-release tag (v0.15.0-rc.1) also matches
        # the plain version it leads to.
        $tagVersion = $Tag -replace '^refs/tags/', '' -replace '^v', ''
        $tagBase = $tagVersion -replace '-.*$', ''
        if ($tagVersion -ne $current -and -not ($tagVersion -match '-' -and $tagBase -eq $current)) {
            $problems += "tag ${Tag} does not match the version ${current}"
        }
    }
    if ($problems.Count -gt 0) {
        $problems | ForEach-Object { Write-Host "error: $_" }
        exit 1
    }
    Write-Host "Version ${current}: Cargo.toml and package.json agree."
    exit 0
}

if (-not $Version) {
    Write-Host "Cargo.toml (workspace): ${current}"
    Write-Host "package.json:           ${pkg}"
    if ($tauri) { Write-Host "tauri.conf.json:        ${tauri}" } else { Write-Host "tauri.conf.json:        (none; Tauri reads Cargo.toml)" }
    exit 0
}

$Version = $Version -replace '^v', ''
if ($Version -notmatch $semver) { throw "Not a SemVer version: ${Version}" }

Write-Host "Version: ${current} -> ${Version}"
Write-Host "  Cargo.toml          [workspace.package] version"
Write-Host "  Cargo.lock          the workspace crates (cargo update --workspace --offline)"
Write-Host "  package.json        version (npm version --no-git-tag-version)"
Write-Host "  package-lock.json   version (same npm command)"
if ($tauri) { Write-Host "  tauri.conf.json     remove its own version (${tauri})" }

if (-not $Apply) {
    Write-Host ""
    Write-Host "Simulation. Run again with -Apply to change the files."
    exit 0
}

Push-Location $repo
try {
    $text = [IO.File]::ReadAllText($cargoToml)
    $text = [regex]::Replace($text, $sectionRegex, { param($m) $m.Groups[1].Value + $Version + $m.Groups[3].Value }, 1)
    [IO.File]::WriteAllText($cargoToml, $text, $utf8)

    if ($tauri) {
        $conf = [IO.File]::ReadAllText($tauriConf)
        $conf = [regex]::Replace($conf, '(?m)^\s{2}"version"\s*:\s*"[^"]+",\r?\n', '', 1)
        [IO.File]::WriteAllText($tauriConf, $conf, $utf8)
    }

    & npm.cmd version $Version --no-git-tag-version --allow-same-version | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "npm version failed (exit ${LASTEXITCODE})" }

    # cargo prints its progress ("Locking ...") on stderr, which Windows
    # PowerShell 5.1 turns into a terminating error under 'Stop'.
    $ErrorActionPreference = 'Continue'
    & cargo update --workspace --offline 2>&1 | ForEach-Object { Write-Host "  $_" }
    $code = $LASTEXITCODE
    $ErrorActionPreference = 'Stop'
    if ($code -ne 0) { throw "cargo update failed (exit ${code})" }

    Write-Host ""
    & git --no-pager diff --stat
}
finally {
    Pop-Location
}
