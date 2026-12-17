<#
.SYNOPSIS
  Fake Workbench root for the phase 22 tests (the conflicts, the versions per
  project and the terminal hook), without touching C:\workbench, the real
  environment, the real profile or the PowerShell profile of this PC.

.DESCRIPTION
  Setup creates %TEMP%\workbench-tests\phase22\root with:
    - bin\wb (wb.exe and Workbench.exe copied) and copies, only executed, of
      what is installed in C:\workbench: the active PHP, the active Node and
      Node 24, the active Python, JDK, SQLite, Bun and Deno (no network);
    - home\: the fake user profile, where the hook is installed;
    - tmp\conflicts.json: the fake services, processes and ports;
    - ..\outside: a sqlite3 and a php of "another program", on the fake system
      PATH, and a fake Chocolatey;
    - the projects (see below);
    - fake registry keys HKCU\Software\WorkbenchTest\phase22\{Environment,
      SystemEnvironment,Run}.

  Scenario runs wb.exe against it: integrate, conflicts, project versions and
  pin, the which commands, the hook (show, install, a child PowerShell with
  -NoProfile that loads only the fake profile and prints the versions in each
  project, remove). It refuses a root outside %TEMP%\workbench-tests.

  Launch starts Workbench.exe against the root, the keys and the fake home
  (quit the tray Workbench first: a second copy only focuses the first).
  Wb runs wb.exe against the root, the keys and the fake home.
  Cleanup sends %TEMP%\workbench-tests\phase22 to the Recycle Bin and removes
  the fake keys.

  Without -Apply, Setup, Scenario and Cleanup only print what they would do.
  Run Setup and Launch from your own PowerShell: keys written from a shell
  started by the Claude desktop app are not visible to the Workbench of the
  desktop session (phase 4 report, 4.7).

  The projects (the versions are the ones copied):
    www\loja      a Laravel site: require.php, and the site keeps the PHP
    apps\web      .nvmrc, .java-version, .python-version, .bun-version
    apps\cli      .php-version, .dvmrc
    apps\fixo     .workbench.json (Node 24 over the .nvmrc)
    apps\falta    a version that is not installed
    apps\nada     nothing asked

.EXAMPLE
  .\fake-root.ps1 -Action Setup -Apply
  .\fake-root.ps1 -Action Scenario -Apply
  .\fake-root.ps1 -Action Launch
  .\fake-root.ps1 -Action Wb -WbArgs shell,env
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
    # The real root the versions are copied from (only read).
    [string]$RealRoot = 'C:\workbench',
    [switch]$Apply
)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'

if (-not $Exe) { $Exe = Join-Path $PSScriptRoot '..\..\target\release\Workbench.exe' }
if (-not $WbExe) { $WbExe = Join-Path $PSScriptRoot '..\..\target\release\wb.exe' }

# Long form of %TEMP%: junction targets are stored long, and the core
# compares paths as text.
$Temp = (Get-Item -LiteralPath $env:TEMP).FullName
$Base = Join-Path $Temp 'workbench-tests\phase22'
$Root = Join-Path $Base 'root'
$Home22 = Join-Path $Root 'home'
$Outside = Join-Path $Base 'outside'
$KeyBase = 'Software\WorkbenchTest\phase22'
$Utf8 = New-Object System.Text.UTF8Encoding $false

function Get-KeyArgs {
    @('--root', $Root, '--home', $Home22, '--user-env-key', "HKCU\$KeyBase\Environment", '--system-env-key', "HKCU\$KeyBase\SystemEnvironment", '--run-key', "HKCU\$KeyBase\Run", '--trash-dir', "$Root\trash")
}

function Set-Value([string]$Sub, [string]$Name, [string]$Value) {
    $k = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$KeyBase\$Sub")
    try { $k.SetValue($Name, $Value, [Microsoft.Win32.RegistryValueKind]::ExpandString) }
    finally { $k.Close() }
}

function Get-Value([string]$Sub, [string]$Name) {
    $k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("$KeyBase\$Sub")
    try { "$($k.GetValue($Name, '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames))" }
    finally { $k.Close() }
}

function Write-Text([string]$Path, [string]$Text) {
    $dir = Split-Path $Path
    if (-not (Test-Path -LiteralPath $dir)) { New-Item -ItemType Directory -Force $dir | Out-Null }
    [System.IO.File]::WriteAllText($Path, $Text, $Utf8)
}

