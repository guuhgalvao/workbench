<#
.SYNOPSIS
  Fake Workbench root for the phase 19 tests (Yarn, Bun and Deno, the default
  package manager and the projects), with real downloads (the npm registry,
  and the GitHub releases of Bun and Deno), without touching C:\workbench\bin,
  the real environment, the real .gitconfig, the real .npmrc or the real Yarn.

.DESCRIPTION
  Setup creates %TEMP%\workbench-tests\phase19 with:
    - bin\wb (wb.exe and Workbench.exe copied), a copy of the newest real Node
      (Yarn 2+ needs 18.12 or newer) with its current junction, tmp, data,
      www and apps;
    - home\: the fake user profile (an empty .npmrc, no tokens). Every wb of
      the scenario gets --home <root>\home and the Yarn of the scenario runs
      with HOME, USERPROFILE and npm_config_userconfig pointing there;
    - one project of each kind in apps\ (see below);
    - fake registry keys HKCU\Software\WorkbenchTest\phase19\{Environment,
      SystemEnvironment,Run}.

  Scenario runs the acceptance criteria of phase 19 with wb.exe (REAL
  downloads: Yarn 1.22.22, 3.8.7 and 4.19.0 from registry.npmjs.org, about
  6 MB; Bun and Deno, about 40 MB each):
    1. Yarn: available, install of the three lines (the integrity SHA-512 is
       checked), list, use, update --keep-old, remove, a wrong version refused.
    2. Yarn per project: wb yarn which and the launcher in each project of
       apps\ (yarnPath, packageManager, a missing version, another manager,
       nothing); self-update refused; no file of any project changes (the
       hash before and after).
    3. Bun and Deno: install, use, bun --version, bunx --version, deno
       --version, the user variables only after the install, and a changed
       exe reported by the doctor as modified.
    4. The default package manager: wb node manager (auto, yarn, bun), wb
       project list, the pending items, wb new (simulated) with --manager,
       and the doctor.
    5. integrate and disconnect against the fake keys.

  Launch starts Workbench.exe against the root, the keys and the fake home
  (quit the tray Workbench first: a second copy only focuses the first).
  Wb runs wb.exe against the root, the keys and the fake home.
  Cleanup sends the root to the Recycle Bin and removes the fake keys.

  Without -Apply, Setup, Scenario and Cleanup only print what they would do.
  Run Setup and Launch from your own PowerShell: keys written from a shell
  started by the Claude desktop app are not visible to the Workbench of the
  desktop session (phase 4 report, 4.7).

  The projects (apps\):
    y1-classic     package.json + yarn.lock (v1)
    y4-pm          packageManager yarn@4.19.0 + yarn.lock (Berry)
    y3-path        .yarnrc.yml with yarnPath + .yarn\releases\yarn-3.8.7.cjs
    y2-missing     packageManager yarn@2.4.3 (no 2.x installed)
    pnpm-pm        packageManager pnpm@11.0.0 (Yarn refuses)
    bun-app        package.json + bun.lock
    deno-app       deno.json with a dev task
    plain          package.json, no lockfile
    two-locks      yarn.lock + package-lock.json (Yarn wins, with a pending item)

.EXAMPLE
  .\fake-root.ps1 -Action Setup -Apply
  .\fake-root.ps1 -Action Scenario -Apply
  .\fake-root.ps1 -Action Launch
  .\fake-root.ps1 -Action Wb -WbArgs yarn,list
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
$Root = Join-Path $Temp 'workbench-tests\phase19'
$Home19 = Join-Path $Root 'home'
$KeyBase = 'Software\WorkbenchTest\phase19'
$Real = 'C:\workbench'
$Utf8 = New-Object System.Text.UTF8Encoding $false
$Yarns = @('1.22.22', '3.8.7', '4.19.0')

function Get-KeyArgs {
    @('--root', $Root, '--home', $Home19, '--user-env-key', "HKCU\$KeyBase\Environment", '--system-env-key', "HKCU\$KeyBase\SystemEnvironment", '--run-key', "HKCU\$KeyBase\Run")
}

