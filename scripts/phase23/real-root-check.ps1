<#
.SYNOPSIS
  A picture of the real Workbench of this PC, to compare before and after the
  executables are swapped (phase 23). Read-only.

.DESCRIPTION
  Capture reads the user environment, the Run value, the PEP 514 keys, the
  PowerShell profiles, the files Workbench writes under the root and the
  targets of the junctions, and saves them to
  %TEMP%\workbench-phase23\real-<Name>.json (it holds your PATH: keep it on
  this PC). Compare prints what differs between two captures. Nothing under the
  root or in the registry is changed.

  After a swap with nothing else done, the only expected difference is
  data\root.json.

.EXAMPLE
  .\real-root-check.ps1 -Action Capture -Name before
  .\real-root-check.ps1 -Action Compare -Name before -With after
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidateSet('Capture', 'Compare')]
    [string]$Action,
    [string]$Name = 'before',
    [string]$With = 'after',
    [string]$Root = 'C:\workbench'
)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'
$Out = Join-Path $env:TEMP 'workbench-phase23'

function Get-Hash([string]$Path) {
    (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Get-RegistryValues([string]$Key, [hashtable]$Into, [string]$Prefix) {
    $k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($Key)
    if ($null -eq $k) { return }
    try {
        foreach ($n in $k.GetValueNames()) {
            $raw = $k.GetValue($n, $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
            $Into["$Prefix|$n"] = "$($k.GetValueKind($n))|$raw"
        }
        foreach ($s in $k.GetSubKeyNames()) { Get-RegistryValues "$Key\$s" $Into "$Prefix\$s" }
    } finally { $k.Close() }
}

function Get-Picture {
    $p = @{}
    Get-RegistryValues 'Environment' $p 'reg:Environment'
    $run = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\Microsoft\Windows\CurrentVersion\Run')
    if ($run) { $p['reg:Run|Workbench'] = "$($run.GetValue('Workbench', ''))"; $run.Close() }
    Get-RegistryValues 'Software\Python\Workbench' $p 'reg:Python'

    $docs = [Environment]::GetFolderPath('MyDocuments')
    foreach ($f in 'WindowsPowerShell', 'PowerShell') {
        $profilePath = Join-Path $docs "$f\Microsoft.PowerShell_profile.ps1"
        if (Test-Path -LiteralPath $profilePath) { $p["profile:$f"] = Get-Hash $profilePath }
    }

    $files = @()
    if (Test-Path -LiteralPath "$Root\etc") {
        $files += Get-ChildItem -LiteralPath "$Root\etc" -Recurse -File -Force
    }
    $files += Get-ChildItem -Path "$Root\bin\php\*\php.ini", "$Root\bin\node\*\etc\npmrc", "$Root\bin\git\*\etc\gitconfig", "$Root\bin\composer\composer*", "$Root\bin\yarn\yarn*", "$Root\data\pnpm\bin\*", "$Root\data\settings.json", "$Root\data\root.json" -File -Force -ErrorAction SilentlyContinue
    foreach ($f in $files) {
        $p["file:$($f.FullName.Substring($Root.Length + 1))"] = Get-Hash $f.FullName
    }

    foreach ($tool in @(Get-ChildItem -LiteralPath "$Root\bin" -Directory -Force)) {
        foreach ($i in @(Get-ChildItem -LiteralPath $tool.FullName -Force)) {
            if ($i.LinkType) { $p["junction:$($tool.Name)\$($i.Name)"] = "$(@($i.Target)[0])" }
        }
    }
    $p
}

if (-not (Test-Path -LiteralPath $Out)) { New-Item -ItemType Directory -Force $Out | Out-Null }

if ($Action -eq 'Capture') {
    if (-not (Test-Path -LiteralPath $Root)) { throw "$Root does not exist." }
    $picture = Get-Picture
    $file = Join-Path $Out "real-$Name.json"
    $picture | ConvertTo-Json | Set-Content -LiteralPath $file -Encoding UTF8
    Write-Output "$($picture.Count) entries saved to $file"
    return
}

function Read-Picture([string]$Which) {
    $json = Get-Content -LiteralPath (Join-Path $Out "real-$Which.json") -Raw -Encoding UTF8 | ConvertFrom-Json
    $h = @{}
    foreach ($prop in $json.PSObject.Properties) { $h[$prop.Name] = "$($prop.Value)" }
    $h
}

$a = Read-Picture $Name
$b = Read-Picture $With
$count = 0
foreach ($k in (@($a.Keys) + @($b.Keys) | Sort-Object -Unique)) {
    if (-not $a.ContainsKey($k)) { Write-Output "added    $k"; $count++ }
    elseif (-not $b.ContainsKey($k)) { Write-Output "removed  $k"; $count++ }
    elseif ($a[$k] -cne $b[$k]) { Write-Output "changed  $k"; $count++ }
}
Write-Output "$count difference(s) between $Name and $With."