# Windows PowerShell 5.1 with $ErrorActionPreference = 'Stop' would stop the
# script on a redirected stderr line of a native program.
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
    $out = Invoke-NativeText { & $wbPath @keyArgs @WbArguments }
    $code = $LASTEXITCODE
    $out | ForEach-Object { Write-Output "  $_" }
    if ($code -ne 0 -and -not $AllowFail) { throw "wb exited with $code" }
}

# The version folders to copy: the target of `current` of each tool, and the
# Node 24 when another one is active.
function Get-Versions {
    $list = @()
    foreach ($tool in 'php', 'node', 'python', 'java', 'sqlite', 'bun', 'deno') {
        $link = Get-Item -LiteralPath "$RealRoot\bin\$tool\current" -Force -ErrorAction SilentlyContinue
        if ($link -and $link.LinkType) {
            $list += [pscustomobject]@{ Tool = $tool; Dir = @($link.Target)[0] }
        }
    }
    $node24 = Get-ChildItem -LiteralPath "$RealRoot\bin\node" -Directory -Filter 'node-v24.*' -ErrorAction SilentlyContinue | Select-Object -Last 1
    if ($node24 -and -not ($list | Where-Object { $_.Dir -eq $node24.FullName })) {
        $list += [pscustomobject]@{ Tool = 'node'; Dir = $node24.FullName }
    }
    $list
}

# `22.14.0` of `...\node-v22.14.0-win-x64`.
function Get-VersionOf([string]$Dir) {
    ([regex]'\d+\.\d+(\.\d+)*').Match((Split-Path $Dir -Leaf)).Value
}

function Get-Installed([string]$Tool) {
    Get-ChildItem -LiteralPath "$Root\bin\$Tool" -Directory -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -match '\d' -and -not $_.LinkType -and $_.Name -notmatch '^\d' } |
        ForEach-Object { Get-VersionOf $_.FullName }
}

function Get-Line([string]$Version, [int]$Parts) {
    ($Version -split '\.' | Select-Object -First $Parts) -join '.'
}

function New-Projects {
    $php = Get-Line @(Get-Installed 'php')[0] 2
    # The newest Node is made the active one: the projects ask for another.
    $nodes = @(Get-Installed 'node')
    $node = Get-Line $nodes[0] 1
    Write-Text "$Root\www\loja\artisan" "<?php`n"
    Write-Text "$Root\www\loja\composer.json" "{ `"require`": { `"php`": `"^$php`", `"laravel/framework`": `"^12.0`" } }`n"
    Write-Text "$Root\www\loja\public\index.php" "<?php`n"
    Write-Text "$Root\apps\web\package.json" "{ `"name`": `"web`" }`n"
    Write-Text "$Root\apps\web\.nvmrc" "$node`n"
    foreach ($pair in @(@('java', '.java-version', 1), @('python', '.python-version', 2), @('bun', '.bun-version', 2))) {
        $v = @(Get-Installed $pair[0])
        if ($v.Count) { Write-Text "$Root\apps\web\$($pair[1])" "$(Get-Line $v[0] $pair[2])`n" }
    }
    Write-Text "$Root\apps\cli\.php-version" "$php`n"
    $deno = @(Get-Installed 'deno')
    if ($deno.Count) { Write-Text "$Root\apps\cli\.dvmrc" "$(Get-Line $deno[0] 2)`n" }
    Write-Text "$Root\apps\fixo\.nvmrc" "$(Get-Line $nodes[-1] 1)`n"
    Write-Text "$Root\apps\fixo\.workbench.json" "{`n  `"node`": `"24`"`n}`n"
    Write-Text "$Root\apps\falta\.nvmrc" "18`n"
    Write-Text "$Root\apps\nada\readme.txt" "nothing asked`n"
}

