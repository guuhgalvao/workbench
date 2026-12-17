<#
.SYNOPSIS
  Fake Workbench root for the phase 7 tests (Node, npm and pnpm), with real
  downloads from nodejs.org and GitHub, without touching C:\workbench\bin,
  the real environment or nvm-windows.

.DESCRIPTION
  Setup creates %TEMP%\workbench-tests\phase7 with:
    - an empty bin\php, bin\node and bin\pnpm, etc\php\profile.json and
      etc\ssl\cacert.pem (copies), tmp and data;
    - a fake nvm-windows: nvm\v24.16.0\ (an empty folder with a marker) and
      the nodejs link (a junction here; the real one is a symlink);
    - fake registry keys HKCU\Software\WorkbenchTest\phase7\{Environment,
      SystemEnvironment,Run} like this PC today: the user PATH with the PHP
      entries and the stand-alone pnpm (%LOCALAPPDATA%\pnpm), PNPM_HOME and
      the nvm variables in both environments, and nvm and nodejs in the
      system PATH.

  Scenario runs the acceptance criteria of phase 7 with wb.exe (REAL
  downloads: Node 26, 24.22.3 and 16.20.2 from nodejs.org, pnpm 12 from
  GitHub, about 150 MB):
    1. installs them (SHA-256 checked), switches to Node 24 and pnpm 12;
    2. integrates the fake user environment (PNPM_HOME replaced);
    3. node -v, npm -v, pnpm -v, npm config get cache and pnpm store path
       with a session PATH built from the fake user PATH;
    4. in that same session, wb node use 26 changes node -v (the junction);
    5. runs nvm-system-ADMIN.ps1 against the fake system key, then
       wb node migrate-nvm (nvm and nodejs go to _archive\nvm);
    6. wb doctor.

  Launch starts Workbench.exe against the root and the keys (quit the tray
  Workbench first: a second copy only focuses the first).
  Wb runs wb.exe against the root and the keys (the arguments after -WbArgs).
  Cleanup sends the root to the Recycle Bin and removes the fake keys. The
  zips stay in the root's data\downloads (they go to the Recycle Bin with it).

  Without -Apply, Setup, Scenario and Cleanup only print what they would do.
  Run Setup and Launch from your own PowerShell: keys written from a shell
  started by the Claude desktop app are not visible to the Workbench of the
  desktop session (phase 4 report, 4.7).

.EXAMPLE
  .\fake-root.ps1 -Action Setup -Apply
  .\fake-root.ps1 -Action Scenario -Apply
  .\fake-root.ps1 -Action Launch
  .\fake-root.ps1 -Action Wb -WbArgs node,list
  .\fake-root.ps1 -Action Cleanup -Apply
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidateSet('Setup', 'Scenario', 'Launch', 'Wb', 'Cleanup')]
    [string]$Action,
    # Default: target\release\Workbench.exe of this repository.
    [string]$Exe = '',
    # Default: target\release\wb.exe of this repository.
    [string]$WbExe = '',
    [string[]]$WbArgs = @(),
    [switch]$Apply
)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'

if (-not $Exe) { $Exe = Join-Path $PSScriptRoot '..\..\target\release\Workbench.exe' }
if (-not $WbExe) { $WbExe = Join-Path $PSScriptRoot '..\..\target\release\wb.exe' }

# Long form of %TEMP%: junction targets are stored long, and the core
# compares paths as text.
$Temp = (Get-Item -LiteralPath $env:TEMP).FullName
$Root = Join-Path $Temp 'workbench-tests\phase7'
$KeyBase = 'Software\WorkbenchTest\phase7'
$RealRoot = 'C:\workbench'
$LegacyPnpm = Join-Path $env:LOCALAPPDATA 'pnpm'

function Get-KeyArgs {
    @('--root', $Root, '--user-env-key', "HKCU\$KeyBase\Environment", '--system-env-key', "HKCU\$KeyBase\SystemEnvironment")
}

