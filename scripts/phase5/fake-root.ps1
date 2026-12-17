<#
.SYNOPSIS
  Fake Workbench root for the phase 5 tests (install, update, remove, apply
  profile) with real downloads, without touching C:\workbench\bin\php.

.DESCRIPTION
  Setup creates %TEMP%\workbench-tests\phase5 with:
    - etc\php\profile.json and etc\ssl\cacert.pem (copies from C:\workbench);
    - tmp, data and an empty bin\php (versions are installed by the tests);
    - fake registry keys HKCU\Software\WorkbenchTest\phase5\{Environment,
      SystemEnvironment,Run}, so the app started by Launch never writes the
      real user environment (the PATH has the fake root entries).
  Launch starts Workbench.exe against that root and those keys (quit the tray
  Workbench first: a second copy only focuses the first).
  Wb runs wb.exe against the root (the arguments after -WbArgs).
  Cleanup sends the root to the Recycle Bin and removes the fake keys.

  Without -Apply, Setup and Cleanup only print what they would do. Nothing in
  C:\workbench is changed (two files are copied from it).

  Run Setup and Launch from your own PowerShell: keys written from a shell
  started by the Claude desktop app were not visible to the Workbench of the
  desktop session (phase 4 report, 4.7).

.EXAMPLE
  .\fake-root.ps1 -Action Setup -Apply
  .\fake-root.ps1 -Action Wb -WbArgs php,install,8.3.35,--apply
  .\fake-root.ps1 -Action Launch
  .\fake-root.ps1 -Action Cleanup -Apply
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidateSet('Setup', 'Launch', 'Wb', 'Cleanup')]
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

# In Windows PowerShell 5.1, $PSScriptRoot is empty in parameter defaults.
if (-not $Exe) { $Exe = Join-Path $PSScriptRoot '..\..\target\release\Workbench.exe' }
if (-not $WbExe) { $WbExe = Join-Path $PSScriptRoot '..\..\target\release\wb.exe' }

# Long form of %TEMP% (it may come as C:\Users\ABCDEF~1\...): junction targets
# are stored long, and the core compares paths as text.
$Temp = (Get-Item -LiteralPath $env:TEMP).FullName
$Root = Join-Path $Temp 'workbench-tests\phase5'
$KeyBase = 'Software\WorkbenchTest\phase5'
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

switch ($Action) {
    'Setup' {
        $userPath = @(
            "$Root\bin\php\current",
            "$Root\bin\composer",
            "$Root\data\composer\vendor\bin",
            "$Root\bin\wb",
            'C:\Users\fake\bin'
        ) -join ';'
        Write-Output "Folder: $Root"
        Write-Output "  copy $RealRoot\etc\php\profile.json"
        Write-Output "  copy $RealRoot\etc\ssl\cacert.pem"
        Write-Output '  create bin\php (empty), tmp, data'
        Write-Output "Keys: HKCU\$KeyBase"
        Write-Output "  Environment\Path          = $userPath"
        Write-Output "  Environment\COMPOSER_HOME = $Root\data\composer"
        Write-Output '  SystemEnvironment\Path    = C:\Windows\System32;C:\Windows'
        Write-Output '  Run                       = (empty)'
        if (-not $Apply) { Write-Output 'Simulation: nothing was written. Run again with -Apply.'; return }
        if (Test-Path $Root) { throw "$Root already exists: run Cleanup first." }
        New-Item -ItemType Directory -Force "$Root\bin\php", "$Root\etc\php", "$Root\etc\ssl", "$Root\data\composer", "$Root\bin\composer", "$Root\bin\wb", "$Root\tmp" | Out-Null
        Copy-Item "$RealRoot\etc\php\profile.json" "$Root\etc\php\profile.json"
        Copy-Item "$RealRoot\etc\ssl\cacert.pem" "$Root\etc\ssl\cacert.pem"
        Set-Value 'Environment' 'Path' $userPath
        Set-Value 'Environment' 'COMPOSER_HOME' "$Root\data\composer"
        Set-Value 'SystemEnvironment' 'Path' 'C:\Windows\System32;C:\Windows'
        [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$KeyBase\Run").Close()
        Write-Output 'Done.'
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