switch ($Action) {
    'Setup' {
        $versions = @(Get-Versions)
        Write-Output "Folder: $Root"
        Write-Output "  bin\wb (wb.exe, Workbench.exe), etc\php\profile.json, tmp, data, www, apps, home"
        $versions | ForEach-Object { Write-Output "  bin\$($_.Tool) <- a copy of $($_.Dir)" }
        Write-Output "  $Outside (a sqlite3 and a php of another program, a fake Chocolatey)"
        Write-Output "Keys: HKCU\$KeyBase"
        if (-not $Apply) { Write-Output 'Simulation: nothing was written. Run again with -Apply.'; return }
        if (Test-Path $Base) { throw "$Base already exists: run Cleanup first." }
        New-Item -ItemType Directory -Force "$Root\bin\wb", "$Root\etc\php", "$Root\tmp", "$Root\data", "$Root\www", "$Root\apps", $Home22 | Out-Null
        Copy-Item (Resolve-Path $WbExe).Path "$Root\bin\wb\wb.exe"
        Copy-Item (Resolve-Path $Exe).Path "$Root\bin\wb\Workbench.exe"
        foreach ($v in $versions) {
            $to = Join-Path "$Root\bin\$($v.Tool)" (Split-Path $v.Dir -Leaf)
            Write-Output "  copying $($v.Dir)"
            New-Item -ItemType Directory -Force $to | Out-Null
            Get-ChildItem -LiteralPath $v.Dir -Force | Copy-Item -Destination $to -Recurse -Exclude '*.pdb'
        }
        Copy-Item (Join-Path $PSScriptRoot '..\..\docs\spec\profile.json') "$Root\etc\php\profile.json"
        Write-Text "$Root\data\settings.json" "{`n  `"schemaVersion`": 1`n}`n"
        Write-Text "$Outside\platform-tools\sqlite3.cmd" "@echo off`r`necho sqlite3 of another program`r`n"
        Write-Text "$Outside\php\php.cmd" "@echo off`r`necho php of another program`r`n"
        Write-Text "$Outside\chocolatey\bin\node.cmd" "@echo off`r`necho node of Chocolatey`r`n"
        $json = @{
            services  = @(@{ name = 'W3SVC'; display = 'World Wide Web Publishing Service'; running = $false; automatic = $true })
            processes = @(@{ pid = 4242; exe = 'C:\laragon\laragon.exe' })
        } | ConvertTo-Json -Depth 4
        Write-Text "$Root\tmp\conflicts.json" $json
        New-Projects
        Set-Value 'Environment' 'Path' 'C:\Users\fake\bin'
        Set-Value 'SystemEnvironment' 'Path' "$Outside\platform-tools;$Outside\php;$Outside\chocolatey\bin;C:\Windows\System32;C:\Windows"
        [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$KeyBase\Run").Close()
        Write-Output 'Done.'
    }
    'Scenario' {
        Write-Output "Root: $Root (no network)"
        if (-not $Apply) { Write-Output 'Simulation: nothing was run. Run again with -Apply.'; return }
        if (-not (Test-Path $Root)) { throw "$Root does not exist: run Setup first." }
        if (-not $Root.StartsWith((Join-Path $Temp 'workbench-tests') + '\')) { throw "Unexpected folder: $Root" }

        Write-Output "`n== 1. integrate and the conflicts"
        foreach ($tool in 'php', 'node', 'python', 'java', 'sqlite', 'bun', 'deno') {
            $v = @(Get-Installed $tool)
            if ($v.Count) { Invoke-Wb @($tool, 'use', $v[-1]) -AllowFail }
        }
        Invoke-Wb @('integrate', '--apply') -AllowFail
        Invoke-Wb @('conflicts')

        Write-Output "`n== 2. the versions of the projects"
        foreach ($p in 'loja', 'web', 'cli', 'fixo', 'falta', 'nada') {
            Invoke-Wb @('project', 'versions', $p)
        }
        Invoke-Wb @('project', 'pin', 'nada', '--node', '24')
        Invoke-Wb @('project', 'pin', 'nada', '--node', '24', '--apply')
        Invoke-Wb @('project', 'pin', 'nada', '--unset', 'node', '--apply')
        Invoke-Wb @('project', 'pin', 'loja', '--php', '8.4') -AllowFail
        Invoke-Wb @('php', 'which', "$Root\apps\cli")
        Invoke-Wb @('bun', 'which', "$Root\apps\web") -AllowFail
        Invoke-Wb @('deno', 'which', "$Root\apps\cli") -AllowFail

        Write-Output "`n== 3. the hook"
        Invoke-Wb @('shell', 'hook')
        Invoke-Wb @('shell', 'hook', 'install')
        Invoke-Wb @('shell', 'hook', 'install', '--apply')
        Invoke-Wb @('shell', 'hook')
        $profilePath = "$Home22\Documents\WindowsPowerShell\Microsoft.PowerShell_profile.ps1"
        $path = "$(Get-Value 'SystemEnvironment' 'Path');$(Get-Value 'Environment' 'Path')"
        $steps = @"
`$env:Path = '$path'
`$env:JAVA_HOME = `$null
. '$profilePath'
foreach (`$name in 'www\loja', 'apps\web', 'apps\cli', 'apps\fixo', 'apps\falta', 'apps\nada') {
    Set-Location -LiteralPath "$Root\`$name"
    `$took = (Measure-Command { `$null = prompt }).TotalMilliseconds
    Write-Output ("--- {0}  ({1:N0} ms)" -f `$name, `$took)
    `$null = prompt
    if (Get-Command node -ErrorAction Ignore) { Write-Output "node    `$(node --version)" }
    if (Get-Command php -ErrorAction Ignore) { Write-Output "php     `$((php --version | Select-Object -First 1))" }
    if (Get-Command python -ErrorAction Ignore) { Write-Output "python  `$(python --version)" }
    if (Get-Command sqlite3 -ErrorAction Ignore) { Write-Output "sqlite3 `$(sqlite3 --version)" }
    Write-Output "JAVA_HOME `$env:JAVA_HOME"
}
`$took = (Measure-Command { foreach (`$i in 1..100) { `$null = prompt } }).TotalMilliseconds / 100
Write-Output ("--- a prompt with no change of folder: {0:N2} ms" -f `$took)
"@
        # With a BOM: Windows PowerShell would misread anything but ASCII.
        [System.IO.File]::WriteAllText("$Root\tmp\steps.ps1", $steps, (New-Object System.Text.UTF8Encoding $true))
        Write-Output '> powershell -NoProfile -File tmp\steps.ps1'
        Invoke-NativeText { & powershell.exe -NoProfile -NonInteractive -File "$Root\tmp\steps.ps1" } | ForEach-Object { Write-Output "  $_" }
        Invoke-Wb @('shell', 'hook', 'remove', '--apply')
        Write-Output "  the profile after remove: $((Get-Item -LiteralPath $profilePath).Length) bytes"
    }
    'Launch' {
        $exePath = "$Root\bin\wb\Workbench.exe"
        if (Get-Process Workbench -ErrorAction SilentlyContinue) {
            throw 'Workbench.exe is running: quit it from the tray first (a second copy only focuses the first).'
        }
        $cmd = "`"$exePath`" --root `"$Root`" --home `"$Home22`" --user-env-key HKCU\$KeyBase\Environment --system-env-key HKCU\$KeyBase\SystemEnvironment --run-key HKCU\$KeyBase\Run"
        Write-Output $cmd
        $r = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = $cmd; CurrentDirectory = (Split-Path $exePath) }
        if ($r.ReturnValue -ne 0) { throw "Win32_Process.Create returned $($r.ReturnValue)" }
    }
    'Wb' {
        Invoke-Wb $WbArgs -AllowFail
        exit $LASTEXITCODE
    }
    'Cleanup' {
        Write-Output "Send $Base to the Recycle Bin (the junctions are removed first, as links) and remove HKCU\$KeyBase."
        if (-not $Apply) { Write-Output 'Simulation: nothing was removed. Run again with -Apply.'; return }
        if (-not $Base.StartsWith((Join-Path $Temp 'workbench-tests') + '\')) { throw "Unexpected folder: $Base" }
        if (Test-Path -LiteralPath "$Root\bin") {
            foreach ($d in @(Get-ChildItem -LiteralPath "$Root\bin" -Force -Directory)) {
                foreach ($i in @(Get-ChildItem -LiteralPath $d.FullName -Force)) {
                    if ($i.LinkType) { [System.IO.Directory]::Delete($i.FullName) }
                }
            }
        }
        if (Test-Path $Base) {
            Add-Type -AssemblyName Microsoft.VisualBasic
            [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory($Base, 'OnlyErrorDialogs', 'SendToRecycleBin')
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