function Set-Value([string]$Sub, [string]$Name, [string]$Value, [string]$Kind = 'String') {
    $k = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$KeyBase\$Sub")
    try { $k.SetValue($Name, $Value, [Microsoft.Win32.RegistryValueKind]$Kind) }
    finally { $k.Close() }
}

function Get-Value([string]$Sub, [string]$Name) {
    $k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("$KeyBase\$Sub")
    if ($null -eq $k) { return $null }
    try { return $k.GetValue($Name, $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames) }
    finally { $k.Close() }
}

# Runs a native program with its stderr as plain text: in Windows PowerShell
# 5.1, with $ErrorActionPreference = 'Stop', a redirected stderr line of a
# native program would stop the script.
function Invoke-NativeText([scriptblock]$Block) {
    $old = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        & $Block 2>&1 | ForEach-Object {
            if ($_ -is [System.Management.Automation.ErrorRecord]) { $_.Exception.Message } else { "$_" }
        }
    } finally { $ErrorActionPreference = $old }
}

function Invoke-Wb([string[]]$WbArguments, [switch]$AllowFail) {
    $wbPath = (Resolve-Path $WbExe).Path
    Write-Output "> wb $($WbArguments -join ' ')"
    $keyArgs = Get-KeyArgs
    Invoke-NativeText { & $wbPath @keyArgs @WbArguments }
    if ($LASTEXITCODE -ne 0 -and -not $AllowFail) { throw "wb exited with $LASTEXITCODE" }
}

function Show([string]$Label, [scriptblock]$Block) {
    $out = (Invoke-NativeText $Block | Out-String).Trim()
    Write-Output ("  {0,-26} {1}" -f $Label, ($out -replace "`r?`n", ' | '))
}

