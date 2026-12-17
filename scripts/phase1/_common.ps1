# Shared helpers for the phase 1 scripts.
# Dot-source it from each script:  . "$PSScriptRoot\_common.ps1"
# Windows PowerShell 5.1 compatible. Keep this file ASCII-only.

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

# ---------------------------------------------------------------------------
# Constants
# ---------------------------------------------------------------------------

$script:Root        = 'C:\workbench'
$script:PhpDir      = Join-Path $Root 'bin\php'
$script:CurrentLink = Join-Path $PhpDir 'current'
$script:ComposerDir = Join-Path $Root 'bin\composer'
$script:DataDir     = Join-Path $Root 'data'
$script:BackupRoot  = Join-Path $DataDir 'backup'
$script:DownloadDir = Join-Path $DataDir 'downloads'
$script:ManifestPath = Join-Path $DownloadDir 'manifest.json'
$script:ComposerHome = Join-Path $DataDir 'composer'
$script:TmpDir      = Join-Path $Root 'tmp'
$script:StagingDir  = Join-Path $TmpDir 'staging'
$script:EtcPhpDir   = Join-Path $Root 'etc\php'
$script:EtcSslDir   = Join-Path $Root 'etc\ssl'
$script:CaCertPath  = Join-Path $EtcSslDir 'cacert.pem'
$script:ArchiveDir  = Join-Path $Root '_archive'
$script:OldComposerDir = 'C:\composer'
$script:LaragonDir  = 'C:\laragon'
$script:AppDataComposer = Join-Path ([Environment]::GetFolderPath('ApplicationData')) 'Composer'

# Repository root (scripts\phase1 -> scripts -> repo).
$script:RepoDir     = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$script:RepoProfile = Join-Path $RepoDir 'docs\spec\profile.json'

$script:ReleasesJsonUrl = 'https://downloads.php.net/~windows/releases/releases.json'
$script:PhpReleasesBase = 'https://downloads.php.net/~windows/releases/'
$script:CaCertUrl       = 'https://curl.se/ca/cacert.pem'
$script:CaCertShaUrl    = 'https://curl.se/ca/cacert.pem.sha256'
$script:HttpsTestUrl    = 'https://curl.se/ca/cacert.pem.sha256'
$script:AllowedHosts    = @('downloads.php.net', 'windows.php.net', 'pecl.php.net', 'curl.se')

# Target NTS builds (docs/plan.md, "Versoes-alvo").
$script:Targets = @(
    [pscustomobject]@{ Minor = '8.5'; Release = '8.5.12-1'; Version = '8.5.12'; Compiler = 'vs17'; Name = 'php-8.5.12-1-nts-Win32-vs17-x64'; TsName = 'php-8.5.12-Win32-vs17-x64' }
    [pscustomobject]@{ Minor = '8.4'; Release = '8.4.27-1'; Version = '8.4.27'; Compiler = 'vs17'; Name = 'php-8.4.27-1-nts-Win32-vs17-x64'; TsName = 'php-8.4.27-Win32-vs17-x64' }
    [pscustomobject]@{ Minor = '8.3'; Release = '8.3.36-1'; Version = '8.3.36'; Compiler = 'vs16'; Name = 'php-8.3.36-1-nts-Win32-vs16-x64'; TsName = 'php-8.3.36-Win32-vs16-x64' }
    [pscustomobject]@{ Minor = '8.2'; Release = '8.2.35-1'; Version = '8.2.35'; Compiler = 'vs16'; Name = 'php-8.2.35-1-nts-Win32-vs16-x64'; TsName = 'php-8.2.35-Win32-vs16-x64' }
    [pscustomobject]@{ Minor = '8.0'; Release = '8.0.30';   Version = '8.0.30'; Compiler = 'vs16'; Name = 'php-8.0.30-nts-Win32-vs16-x64';   TsName = 'php-8.0.9-Win32-vs16-x64' }
    [pscustomobject]@{ Minor = '7.4'; Release = '7.4.33';   Version = '7.4.33'; Compiler = 'vc15'; Name = 'php-7.4.33-nts-Win32-vc15-x64';   TsName = 'php-7.4.9-Win32-vc15-x64' }
)

