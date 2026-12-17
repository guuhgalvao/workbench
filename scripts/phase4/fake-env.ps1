<#
.SYNOPSIS
  Fake environment for the phase 4 acceptance test of the diagnostics screen.

.DESCRIPTION
  Creates (Setup), starts the app against (Launch) or removes (Cleanup) a fake
  Workbench root and fake registry keys. Nothing outside these two places is
  touched:
    - folder: %TEMP%\workbench-tests\phase4 (a copy of one real PHP build, the
      profile and the bin\php\current junction);
    - keys:   HKCU\Software\WorkbenchTest\phase4\{Environment,SystemEnvironment,Run}.
  The fake user PATH has every Workbench entry except bin\php\current, so the
  diagnostics screen shows "bin\php\current nÃ£o estÃ¡ no PATH do usuÃ¡rio".

  Without -Apply, Setup and Cleanup only print what they would do. The real
  bin\php is only read (the build is copied, never moved).

  Run it from your own PowerShell. Keys written from a shell started by the
  Claude desktop app were not visible to the Workbench started in the desktop
  session (seen on 16/11/2026), while HKCU\Environment was.

.EXAMPLE
  .\fake-env.ps1 -Action Setup -Apply
  .\fake-env.ps1 -Action Launch          # quit the tray Workbench first
  .\fake-env.ps1 -Action Show            # the fake user PATH
  .\fake-env.ps1 -Action Cleanup -Apply
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidateSet('Setup', 'Launch', 'Show', 'Cleanup')]
    [string]$Action,
    [string]$Build = 'php-8.4.27-1-nts-Win32-vs17-x64',
    # Default: target\release\Workbench.exe of this repository.
    [string]$Exe = '',
    [switch]$Apply
)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'

# In Windows PowerShell 5.1, $PSScriptRoot is empty in parameter defaults.
if (-not $Exe) { $Exe = Join-Path $PSScriptRoot '..\..\target\release\Workbench.exe' }

# Long form of %TEMP% (it may come as C:\Users\ABCDEF~1\...): junction targets are
# stored long, and the core compares paths as text.
$Temp = (Get-Item -LiteralPath $env:TEMP).FullName
$Root = Join-Path $Temp 'workbench-tests\phase4'
$KeyBase = 'Software\WorkbenchTest\phase4'
$RealRoot = 'C:\workbench'

function Get-Args {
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
            "$Root\bin\composer",
            "$Root\data\composer\vendor\bin",
            "$Root\bin\wb",
            'C:\Users\fake\bin'
        ) -join ';'
        Write-Output "Folder: $Root"
        Write-Output "  copy $RealRoot\bin\php\$Build"
        Write-Output "  copy $RealRoot\etc\php\profile.json"
        Write-Output "  junction bin\php\current -> $Build"
        Write-Output "Keys: HKCU\$KeyBase"
        Write-Output "  Environment\Path          = $userPath"
        Write-Output "  Environment\COMPOSER_HOME = $Root\data\composer"
        Write-Output '  SystemEnvironment\Path    = C:\Windows\System32;C:\Windows'
        Write-Output '  Run                       = (empty)'
        if (-not $Apply) { Write-Output 'Simulation: nothing was written. Run again with -Apply.'; return }
        if (Test-Path $Root) { throw "$Root already exists: run Cleanup first." }
        New-Item -ItemType Directory -Force "$Root\bin\php", "$Root\etc\php", "$Root\data\composer", "$Root\bin\composer", "$Root\bin\wb", "$Root\tmp" | Out-Null
        Copy-Item -Recurse "$RealRoot\bin\php\$Build" "$Root\bin\php\$Build"
        Copy-Item "$RealRoot\etc\php\profile.json" "$Root\etc\php\profile.json"
        New-Item -ItemType Junction -Path "$Root\bin\php\current" -Target "$Root\bin\php\$Build" | Out-Null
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
        $cmd = "`"$exePath`" $(Get-Args)"
        Write-Output $cmd
        # Started through WMI, so it lives in the desktop session and not as a
        # child of this shell.
        $r = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = $cmd; CurrentDirectory = (Split-Path $exePath) }
        if ($r.ReturnValue -ne 0) { throw "Win32_Process.Create returned $($r.ReturnValue)" }
        Start-Sleep -Seconds 2
        # A second copy with the same flags opens the window of the first.
        Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = $cmd; CurrentDirectory = (Split-Path $exePath) } | Out-Null
    }
    'Show' {
        $k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("$KeyBase\Environment")
        if ($null -eq $k) { throw 'The fake keys do not exist.' }
        try {
            Write-Output ('Path = ' + $k.GetValue('Path', $null, 'DoNotExpandEnvironmentNames'))
            Write-Output ('Kind = ' + $k.GetValueKind('Path'))
        }
        finally { $k.Close() }
        Get-ChildItem "$Root\data\backup" -ErrorAction SilentlyContinue | Select-Object -ExpandProperty FullName
    }
    'Cleanup' {
        Write-Output "Remove $Root (the junction first, as a link) and HKCU\$KeyBase."
        if (-not $Apply) { Write-Output 'Simulation: nothing was removed. Run again with -Apply.'; return }
        if (-not $Root.StartsWith((Join-Path $Temp 'workbench-tests'))) { throw "Unexpected folder: $Root" }
        $link = "$Root\bin\php\current"
        if (Test-Path $link) { [System.IO.Directory]::Delete($link) }
        if (Test-Path $Root) { Remove-Item -Recurse -Force $Root }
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



