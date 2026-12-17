<#
.SYNOPSIS
  Fake Workbench root for the phase 6 tests (editable profile, per-build
  overrides, "Save and apply to all") with two real PHP builds, without the
  network and without touching C:\workbench\bin\php.

.DESCRIPTION
  Setup creates %TEMP%\workbench-tests\phase6 with:
    - copies of two builds of C:\workbench\bin\php (default: the newest 8.3
      and 8.4), read from C:\workbench and never changed there;
    - etc\php\profile.json and etc\ssl\cacert.pem (copies);
    - tmp and data;
    - fake registry keys HKCU\Software\WorkbenchTest\phase6\{Environment,
      SystemEnvironment,Run}, so the app started by Launch never writes the
      real user environment.
  Then it runs wb.exe against the root: "apply-profile" in each copy (their
  php.ini still point to C:\workbench) and "php use" on the last one (the
  bin\php\current junction of the fake root).

  Scenario runs the acceptance criterion of phase 6 with wb.exe: an override
  in each build (memory_limit in the first, max_input_vars and sockets in the
  second), then memory_limit changed in the profile and applied to all.

  Launch starts Workbench.exe against the root and the keys (quit the tray
  Workbench first: a second copy only focuses the first).
  Wb runs wb.exe against the root (the arguments after -WbArgs).
  Cleanup sends the root to the Recycle Bin and removes the fake keys.

  Without -Apply, Setup, Scenario and Cleanup only print what they would do.

  Run Setup and Launch from your own PowerShell: keys written from a shell
  started by the Claude desktop app were not visible to the Workbench of the
  desktop session (phase 4 report, 4.7). wb does not need the keys.

.EXAMPLE
  .\fake-root.ps1 -Action Setup -Apply
  .\fake-root.ps1 -Action Scenario -Apply
  .\fake-root.ps1 -Action Launch
  .\fake-root.ps1 -Action Cleanup -Apply
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidateSet('Setup', 'Scenario', 'Launch', 'Wb', 'Cleanup')]
    [string]$Action,
    # Minors of the builds copied from C:\workbench\bin\php.
    [string[]]$Builds = @('8.3', '8.4'),
    # Default: target\release\Workbench.exe of this repository.
    [string]$Exe = '',
    # Default: target\release\wb.exe of this repository.
    [string]$WbExe = '',
    [string[]]$WbArgs = @(),
    [switch]$Apply
)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'

# In Windows PowerShell 5.1, $PSScriptRoot is empty in parameter defaults.
if (-not $Exe) { $Exe = Join-Path $PSScriptRoot '..\..\target\release\Workbench.exe' }
if (-not $WbExe) { $WbExe = Join-Path $PSScriptRoot '..\..\target\release\wb.exe' }

# Long form of %TEMP%: junction targets are stored long, and the core
# compares paths as text.
$Temp = (Get-Item -LiteralPath $env:TEMP).FullName
$Root = Join-Path $Temp 'workbench-tests\phase6'
$KeyBase = 'Software\WorkbenchTest\phase6'
$RealRoot = 'C:\workbench'