# The junction starts on this build (8.3: the version in use on 2026-10-29).
$script:InitialTarget = 'php-8.3.36-1-nts-Win32-vs16-x64'

# php.ini directives that exist in the old TS files, are outside the profile,
# and were already decided to stay out (phase 0 report, section 3.8).
$script:DecidedExclusions = @('include_path')

# System PATH entries removed by 05 (plus empty entries).
# The PHP entry switched from 8.2.35 to 8.3.36 on 2026-10-29; both are listed,
# the absent one is reported as "not present".
$script:SystemPathRemovals = @(
    'C:\workbench\bin\php\php-8.3.36-Win32-vs16-x64',
    'C:\workbench\bin\php\php-8.2.35-Win32-vs16-x64',
    'C:\composer',
    (Join-Path $env:TEMP 'PhpWebStudy-Data\env\nginx'),
    'C:\Program Files\nodejs\'
)

$script:UserEnvSubKey   = 'Environment'
$script:SystemEnvSubKey = 'SYSTEM\CurrentControlSet\Control\Session Manager\Environment'

# ---------------------------------------------------------------------------
# Output
# ---------------------------------------------------------------------------

function Write-Section([string]$Title) {
    Write-Host ''
    Write-Host "== $Title ==" -ForegroundColor Cyan
}

# Marks: + add, - remove, ~ change, = keep, ! warning, x error, v ok
function Write-Mark([string]$Mark, [string]$Text) {
    $color = switch ($Mark) {
        '+' { 'Green' }   '-' { 'Red' }    '~' { 'Yellow' } '=' { 'Gray' }
        '!' { 'Magenta' } 'x' { 'Red' }    'v' { 'Green' }  default { 'White' }
    }
    Write-Host ("  {0} {1}" -f $Mark, $Text) -ForegroundColor $color
}

function Write-Info([string]$Text) { Write-Host "  $Text" }

function Write-ModeBanner([bool]$Apply, [string]$ScriptName) {
    Write-Host ''
    if ($Apply) {
        Write-Host "[$ScriptName] APPLY mode: changes will be made." -ForegroundColor Yellow
    } else {
        Write-Host "[$ScriptName] SIMULATION mode: nothing will be changed. Run again with -Apply to apply." -ForegroundColor Cyan
    }
}

function Stop-Script([string]$Message, [int]$Code = 1) {
    Write-Host ''
    Write-Host "STOP: $Message" -ForegroundColor Red
    exit $Code
}

# ---------------------------------------------------------------------------
# Generic helpers
# ---------------------------------------------------------------------------

function Get-Timestamp { Get-Date -Format 'yyyyMMdd-HHmmss' }

function Get-Prop($Object, [string]$Name) {
    if ($null -eq $Object) { return $null }
    $p = $Object.PSObject.Properties[$Name]
    if ($null -eq $p) { return $null }
    return $p.Value
}

function Get-Targets([string[]]$Only) {
    if (-not $Only -or $Only.Count -eq 0) { return $Targets }
    $selected = @($Targets | Where-Object { $Only -contains $_.Minor })
    $unknown = @($Only | Where-Object { @($Targets.Minor) -notcontains $_ })
    if ($unknown.Count -gt 0) { Stop-Script ("Unknown version(s) in -Only: {0}. Valid: {1}" -f ($unknown -join ', '), (@($Targets.Minor) -join ', ')) }
    return $selected
}

function New-BackupDir([string]$Tag) {
    $dir = Join-Path $BackupRoot ("{0}-{1}" -f (Get-Timestamp), $Tag)
    New-Item -ItemType Directory -Path $dir -Force | Out-Null
    return $dir
}

function Write-TextFile([string]$Path, [string]$Text) {
    $parent = Split-Path $Path -Parent
    if ($parent -and -not (Test-Path -LiteralPath $parent)) { New-Item -ItemType Directory -Path $parent -Force | Out-Null }
    [System.IO.File]::WriteAllText($Path, $Text, (New-Object System.Text.UTF8Encoding($false)))
}