function Set-Value([string]$Sub, [string]$Name, [string]$Value, [string]$Kind = 'String') {
    $k = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$KeyBase\$Sub")
    try { $k.SetValue($Name, $Value, [Microsoft.Win32.RegistryValueKind]$Kind) }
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
    $script:LastOutput = $out
}

function Show([string]$Label, [scriptblock]$Block) {
    $out = (Invoke-NativeText $Block | Out-String).Trim()
    Write-Output ("  {0,-34} {1}" -f $Label, ($out -replace "`r?`n", ' | '))
}

# The environment a Yarn of the scenario runs in: the fake home, no tokens.
function Use-FakeEnvironment([scriptblock]$Block) {
    $names = 'HOME', 'USERPROFILE', 'npm_config_userconfig', 'Path'
    $saved = @{}
    foreach ($n in $names) { $saved[$n] = [Environment]::GetEnvironmentVariable($n, 'Process') }
    try {
        $env:HOME = $Home19
        $env:USERPROFILE = $Home19
        $env:npm_config_userconfig = "$Home19\.npmrc"
        $env:Path = "$Root\bin\wb;$Root\bin\yarn;$Root\bin\node\current;$Root\bin\bun\current;$Root\bin\deno\current;C:\Windows\System32;C:\Windows"
        & $Block
    } finally {
        foreach ($n in $names) { [Environment]::SetEnvironmentVariable($n, $saved[$n], 'Process') }
    }
}

function Get-ProjectHashes {
    $h = [ordered]@{}
    foreach ($f in @(Get-ChildItem -LiteralPath "$Root\apps" -Recurse -File -Force | Sort-Object FullName)) {
        $h[$f.FullName.Substring($Root.Length)] = (Get-FileHash -LiteralPath $f.FullName -Algorithm SHA256).Hash
    }
    $h
}

function Remove-Junctions {
    if (-not (Test-Path -LiteralPath "$Root\bin")) { return }
    foreach ($d in @(Get-ChildItem -LiteralPath "$Root\bin" -Force)) {
        if ($d.LinkType) { [System.IO.Directory]::Delete($d.FullName); continue }
        if (-not $d.PSIsContainer) { continue }
        foreach ($i in @(Get-ChildItem -LiteralPath $d.FullName -Force)) {
            if ($i.LinkType) { [System.IO.Directory]::Delete($i.FullName) }
        }
    }
}