function Get-AppArgs {
    @(
        '--root', "`"$Root`"",
        '--user-env-key', "HKCU\$KeyBase\Environment",
        '--system-env-key', "HKCU\$KeyBase\SystemEnvironment",
        '--run-key', "HKCU\$KeyBase\Run"
    ) -join ' '
}

function Set-Value([string]$Sub, [string]$Name, [string]$Value) {
    $k = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$KeyBase\$Sub")
    try { $k.SetValue($Name, $Value, [Microsoft.Win32.RegistryValueKind]::String) }
    finally { $k.Close() }
}

# The newest build folder of a minor in C:\workbench\bin\php.
function Get-BuildDir([string]$Minor) {
    $d = Get-ChildItem "$RealRoot\bin\php" -Directory |
        Where-Object { $_.Name -like "php-$Minor.*-nts-Win32-*-x64" } |
        Sort-Object Name | Select-Object -Last 1
    if (-not $d) { throw "No $Minor build in $RealRoot\bin\php" }
    return $d
}

function Invoke-Wb([string[]]$WbArguments) {
    $wbPath = (Resolve-Path $WbExe).Path
    Write-Output "> wb $($WbArguments -join ' ')"
    & $wbPath --root $Root @WbArguments
    if ($LASTEXITCODE -ne 0) { throw "wb exited with $LASTEXITCODE" }
}

switch ($Action) {
    'Setup' {
        $dirs = $Builds | ForEach-Object { Get-BuildDir $_ }
        $userPath = @(
            "$Root\bin\php\current",
            "$Root\bin\composer",
            "$Root\data\composer\vendor\bin",
            "$Root\bin\wb",
            'C:\Users\fake\bin'
        ) -join ';'
        Write-Output "Folder: $Root"
        foreach ($d in $dirs) { Write-Output "  copy $($d.FullName) -> bin\php\$($d.Name)" }
        Write-Output "  copy $RealRoot\etc\php\profile.json"
        Write-Output "  copy $RealRoot\etc\ssl\cacert.pem"
        Write-Output '  create tmp, data'
        Write-Output "  wb php apply-profile <each> --apply; wb php use $($Builds[-1])"
        Write-Output "Keys: HKCU\$KeyBase"
        Write-Output "  Environment\Path          = $userPath"
        Write-Output "  Environment\COMPOSER_HOME = $Root\data\composer"
        Write-Output '  SystemEnvironment\Path    = C:\Windows\System32;C:\Windows'
        Write-Output '  Run                       = (empty)'
        if (-not $Apply) { Write-Output 'Simulation: nothing was written. Run again with -Apply.'; return }
        if (Test-Path $Root) { throw "$Root already exists: run Cleanup first." }
        New-Item -ItemType Directory -Force "$Root\bin\php", "$Root\etc\php", "$Root\etc\ssl", "$Root\data\composer", "$Root\bin\composer", "$Root\bin\wb", "$Root\tmp" | Out-Null
        foreach ($d in $dirs) { Copy-Item -Recurse $d.FullName "$Root\bin\php\$($d.Name)" }
        Copy-Item "$RealRoot\etc\php\profile.json" "$Root\etc\php\profile.json"
        Copy-Item "$RealRoot\etc\ssl\cacert.pem" "$Root\etc\ssl\cacert.pem"
        Set-Value 'Environment' 'Path' $userPath
        Set-Value 'Environment' 'COMPOSER_HOME' "$Root\data\composer"
        Set-Value 'SystemEnvironment' 'Path' 'C:\Windows\System32;C:\Windows'
        [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$KeyBase\Run").Close()
        foreach ($b in $Builds) { Invoke-Wb @('php', 'apply-profile', $b, '--apply') }
        Invoke-Wb @('php', 'use', $Builds[-1])
        Write-Output 'Done.'
    }
    'Scenario' {
        $a, $b = $Builds[0], $Builds[1]
        $steps = @(
            @('php', 'override', 'set', $a, 'memory_limit', '512M', '--apply'),
            @('php', 'override', 'set', $b, 'max_input_vars', '9000', '--apply'),
            @('php', 'override', 'ext', $b, 'on', 'sockets', '--apply'),
            @('php', 'profile', 'set', 'memory_limit', '1024M', '--all', '--apply'),
            @('php', 'apply-profile', $b, '--apply')
        )
        Write-Output "Root: $Root"
        foreach ($s in $steps) { Write-Output "  wb $($s -join ' ')" }
        Write-Output '  then: memory_limit, max_input_vars and extension=sockets of each php.ini, php -m'
        if (-not $Apply) { Write-Output 'Simulation: nothing was run. Run again with -Apply.'; return }
        foreach ($s in $steps) { Invoke-Wb $s; Write-Output '' }
        foreach ($m in $Builds) {
            $d = Get-ChildItem "$Root\bin\php" -Directory | Where-Object { $_.Name -like "php-$m.*" } | Select-Object -First 1
            Write-Output "== $($d.Name)"
            Select-String -Path "$($d.FullName)\php.ini" -Pattern '^(memory_limit|max_input_vars) =|^extension=sockets' |
                ForEach-Object { Write-Output "  $($_.Line)" }
            $out = & "$($d.FullName)\php.exe" -m 2>&1 | Out-String
            $warn = ($out -split "`n" | Where-Object { $_ -match 'Warning|Startup|Deprecated|Notice' })
            Write-Output ("  php -m: {0}" -f ($(if ($warn) { $warn -join ' | ' } else { 'no startup warnings' })))
        }
    }
    'Launch' {
        $exePath = (Resolve-Path $Exe).Path
        if (Get-Process Workbench -ErrorAction SilentlyContinue) {
            throw 'Workbench.exe is running: quit it from the tray first (a second copy only focuses the first).'
        }
        $cmd = "`"$exePath`" $(Get-AppArgs)"
        Write-Output $cmd
        $r = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = $cmd; CurrentDirectory = (Split-Path $exePath) }
        if ($r.ReturnValue -ne 0) { throw "Win32_Process.Create returned $($r.ReturnValue)" }
        Start-Sleep -Seconds 2
        # A second copy with the same flags opens the window of the first.
        Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = $cmd; CurrentDirectory = (Split-Path $exePath) } | Out-Null
    }
    'Wb' {
        $wbPath = (Resolve-Path $WbExe).Path
        & $wbPath --root $Root @WbArgs
        exit $LASTEXITCODE
    }
    'Cleanup' {
        Write-Output "Send $Root to the Recycle Bin (the junction is removed first, as a link) and remove HKCU\$KeyBase."
        if (-not $Apply) { Write-Output 'Simulation: nothing was removed. Run again with -Apply.'; return }
        if (-not $Root.StartsWith((Join-Path $Temp 'workbench-tests'))) { throw "Unexpected folder: $Root" }
        $link = "$Root\bin\php\current"
        if (Test-Path $link) { [System.IO.Directory]::Delete($link) }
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