function Save-Json($Object, [string]$Path) {
    Write-TextFile $Path ($Object | ConvertTo-Json -Depth 12)
}

function Read-Json([string]$Path) {
    return ([System.IO.File]::ReadAllText($Path) | ConvertFrom-Json)
}

function Get-Sha256([string]$Path) {
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Format-Size([long]$Bytes) {
    if ($Bytes -ge 1MB) { return ('{0:N1} MB' -f ($Bytes / 1MB)) }
    if ($Bytes -ge 1KB) { return ('{0:N1} KB' -f ($Bytes / 1KB)) }
    return "$Bytes B"
}

function Test-IsAdmin {
    $id = [Security.Principal.WindowsIdentity]::GetCurrent()
    return (New-Object Security.Principal.WindowsPrincipal($id)).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Assert-AllowedUrl([string]$Url) {
    $uri = [Uri]$Url
    if ($uri.Scheme -ne 'https' -or $AllowedHosts -notcontains $uri.Host) {
        Stop-Script "Download host not allowed: $Url (allowed: $($AllowedHosts -join ', '))"
    }
}

# Quote one argument using the MSVC command line rules.
function ConvertTo-ArgString([string]$Arg) {
    if ($Arg -eq '') { return '""' }
    if ($Arg -notmatch '[\s"]') { return $Arg }
    $sb = New-Object System.Text.StringBuilder
    [void]$sb.Append('"')
    $slashes = 0
    foreach ($ch in $Arg.ToCharArray()) {
        if ($ch -eq '\') { $slashes++; continue }
        if ($ch -eq '"') { [void]$sb.Append('\' * ($slashes * 2 + 1)); [void]$sb.Append('"'); $slashes = 0; continue }
        if ($slashes -gt 0) { [void]$sb.Append('\' * $slashes); $slashes = 0 }
        [void]$sb.Append($ch)
    }
    if ($slashes -gt 0) { [void]$sb.Append('\' * ($slashes * 2)) }
    [void]$sb.Append('"')
    return $sb.ToString()
}

# Runs an executable and captures stdout, stderr and the exit code.
# Avoids the 2>&1 / NativeCommandError problem of Windows PowerShell 5.1.
function Invoke-Native {
    param(
        [Parameter(Mandatory)] [string]$FilePath,
        [string[]]$Arguments = @(),
        [hashtable]$Environment,
        [string]$WorkingDirectory
    )
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $FilePath
    $psi.Arguments = (@($Arguments | ForEach-Object { ConvertTo-ArgString $_ }) -join ' ')
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true
    if ($WorkingDirectory) { $psi.WorkingDirectory = $WorkingDirectory }
    if ($Environment) {
        foreach ($k in $Environment.Keys) { $psi.EnvironmentVariables[$k] = [string]$Environment[$k] }
    }
    $p = [System.Diagnostics.Process]::Start($psi)
    $outTask = $p.StandardOutput.ReadToEndAsync()
    $errTask = $p.StandardError.ReadToEndAsync()
    $p.WaitForExit()
    return [pscustomobject]@{
        ExitCode = $p.ExitCode
        StdOut   = $outTask.Result
        StdErr   = $errTask.Result
    }
}

# Downloads a URL to a file with curl.exe (ships with Windows).
function Invoke-Download([string]$Url, [string]$OutFile) {
    Assert-AllowedUrl $Url
    $parent = Split-Path $OutFile -Parent
    if (-not (Test-Path -LiteralPath $parent)) { New-Item -ItemType Directory -Path $parent -Force | Out-Null }
    $r = Invoke-Native -FilePath 'curl.exe' -Arguments @('--fail', '--location', '--retry', '3', '--silent', '--show-error', '--output', $OutFile, $Url)
    if ($r.ExitCode -ne 0) { Stop-Script "Download failed ($($r.ExitCode)): $Url`n$($r.StdErr)" }
}

# Downloads a URL and returns its body as text (small files only).
function Get-UrlText([string]$Url) {
    Assert-AllowedUrl $Url
    $r = Invoke-Native -FilePath 'curl.exe' -Arguments @('--fail', '--location', '--retry', '3', '--silent', '--show-error', $Url)
    if ($r.ExitCode -ne 0) { Stop-Script "Request failed ($($r.ExitCode)): $Url`n$($r.StdErr)" }
    return $r.StdOut
}

# Prints a unified diff between two files (git diff --no-index).
function Show-Diff([string]$OldPath, [string]$NewPath) {
    $git = Get-Command git.exe -ErrorAction SilentlyContinue
    if ($git) {
        $r = Invoke-Native -FilePath $git.Source -Arguments @('diff', '--no-index', '--no-color', '--ignore-cr-at-eol', '--', $OldPath, $NewPath)
        if ($r.ExitCode -eq 0) { Write-Info '(no differences)'; return }
        foreach ($line in ($r.StdOut -split "`r?`n")) {
            if ($line -match '^\+(?!\+\+)') { Write-Host "    $line" -ForegroundColor Green }
            elseif ($line -match '^-(?!--)') { Write-Host "    $line" -ForegroundColor Red }
            elseif ($line -ne '') { Write-Host "    $line" -ForegroundColor DarkGray }
        }
        return
    }
    $old = Get-Content -LiteralPath $OldPath
    $new = Get-Content -LiteralPath $NewPath
    Compare-Object $old $new | ForEach-Object {
        if ($_.SideIndicator -eq '=>') { Write-Mark '+' $_.InputObject } else { Write-Mark '-' $_.InputObject }
    }
}

# ---------------------------------------------------------------------------
# Registry (environment variables)
# ---------------------------------------------------------------------------

function Open-EnvKey([ValidateSet('User', 'System')] [string]$Scope, [bool]$Writable = $false) {
    if ($Scope -eq 'User') { $k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($UserEnvSubKey, $Writable) }
    else { $k = [Microsoft.Win32.Registry]::LocalMachine.OpenSubKey($SystemEnvSubKey, $Writable) }
    if ($null -eq $k) { Stop-Script "Cannot open the $Scope environment registry key." }
    return $k
}

# Reads a value without expanding %VARS%. Returns Exists, Kind, Raw.
function Get-EnvValue([string]$Scope, [string]$Name) {
    $k = Open-EnvKey $Scope
    try {
        if (@($k.GetValueNames()) -notcontains $Name) {
            return [pscustomobject]@{ Scope = $Scope; Name = $Name; Exists = $false; Kind = $null; Raw = $null }
        }
        $raw = $k.GetValue($Name, $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
        $kind = $k.GetValueKind($Name).ToString()
        return [pscustomobject]@{ Scope = $Scope; Name = $Name; Exists = $true; Kind = $kind; Raw = [string]$raw }
    } finally { $k.Close() }
}

function Set-EnvValue([string]$Scope, [string]$Name, [string]$Value, [string]$Kind) {
    if ($Kind -ne 'String' -and $Kind -ne 'ExpandString') { Stop-Script "Unexpected registry value kind '$Kind' for $Name." }
    $k = Open-EnvKey $Scope $true
    try { $k.SetValue($Name, $Value, [Microsoft.Win32.RegistryValueKind]$Kind) } finally { $k.Close() }
}

function Remove-EnvValue([string]$Scope, [string]$Name) {
    $k = Open-EnvKey $Scope $true
    try { $k.DeleteValue($Name, $false) } finally { $k.Close() }
}

function Get-RegPath([string]$Scope) {
    $v = Get-EnvValue $Scope 'Path'
    if (-not $v.Exists) { Stop-Script "$Scope PATH not found in the registry." }
    $entries = @($v.Raw -split ';')
    return [pscustomobject]@{ Scope = $Scope; Kind = $v.Kind; Raw = $v.Raw; Entries = $entries }
}

function Set-RegPath([string]$Scope, [string[]]$Entries, [string]$Kind) {
    $raw = ($Entries -join ';')
    Set-EnvValue $Scope 'Path' $raw $Kind
    $check = Get-RegPath $Scope
    if ($check.Raw -ne $raw -or $check.Kind -ne $Kind) { Stop-Script "$Scope PATH read-back does not match what was written." }
}

function Get-NormalizedEntry([string]$Entry) {
    return $Entry.Trim().Replace('/', '\').TrimEnd('\').ToLowerInvariant()
}

function Compare-PathEntry([string]$A, [string]$B) {
    return (Get-NormalizedEntry $A) -eq (Get-NormalizedEntry $B)
}

function Test-PathContains([string[]]$Entries, [string]$Entry) {
    foreach ($e in $Entries) { if (Compare-PathEntry $e $Entry) { return $true } }
    return $false
}

function Write-PathList([string]$Title, [object[]]$Rows) {
    # Rows: objects with Mark and Entry.
    Write-Section $Title
    $i = 0
    foreach ($r in $Rows) {
        $i++
        $label = $r.Entry
        if ($label -eq '') { $label = '(empty entry)' }
        Write-Mark $r.Mark ("{0,2}. {1}" -f $i, $label)
    }
}

# Broadcasts WM_SETTINGCHANGE("Environment") so new processes see the change.
function Send-SettingChange {
    if (-not ('Workbench.NativeMethods' -as [type])) {
        Add-Type -Namespace Workbench -Name NativeMethods -MemberDefinition @'
[DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
public static extern System.IntPtr SendMessageTimeout(System.IntPtr hWnd, uint Msg, System.UIntPtr wParam, string lParam, uint fuFlags, uint uTimeout, out System.UIntPtr lpdwResult);
'@
    }
    $result = [UIntPtr]::Zero
    [void][Workbench.NativeMethods]::SendMessageTimeout([IntPtr]0xffff, 0x001A, [UIntPtr]::Zero, 'Environment', 0x0002, 5000, [ref]$result)
    Write-Mark 'v' 'Broadcast WM_SETTINGCHANGE (Environment). Open a new terminal to see the change.'
}

# ---------------------------------------------------------------------------
# Filesystem
# ---------------------------------------------------------------------------

function Get-JunctionTarget([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return $null }
    $item = Get-Item -LiteralPath $Path -Force
    if ($item.LinkType -ne 'Junction') { return $null }
    return [string](@($item.Target)[0])
}

function Test-IsJunction([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return $false }
    return ((Get-Item -LiteralPath $Path -Force).LinkType -eq 'Junction')
}

# Moves a file or folder (a rename when on the same volume). Never deletes.
function Move-Entry([string]$From, [string]$To) {
    if (Test-Path -LiteralPath $To) { Stop-Script "Destination already exists: $To" }
    $parent = Split-Path $To -Parent
    if (-not (Test-Path -LiteralPath $parent)) { New-Item -ItemType Directory -Path $parent -Force | Out-Null }
    $item = Get-Item -LiteralPath $From -Force
    if ($item.PSIsContainer) { [System.IO.Directory]::Move($From, $To) } else { [System.IO.File]::Move($From, $To) }
}

# Lists files under a folder with size and SHA-256 (relative paths).
function Get-FileInventory([string]$Dir) {
    if (-not (Test-Path -LiteralPath $Dir)) { return @() }
    $base = (Resolve-Path -LiteralPath $Dir).Path.TrimEnd('\')
    return @(Get-ChildItem -LiteralPath $Dir -Recurse -File -Force | Sort-Object FullName | ForEach-Object {
        [pscustomobject]@{
            Path   = $_.FullName.Substring($base.Length + 1)
            Size   = $_.Length
            Sha256 = Get-Sha256 $_.FullName
        }
    })
}

# ---------------------------------------------------------------------------
# PHP
# ---------------------------------------------------------------------------

function Get-PhpExe([string]$Dir) { return (Join-Path $Dir 'php.exe') }

function Get-PhpModules([string]$Dir, [switch]$NoIni) {
    $phpArgs = @('-m')
    if ($NoIni) { $phpArgs = @('-n', '-m') }
    $r = Invoke-Native -FilePath (Get-PhpExe $Dir) -Arguments $phpArgs
    $mods = @(($r.StdOut -split "`r?`n") | Where-Object { $_ -ne '' -and $_ -notmatch '^\[' } | ForEach-Object { $_.Trim().ToLowerInvariant() } | Select-Object -Unique)
    return [pscustomobject]@{ Result = $r; Modules = $mods }
}

# Compares "7.4" style versions. Rule examples: "<8.0", ">=8.5".
function Test-VersionRule([string]$Minor, [string]$Rule) {
    if ($Rule -notmatch '^(<=|>=|<|>|=)?\s*(\d+\.\d+)$') { Stop-Script "Unsupported version rule: $Rule" }
    $op = $Matches[1]; $ref = [version]$Matches[2]; $v = [version]$Minor
    switch ($op) {
        '<'  { return $v -lt $ref }
        '<=' { return $v -le $ref }
        '>'  { return $v -gt $ref }
        '>=' { return $v -ge $ref }
        default { return $v -eq $ref }
    }
}

# Extension name for a given PHP minor (e.g. gd -> gd2 before 8.0).
function Get-ExtensionFileName($ProfileData, [string]$Ext, [string]$Minor) {
    $map = Get-Prop $ProfileData.extensionNameByVersion $Ext
    if ($null -ne $map) {
        foreach ($p in $map.PSObject.Properties) {
            if (Test-VersionRule $Minor $p.Name) { return [string]$p.Value }
        }
    }
    return $Ext
}

function Test-ZendBuiltIn($ZendExt, [string]$Minor) {
    $from = Get-Prop $ZendExt 'builtInFrom'
    if ($null -eq $from) { return $false }
    return ([version]$Minor -ge [version]$from)
}

# Module names expected in "php -m" for the profile (lowercase).
function Get-ExpectedModules($ProfileData) {
    $list = New-Object System.Collections.Generic.List[string]
    foreach ($e in $ProfileData.extensions) { $list.Add(([string]$e).ToLowerInvariant()) }
    foreach ($z in $ProfileData.zendExtensions) {
        if ($z.name -eq 'opcache') { $list.Add('zend opcache') } else { $list.Add(([string]$z.name).ToLowerInvariant()) }
    }
    foreach ($p in $ProfileData.pecl) { $list.Add(([string]$p.name).ToLowerInvariant()) }
    return $list.ToArray()
}

function Expand-ProfilePath([string]$Template, [string]$VersionDir) {
    $rootFwd = $Root.Replace('\', '/')
    $verFwd = $VersionDir.Replace('\', '/')
    return $Template.Replace('{root}', $rootFwd).Replace('{versionDir}', $verFwd)
}

function Get-PeclZipName($Pecl, [string]$Minor, [string]$Compiler) {
    return ('php_{0}-{1}-{2}-nts-{3}-x64.zip' -f $Pecl.name, $Pecl.version, $Minor, $Compiler)
}

function Get-PeclUrl($Pecl, [string]$Minor, [string]$Compiler) {
    return $Pecl.urlTemplate.Replace('{peclVersion}', $Pecl.version).Replace('{phpMinor}', $Minor).Replace('{ts}', 'nts').Replace('{compiler}', $Compiler).Replace('{arch}', 'x64')
}

function Get-PeclZipPath($Pecl, [string]$Minor, [string]$Compiler) {
    return (Join-Path $DownloadDir ('pecl\{0}\{1}\{2}' -f $Pecl.name, $Pecl.version, (Get-PeclZipName $Pecl $Minor $Compiler)))
}

# ---------------------------------------------------------------------------
# Download manifest (data\downloads\manifest.json)
# ---------------------------------------------------------------------------

function Get-Manifest {
    if (Test-Path -LiteralPath $ManifestPath) {
        $m = Read-Json $ManifestPath
        $files = @{}
        foreach ($p in $m.files.PSObject.Properties) { $files[$p.Name] = $p.Value }
        return $files
    }
    return @{}
}

function Save-Manifest([hashtable]$Files) {
    $ordered = [ordered]@{}
    foreach ($k in ($Files.Keys | Sort-Object)) { $ordered[$k] = $Files[$k] }
    Save-Json ([ordered]@{ schemaVersion = 1; files = $ordered }) $ManifestPath
}

function Get-ManifestKey([string]$FullPath) {
    return $FullPath.Substring($DownloadDir.Length + 1).Replace('\', '/')
}