switch ($Action) {
    'Setup' {
        $userPath = @(
            "$Root\bin\wb",
            "$Root\bin\php\current",
            "$Root\bin\composer",
            $LegacyPnpm,
            'C:\Users\fake\bin',
            "$Root\data\composer\vendor\bin"
        ) -join ';'
        $systemPath = "C:\Windows\System32;C:\Windows;$Root\nvm;$Root\nodejs"
        Write-Output "Folder: $Root"
        Write-Output '  create bin\php, bin\node, bin\pnpm, tmp, data'
        Write-Output "  copy $RealRoot\etc\php\profile.json and $RealRoot\etc\ssl\cacert.pem"
        Write-Output '  fake nvm: nvm\v24.16.0 and the nodejs junction'
        Write-Output "Keys: HKCU\$KeyBase"
        Write-Output "  Environment\Path                = $userPath"
        Write-Output "  Environment\COMPOSER_HOME       = $Root\data\composer"
        Write-Output "  Environment\PNPM_HOME           = $LegacyPnpm"
        Write-Output "  Environment\NVM_HOME, NVM_SYMLINK = $Root\nvm, $Root\nodejs"
        Write-Output "  SystemEnvironment\Path          = $systemPath"
        Write-Output "  SystemEnvironment\NVM_HOME, NVM_SYMLINK"
        Write-Output '  Run                             = (empty)'
        if (-not $Apply) { Write-Output 'Simulation: nothing was written. Run again with -Apply.'; return }
        if (Test-Path $Root) { throw "$Root already exists: run Cleanup first." }
        New-Item -ItemType Directory -Force "$Root\bin\php", "$Root\bin\node", "$Root\bin\pnpm", "$Root\etc\php", "$Root\etc\ssl", "$Root\data\composer", "$Root\bin\composer", "$Root\bin\wb", "$Root\tmp", "$Root\nvm\v24.16.0" | Out-Null
        Set-Content -LiteralPath "$Root\nvm\v24.16.0\fake-nvm-version.txt" -Value 'fake nvm version folder (phase 7 test)' -Encoding ASCII
        Set-Content -LiteralPath "$Root\nvm\settings.txt" -Value "root: $Root\nvm" -Encoding ASCII
        cmd.exe /c mklink /J "$Root\nodejs" "$Root\nvm\v24.16.0" | Out-Null
        Copy-Item "$RealRoot\etc\php\profile.json" "$Root\etc\php\profile.json"
        Copy-Item "$RealRoot\etc\ssl\cacert.pem" "$Root\etc\ssl\cacert.pem"
        Set-Value 'Environment' 'Path' $userPath
        Set-Value 'Environment' 'COMPOSER_HOME' "$Root\data\composer"
        Set-Value 'Environment' 'PNPM_HOME' $LegacyPnpm
        Set-Value 'Environment' 'NVM_HOME' "$Root\nvm" 'ExpandString'
        Set-Value 'Environment' 'NVM_SYMLINK' "$Root\nodejs" 'ExpandString'
        Set-Value 'SystemEnvironment' 'Path' $systemPath
        Set-Value 'SystemEnvironment' 'NVM_HOME' "$Root\nvm" 'ExpandString'
        Set-Value 'SystemEnvironment' 'NVM_SYMLINK' "$Root\nodejs" 'ExpandString'
        [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$KeyBase\Run").Close()
        Write-Output 'Done.'
    }
    'Scenario' {
        Write-Output "Root: $Root (real downloads from nodejs.org and GitHub, about 150 MB)"
        Write-Output '  wb node install 26 / 24.22.3 / 16 --apply; wb pnpm install latest --apply'
        Write-Output '  wb node use 24; wb pnpm use 12; wb integrate --apply --replace PNPM_HOME'
        Write-Output '  node -v, npm -v, pnpm -v, npm config get cache, pnpm store path (session PATH from the fake user PATH)'
        Write-Output '  wb node use 26 in the same session: node -v changes; then back to 24'
        Write-Output '  nvm-system-ADMIN.ps1 -TestKey (fake system key) -Apply; wb node migrate-nvm --apply; wb doctor'
        if (-not $Apply) { Write-Output 'Simulation: nothing was run. Run again with -Apply.'; return }
        if (-not (Test-Path $Root)) { throw "$Root does not exist: run Setup first." }

        foreach ($v in @('26', '24.22.3', '16')) { Invoke-Wb @('node', 'install', $v, '--apply'); Write-Output '' }
        Invoke-Wb @('pnpm', 'install', 'latest', '--apply'); Write-Output ''
        Invoke-Wb @('node', 'use', '24')
        Invoke-Wb @('pnpm', 'use', '12')
        Write-Output ''
        Invoke-Wb @('integrate', '--apply', '--replace', 'PNPM_HOME')
        Write-Output ''

        # A session like a terminal opened after the integration: its PATH is
        # the fake user PATH (expanded), then the system one; the pnpm
        # variables come from the fake user key.
        $savedPath = $env:Path
        $saved = @{}
        foreach ($n in @('PNPM_HOME', 'pnpm_config_cache_dir', 'pnpm_config_state_dir')) {
            $saved[$n] = [Environment]::GetEnvironmentVariable($n, 'Process')
            [Environment]::SetEnvironmentVariable($n, (Get-Value 'Environment' $n), 'Process')
        }
        try {
            $env:Path = [Environment]::ExpandEnvironmentVariables((Get-Value 'Environment' 'Path')) + ';C:\Windows\System32;C:\Windows'
            Write-Output 'Session (PATH from the fake user key):'
            Show 'where.exe node' { where.exe node }
            Show 'node -v' { node -v }
            Show 'npm -v' { npm -v }
            Show 'npm config get cache' { npm config get cache }
            Show 'where.exe pnpm' { where.exe pnpm }
            Show 'pnpm -v' { pnpm -v }
            Show 'pnpm store path' { pnpm store path }
            Show 'pnpm config get cacheDir' { pnpm config get cacheDir }
            Show 'pnpm config get stateDir' { pnpm config get stateDir }
            Write-Output ''
            Write-Output 'The same session, after wb node use 26 (PATH not reread):'
            Invoke-Wb @('node', 'use', '26') | Out-Null
            Show 'node -v' { node -v }
            Invoke-Wb @('node', 'use', '16') | Out-Null
            Show 'node -v (after use 16)' { node -v }
            Show 'pnpm -v (Node 16)' { pnpm -v }
            Invoke-Wb @('node', 'use', '24') | Out-Null
            Show 'node -v (back to 24)' { node -v }
        } finally {
            $env:Path = $savedPath
            foreach ($n in $saved.Keys) { [Environment]::SetEnvironmentVariable($n, $saved[$n], 'Process') }
        }
        Write-Output ''
        Write-Output 'migrate-nvm before the system cleanup (must refuse):'
        Invoke-Wb @('node', 'migrate-nvm', '--apply') -AllowFail
        Write-Output ''
        & (Join-Path $PSScriptRoot 'nvm-system-ADMIN.ps1') -TestKey "$KeyBase\SystemEnvironment" -Root $Root -Apply
        Write-Output ''
        Invoke-Wb @('node', 'migrate-nvm', '--apply')
        Write-Output ''
        Write-Output "_archive\nvm: $((Get-ChildItem "$Root\_archive\nvm" -Force | ForEach-Object Name) -join ', ')"
        Write-Output "User Path:   $(Get-Value 'Environment' 'Path')"
        Write-Output "System Path: $(Get-Value 'SystemEnvironment' 'Path')"
        Write-Output ''
        Invoke-Wb @('doctor') -AllowFail
    }
    'Launch' {
        $exePath = (Resolve-Path $Exe).Path
        if (Get-Process Workbench -ErrorAction SilentlyContinue) {
            throw 'Workbench.exe is running: quit it from the tray first (a second copy only focuses the first).'
        }
        $cmd = "`"$exePath`" --root `"$Root`" --user-env-key HKCU\$KeyBase\Environment --system-env-key HKCU\$KeyBase\SystemEnvironment --run-key HKCU\$KeyBase\Run"
        Write-Output $cmd
        $r = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = $cmd; CurrentDirectory = (Split-Path $exePath) }
        if ($r.ReturnValue -ne 0) { throw "Win32_Process.Create returned $($r.ReturnValue)" }
        Start-Sleep -Seconds 2
        # A second copy with the same flags opens the window of the first.
        Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = $cmd; CurrentDirectory = (Split-Path $exePath) } | Out-Null
    }
    'Wb' {
        Invoke-Wb $WbArgs -AllowFail
        exit $LASTEXITCODE
    }
    'Cleanup' {
        Write-Output "Send $Root to the Recycle Bin (the junctions are removed first, as links) and remove HKCU\$KeyBase."
        if (-not $Apply) { Write-Output 'Simulation: nothing was removed. Run again with -Apply.'; return }
        if (-not $Root.StartsWith((Join-Path $Temp 'workbench-tests'))) { throw "Unexpected folder: $Root" }
        foreach ($link in @("$Root\bin\php\current", "$Root\bin\node\current", "$Root\bin\pnpm\current", "$Root\nodejs", "$Root\_archive\nvm\nodejs")) {
            if ((Test-Path -LiteralPath $link) -and ((Get-Item -LiteralPath $link -Force).LinkType)) { [System.IO.Directory]::Delete($link) }
        }
        if (Test-Path $Root) {
            Add-Type -AssemblyName Microsoft.VisualBasic
            [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory($Root, 'OnlyErrorDialogs', 'SendToRecycleBin')
        }
        [Microsoft.Win32.Registry]::CurrentUser.DeleteSubKeyTree($KeyBase, $false)
        $parent = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\WorkbenchTest')
        if ($null -ne $parent) {
            $empty = $parent.SubKeyCount -eq 0 -and $parent.ValueCount -eq 0
            $parent.Close()
            if ($empty) { [Microsoft.Win32.Registry]::CurrentUser.DeleteSubKey('Software\WorkbenchTest', $false) }
        }
        Write-Output 'Done.'
    }
}