function New-Projects {
    $pj = { param($extra) "{`n  `"name`": `"fake`",`n  `"version`": `"1.0.0`",`n  `"scripts`": { `"dev`": `"node -e \`"console.log('dev')\`"`" }$extra`n}`n" }
    Write-Text "$Root\apps\y1-classic\package.json" (& $pj '')
    Write-Text "$Root\apps\y1-classic\yarn.lock" "# THIS IS AN AUTOGENERATED FILE. DO NOT EDIT THIS FILE DIRECTLY.`n# yarn lockfile v1`n`n"
    Write-Text "$Root\apps\y4-pm\package.json" (& $pj ",`n  `"packageManager`": `"yarn@4.19.0`"")
    Write-Text "$Root\apps\y4-pm\yarn.lock" "# This file is generated by running `"yarn install`" inside your project.`n`n__metadata:`n  version: 8`n`n"
    Write-Text "$Root\apps\y4-pm\.yarnrc.yml" "nodeLinker: node-modules`n"
    Write-Text "$Root\apps\y3-path\package.json" (& $pj '')
    Write-Text "$Root\apps\y3-path\yarn.lock" "__metadata:`n  version: 6`n`n"
    Write-Text "$Root\apps\y3-path\.yarnrc.yml" "yarnPath: .yarn/releases/yarn-3.8.7.cjs`nnodeLinker: node-modules`n"
    Write-Text "$Root\apps\y3-path\.yarn\releases\yarn-3.8.7.cjs" "console.log('3.8.7 (the yarnPath of the project)');`n"
    Write-Text "$Root\apps\y2-missing\package.json" (& $pj ",`n  `"packageManager`": `"yarn@2.4.3`"")
    Write-Text "$Root\apps\y2-missing\yarn.lock" "__metadata:`n  version: 4`n`n"
    Write-Text "$Root\apps\pnpm-pm\package.json" (& $pj ",`n  `"packageManager`": `"pnpm@11.0.0`"")
    Write-Text "$Root\apps\pnpm-pm\pnpm-lock.yaml" "lockfileVersion: '9.0'`n"
    Write-Text "$Root\apps\bun-app\package.json" (& $pj '')
    Write-Text "$Root\apps\bun-app\bun.lock" "{`n  `"lockfileVersion`": 1,`n  `"workspaces`": {}`n}`n"
    Write-Text "$Root\apps\deno-app\deno.json" "{`n  `"tasks`": { `"dev`": `"deno run main.ts`" }`n}`n"
    Write-Text "$Root\apps\deno-app\main.ts" "console.log('hello');`n"
    Write-Text "$Root\apps\plain\package.json" (& $pj '')
    Write-Text "$Root\apps\two-locks\package.json" (& $pj '')
    Write-Text "$Root\apps\two-locks\yarn.lock" "# yarn lockfile v1`n`n"
    Write-Text "$Root\apps\two-locks\package-lock.json" "{ `"lockfileVersion`": 3 }`n"
}

switch ($Action) {
    'Setup' {
        $userPath = @("$Root\bin\wb", 'C:\Users\fake\bin') -join ';'
        # The Yarn MSI of the system comes first here on purpose (the doctor says so).
        $systemPath = 'C:\Windows\System32;C:\Windows;C:\Program Files (x86)\Yarn\bin'
        Write-Output "Folder: $Root"
        Write-Output '  bin\wb (wb.exe, Workbench.exe), a copy of the newest real Node with its current junction, tmp, data, www, apps (9 projects)'
        Write-Output "  home\.npmrc (empty: no token), the Yarn of the scenario never sees the real one"
        Write-Output "Keys: HKCU\$KeyBase"
        Write-Output "  Environment\Path       = $userPath"
        Write-Output "  SystemEnvironment\Path = $systemPath"
        if (-not $Apply) { Write-Output 'Simulation: nothing was written. Run again with -Apply.'; return }
        if (Test-Path $Root) { throw "$Root already exists: run Cleanup first." }
        New-Item -ItemType Directory -Force "$Root\bin\wb", "$Root\bin\node", "$Root\tmp", "$Root\data", "$Root\www", "$Root\apps", $Home19 | Out-Null
        Copy-Item (Resolve-Path $WbExe).Path "$Root\bin\wb\wb.exe"
        Copy-Item (Resolve-Path $Exe).Path "$Root\bin\wb\Workbench.exe"
        # The newest real Node (a folder with a node.exe), copied: a junction is not a version.
        $node = Get-ChildItem "$Real\bin\node" -Directory -Filter 'node-v*' |
            Where-Object { $_.Name -match '^node-v(\d+)\.' -and [int]$Matches[1] -ge 20 } |
            Sort-Object { [version]($_.Name -replace '^node-v|-win-x64$', '') } -Descending | Select-Object -First 1
        if (-not $node) { throw 'No Node 20 or newer in bin\node.' }
        Write-Output "  copying $($node.FullName)"
        $null = robocopy $node.FullName "$Root\bin\node\$($node.Name)" /E /COPY:DT /R:1 /W:1 /NFL /NDL /NJH /NJS /NP
        if ($LASTEXITCODE -ge 8) { throw "robocopy of $($node.FullName) failed ($LASTEXITCODE)" }
        New-Item -ItemType Junction -Path "$Root\bin\node\current" -Target "$Root\bin\node\$($node.Name)" | Out-Null
        Write-Text "$Home19\.npmrc" ''
        Write-Text "$Root\data\settings.json" "{`n  `"schemaVersion`": 1,`n  `"accent`": `"brand`"`n}`n"
        New-Projects
        Set-Value 'Environment' 'Path' $userPath 'ExpandString'
        Set-Value 'SystemEnvironment' 'Path' $systemPath 'ExpandString'
        [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$KeyBase\Run").Close()
        Write-Output 'Done.'
    }
    'Scenario' {
        Write-Output "Root: $Root (real downloads: Yarn $($Yarns -join ', ') from registry.npmjs.org; Bun and Deno from github.com, about 40 MB each)"
        Write-Output '  1. Yarn: available, install, list, use, update, remove, a wrong version'
        Write-Output '  2. Yarn per project: which and the launcher in each project, self-update refused, no file changes'
        Write-Output '  3. Bun and Deno: install, use, --version, bunx, the variables, modified'
        Write-Output '  4. The default manager, the projects and the doctor'
        Write-Output '  5. integrate and disconnect against the fake keys'
        if (-not $Apply) { Write-Output 'Simulation: nothing was run. Run again with -Apply.'; return }
        if (-not (Test-Path $Root)) { throw "$Root does not exist: run Setup first." }

        Write-Output "`n== 1. Yarn (the integrity SHA-512 of the registry is checked)"
        Invoke-Wb @('yarn', 'available')
        Invoke-Wb @('yarn', 'available', '--all')
        foreach ($v in $Yarns) {
            if (-not (Test-Path "$Root\bin\yarn\yarn-$v")) { Invoke-Wb @('yarn', 'install', $v, '--apply') }
        }
        Invoke-Wb @('yarn', 'list')
        Invoke-Wb @('yarn', 'use', '1.22.22')
        Invoke-Wb @('yarn', 'current')
        Invoke-Wb @('yarn', 'install', '9.9.9', '--apply') -AllowFail

        Write-Output "`n== 2. Yarn per project (the launchers choose the Yarn of each folder, nothing is written in the projects)"
        $before = Get-ProjectHashes
        foreach ($p in 'y1-classic', 'y4-pm', 'y3-path', 'y2-missing', 'pnpm-pm', 'plain', 'two-locks') {
            Invoke-Wb @('yarn', 'which', "$Root\apps\$p") -AllowFail
        }
        Use-FakeEnvironment {
            Invoke-Wb @('integrate', '--apply') -AllowFail
            foreach ($p in 'y1-classic', 'y4-pm', 'y3-path', 'y2-missing', 'pnpm-pm', 'plain') {
                Push-Location "$Root\apps\$p"
                try { Show "yarn --version in $p" { yarn --version } } finally { Pop-Location }
            }
            Push-Location "$Root\apps\y1-classic"
            try {
                Show 'yarn self-update (refused)' { yarn self-update }
                Show 'yarn selfupdate (refused)' { yarn selfupdate }
                Show 'yarn global dir (data\yarn\global)' { yarn global dir --no-default-rc }
                Show 'yarn cache dir (data\yarn\cache)' { yarn cache dir --no-default-rc }
            } finally { Pop-Location }
            Push-Location "$Root\apps\y4-pm"
            try { Show 'yarn config get globalFolder (berry)' { yarn config get globalFolder } } finally { Pop-Location }
        }
        $after = Get-ProjectHashes
        $changed = @($before.Keys | Where-Object { $before[$_] -ne $after[$_] })
        $added = @($after.Keys | Where-Object { -not $before.Contains($_) })
        Write-Output ("  files changed in the projects: {0}; added: {1}" -f $changed.Count, $added.Count)
        if ($changed.Count -or $added.Count) { Write-Output "  CHANGED: $($changed -join ', ') ADDED: $($added -join ', ')" }
        Invoke-Wb @('yarn', 'update', '--all', '--keep-old') -AllowFail
        Invoke-Wb @('yarn', 'remove', '3.8.7', '--apply')
        Invoke-Wb @('yarn', 'list')

        Write-Output "`n== 3. Bun and Deno (the digest and the Authenticode signature are checked)"
        if (-not (Get-ChildItem "$Root\bin\bun" -Directory -Filter 'bun-*' -ErrorAction SilentlyContinue)) { Invoke-Wb @('bun', 'install', 'latest', '--apply') }
        if (-not (Get-ChildItem "$Root\bin\deno" -Directory -Filter 'deno-*' -ErrorAction SilentlyContinue)) { Invoke-Wb @('deno', 'install', 'latest', '--apply') }
        Invoke-Wb @('bun', 'list')
        Invoke-Wb @('deno', 'list')
        # integrate creates the junctions of the versions that are installed.
        Invoke-Wb @('integrate', '--apply') -AllowFail
        Use-FakeEnvironment {
            Show 'bun --version' { & "$Root\bin\bun\current\bun.exe" --version }
            Show 'bunx --version' { & "$Root\bin\bun\current\bunx.exe" --version }
            Show 'deno --version' { & "$Root\bin\deno\current\deno.exe" --version }
        }
        Show 'BUN_INSTALL / DENO_DIR (after install)' {
            $k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("$KeyBase\Environment")
            try { "BUN_INSTALL=$($k.GetValue('BUN_INSTALL')) DENO_DIR=$($k.GetValue('DENO_DIR')) DENO_NO_UPDATE_CHECK=$($k.GetValue('DENO_NO_UPDATE_CHECK'))" } finally { $k.Close() }
        }
        Invoke-Wb @('node', 'manager', 'bun', '--apply')
        Invoke-Wb @('node', 'manager', 'auto', '--apply')
        # A changed exe, as `bun upgrade` would leave it (only in the fake root).
        $bunDir = (Get-ChildItem "$Root\bin\bun" -Directory -Filter 'bun-*' | Select-Object -First 1).FullName
        Write-Output '  appending a byte to the bun.exe of the fake root (what an upgrade leaves)'
        $fs = [System.IO.File]::Open("$bunDir\bun.exe", 'Append'); $fs.WriteByte(0); $fs.Close()
        Invoke-Wb @('doctor') -AllowFail
        Invoke-Wb @('bun', 'remove', ((Split-Path $bunDir -Leaf) -replace '^bun-|-win-x64$', ''), '--apply') -AllowFail

        Write-Output "`n== 4. The default package manager, the projects and the doctor"
        Invoke-Wb @('node', 'manager')
        Invoke-Wb @('node', 'manager', 'yarn', '--apply')
        Invoke-Wb @('node', 'manager')
        Invoke-Wb @('new', 'next', 'try-next', '--manager', 'yarn')
        Invoke-Wb @('new', 'vite', 'try-vite', '--manager', 'npm', '--template', 'react-ts')
        Invoke-Wb @('node', 'manager', 'auto', '--apply')
        Invoke-Wb @('project', 'list')
        Invoke-Wb @('clean', 'scan', '--category', 'yarn', '--category', 'bun', '--category', 'deno') -AllowFail
        Invoke-Wb @('doctor') -AllowFail

        Write-Output "`n== 5. disconnect"
        Invoke-Wb @('disconnect', '--apply') -AllowFail
        Show 'Path after disconnect' { [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("$KeyBase\Environment").GetValue('Path') }
    }
    'Launch' {
        $exePath = "$Root\bin\wb\Workbench.exe"
        if (Get-Process Workbench -ErrorAction SilentlyContinue) {
            throw 'Workbench.exe is running: quit it from the tray first (a second copy only focuses the first).'
        }
        $cmd = "`"$exePath`" --root `"$Root`" --home `"$Home19`" --user-env-key HKCU\$KeyBase\Environment --system-env-key HKCU\$KeyBase\SystemEnvironment --run-key HKCU\$KeyBase\Run"
        Write-Output $cmd
        $r = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = $cmd; CurrentDirectory = (Split-Path $exePath) }
        if ($r.ReturnValue -ne 0) { throw "Win32_Process.Create returned $($r.ReturnValue)" }
    }
    'Wb' {
        Invoke-Wb $WbArgs -AllowFail
        exit $LASTEXITCODE
    }
    'Cleanup' {
        Write-Output "Send $Root to the Recycle Bin (the junctions are removed first, as links) and remove HKCU\$KeyBase."
        if (-not $Apply) { Write-Output 'Simulation: nothing was removed. Run again with -Apply.'; return }
        if (-not $Root.StartsWith((Join-Path $Temp 'workbench-tests'))) { throw "Unexpected folder: $Root" }
        Remove-Junctions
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
