<#
.SYNOPSIS
  Fake Workbench root for the phase 11 tests (the Cleanup), with the
  scenario of the acceptance criteria, without the network and without
  touching C:\workbench\www, apps, data or tmp.

.DESCRIPTION
  Setup creates %TEMP%\workbench-tests\phase11:
    - pkgs\wb-hello (an npm package, packed with npm pack) and pkgs\wb-lib
      (a Composer package): the projects install them from these local
      files; the registry is set to a closed local port, so nothing comes
      from the network;
    - apps\pnpm-app (pnpm, git, a .next the git ignores, a dist the git
      tracks, a junction inside node_modules to a folder OUTSIDE the root
      and a broken junction), apps\npm-app (npm ci), apps\yarn-app (yarn 1),
      apps\nolock-app (no lockfile), www\laravel-site (Composer, a vendor
      without composer.json beside it in public\vendor, storage caches) and
      www\tracked-vendor (a vendor tracked by git);
    - bin\node\current and bin\pnpm\current: JUNCTIONS to the active real
      versions (only run, never written: the caches and the store are the
      ones of the fake root), bin\php\current a junction to the active PHP,
      bin\composer\composer.phar a copy;
    - data\npm-cache, data\pnpm (store), data\pnpm-cache, data\composer and
      a yarn cache, all inside the fake root;
    - wb.exe and Workbench.exe (copies of target\release, or -WbExe/-Exe).

  Scenario:
    1. wb clean scan --json: the expected items, and not the others;
    2. wb clean run (simulation): nothing removed;
    3. a file of npm-app\node_modules opened by this script (no sharing),
       then wb clean run --category deps --category build --category laravel
       --apply: the outside folder intact, the locked item "NOT removed" with
       the reason, the rest removed (exit code 1: an item stayed);
    4. the file closed, each project installed again by the command shown
       (offline), then wb clean run --apply again: npm-app goes too;
    5. wb clean run --category npm --category pnpm --category composer
       --apply: npm cache clean, pnpm store prune and composer clear-cache
       run on the caches of the fake root (the real ones are measured before
       and after and must not change).

  Launch starts Workbench.exe against the root and fake keys (quit the
  Workbench of the tray first). Wb runs wb.exe against the root (-WbArgs).
  Cleanup removes the junctions as links, sends the root to the Recycle Bin
  and removes the fake keys.

  Without -Apply, Setup, Scenario and Cleanup only print what they would do.

.EXAMPLE
  .\fake-root.ps1 -Action Setup -Apply
  .\fake-root.ps1 -Action Scenario -Apply
  .\fake-root.ps1 -Action Wb -WbArgs clean,scan
  .\fake-root.ps1 -Action Launch
  .\fake-root.ps1 -Action Cleanup -Apply
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidateSet('Setup', 'Scenario', 'Launch', 'Wb', 'Cleanup')]
    [string]$Action,
    [string]$Exe = '',
    [string]$WbExe = '',
    [string[]]$WbArgs = @(),
    [switch]$Apply
)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'

if (-not $Exe) { $Exe = Join-Path $PSScriptRoot '..\..\target\release\Workbench.exe' }
if (-not $WbExe) { $WbExe = Join-Path $PSScriptRoot '..\..\target\release\wb.exe' }

$Temp = (Get-Item -LiteralPath $env:TEMP).FullName
$Root = Join-Path $Temp 'workbench-tests\phase11'
$Outside = Join-Path $Temp 'workbench-tests\phase11-outside'
$KeyBase = 'Software\WorkbenchTest\phase11'
$RealRoot = 'C:\workbench'
$Utf8 = New-Object System.Text.UTF8Encoding $false
# A closed local port: any request to a registry fails at once.
$NoRegistry = 'http://127.0.0.1:9/'

function Get-KeyArgs {
    @('--root', $Root, '--user-env-key', "HKCU\$KeyBase\Environment", '--system-env-key', "HKCU\$KeyBase\SystemEnvironment", '--run-key', "HKCU\$KeyBase\Run")
}

function Write-Text([string]$Path, [string]$Text) {
    $dir = Split-Path $Path -Parent
    if (-not (Test-Path -LiteralPath $dir)) { New-Item -ItemType Directory -Force $dir | Out-Null }
    [IO.File]::WriteAllText($Path, $Text, $Utf8)
}

function Invoke-NativeText([scriptblock]$Block) {
    $old = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        & $Block 2>&1 | ForEach-Object {
            if ($_ -is [System.Management.Automation.ErrorRecord]) { $_.Exception.Message } else { "$_" }
        }
    } finally { $ErrorActionPreference = $old }
}

# Output captured; the exit code is checked (lesson of phase 8).
function Invoke-Wb([string[]]$WbArguments, [switch]$AllowFail, [switch]$Quiet) {
    $wbPath = (Resolve-Path $WbExe).Path
    # To the host: the output of this function is only its result object.
    if (-not $Quiet) { Write-Host "> wb $($WbArguments -join ' ')" }
    $keyArgs = Get-KeyArgs
    if ($WbArguments -contains '--json') {
        # Only the standard output (the progress goes to the error output).
        $old = $ErrorActionPreference
        $ErrorActionPreference = 'Continue'
        try { $out = & $wbPath @keyArgs @WbArguments 2>$null } finally { $ErrorActionPreference = $old }
    } else {
        $out = Invoke-NativeText { & $wbPath @keyArgs @WbArguments }
    }
    $code = $LASTEXITCODE
    if ($code -ne 0 -and -not $AllowFail) { $out | ForEach-Object { "  $_" }; throw "wb exited with $code" }
    [pscustomobject]@{ Code = $code; Text = @($out) }
}

# The environment of the package managers: everything inside the fake root.
function Set-ToolEnv {
    $env:PNPM_HOME = "$Root\data\pnpm"
    $env:pnpm_config_store_dir = "$Root\data\pnpm\store"
    $env:pnpm_config_cache_dir = "$Root\data\pnpm-cache"
    $env:pnpm_config_state_dir = "$Root\data\pnpm-state"
    $env:npm_config_cache = "$Root\data\npm-cache"
    $env:npm_config_registry = $NoRegistry
    $env:npm_config_update_notifier = 'false'
    $env:npm_config_audit = 'false'
    $env:npm_config_fund = 'false'
    $env:YARN_CACHE_FOLDER = "$Root\data\yarn-cache"
    $env:COMPOSER_HOME = "$Root\data\composer"
    $env:COMPOSER_CACHE_DIR = "$Root\data\composer\cache"
    $env:COMPOSER_NO_INTERACTION = '1'
    $env:Path = "$Root\bin\node\current;$Root\bin\pnpm\current;$env:Path"
}

function Invoke-Tool([string]$Dir, [string]$File, [string[]]$Arguments) {
    Push-Location -LiteralPath $Dir
    try {
        $out = Invoke-NativeText { & $File @Arguments }
        $code = $LASTEXITCODE
    } finally { Pop-Location }
    if ($code -ne 0) { $out | Select-Object -Last 15 | ForEach-Object { "  $_" }; throw "$File $($Arguments -join ' ') exited with $code in $Dir" }
}

function Invoke-Git([string]$Dir, [string[]]$Arguments) { Invoke-Tool $Dir 'git' $Arguments }

function New-Repo([string]$Dir) {
    Invoke-Git $Dir @('init', '-q')
    Invoke-Git $Dir @('config', 'user.email', 'test@example.invalid')
    Invoke-Git $Dir @('config', 'user.name', 'test')
    Invoke-Git $Dir @('config', 'core.autocrlf', 'false')
}

function Save-Repo([string]$Dir) {
    Invoke-Git $Dir @('add', '-A')
    Invoke-Git $Dir @('commit', '-q', '-m', 'fixture')
}

function Get-RootProcesses {
    Get-Process Workbench, wb -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -and $_.Path.StartsWith($Root, [StringComparison]::OrdinalIgnoreCase) }
}

# Windows PowerShell 5.1 does not quote the arguments of Start-Process: the
# root has a space (C:\Users\<name with space>\...), so every value with a
# space is quoted here.
function ConvertTo-ArgText([string[]]$Values) {
    ($Values | ForEach-Object {
        if ($_ -match '[\s"]') { '"' + ($_ -replace '"', '\"') + '"' } else { $_ }
    }) -join ' '
}

# Size of a folder without following links (for the real caches).
function Get-Size([string]$Dir) {
    if (-not (Test-Path -LiteralPath $Dir)) { return 0 }
    $sum = 0
    $stack = New-Object System.Collections.Stack
    $stack.Push((New-Object IO.DirectoryInfo $Dir))
    while ($stack.Count) {
        $d = $stack.Pop()
        foreach ($i in $d.GetFileSystemInfos()) {
            if ($i.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
            if ($i -is [IO.DirectoryInfo]) { $stack.Push($i) } else { $sum += $i.Length }
        }
    }
    $sum
}

function Get-Target([string]$Link) {
    $i = Get-Item -LiteralPath $Link -Force
    if (-not $i.LinkType) { throw "$Link is not a junction" }
    @($i.Target)[0]
}

function Assert([bool]$Condition, [string]$What) {
    if (-not $Condition) { throw "FAILED: $What" }
    Write-Output "  ok: $What"
}

switch ($Action) {
    'Setup' {
        Write-Output "Create $Root (and $Outside, the folder a junction points to)."
        if (-not $Apply) { Write-Output 'Simulation: nothing was written. Run again with -Apply.'; return }
        if (Test-Path -LiteralPath $Root) { throw "${Root} exists: run -Action Cleanup -Apply first." }
        foreach ($t in @('node', 'pnpm', 'php')) {
            if (-not (Test-Path -LiteralPath "$RealRoot\bin\$t\current")) { throw "No $RealRoot\bin\$t\current." }
        }
        if (-not (Get-Command yarn -ErrorAction SilentlyContinue)) { throw 'yarn is not in the PATH.' }
        foreach ($d in @('bin\node', 'bin\pnpm', 'bin\php', 'bin\composer', 'bin\wb', 'data', 'tmp', 'www', 'apps', 'pkgs', 'etc\php')) {
            New-Item -ItemType Directory -Force "$Root\$d" | Out-Null
        }
        foreach ($t in @('node', 'pnpm', 'php')) {
            cmd /c mklink /J "$Root\bin\$t\current" (Get-Target "$RealRoot\bin\$t\current") | Out-Null
        }
        Copy-Item "$RealRoot\bin\composer\composer.phar" "$Root\bin\composer\"
        if (Test-Path -LiteralPath $WbExe) { Copy-Item $WbExe "$Root\bin\wb\wb.exe" }
        if (Test-Path -LiteralPath $Exe) { Copy-Item $Exe "$Root\Workbench.exe" }
        Copy-Item "$RealRoot\etc\php\profile.json" "$Root\etc\php\"
        Set-ToolEnv

        # The packages, local only.
        Write-Text "$Root\pkgs\wb-hello\package.json" '{ "name": "wb-hello", "version": "1.0.0", "main": "index.js" }'
        Write-Text "$Root\pkgs\wb-hello\index.js" "module.exports = 'hello';`n"
        Invoke-Tool "$Root\pkgs\wb-hello" 'npm.cmd' @('pack', '--pack-destination', "$Root\pkgs")
        $tgz = "file:$($Root -replace '\\','/')/pkgs/wb-hello-1.0.0.tgz"
        Write-Text "$Root\pkgs\wb-lib\composer.json" '{ "name": "wb/lib", "version": "1.0.0", "autoload": { "psr-4": { "Wb\\Lib\\": "src/" } } }'
        Write-Text "$Root\pkgs\wb-lib\src\Hello.php" "<?php`nnamespace Wb\Lib;`nclass Hello {}`n"

        # Outside the root: what a junction points to.
        New-Item -ItemType Directory -Force $Outside | Out-Null
        Write-Text "$Outside\keep.txt" 'outside'

        # pnpm: a junction to the outside and a broken one, .next ignored,
        # dist tracked.
        $p = "$Root\apps\pnpm-app"
        Write-Text "$p\package.json" "{ `"name`": `"pnpm-app`", `"version`": `"1.0.0`", `"dependencies`": { `"wb-hello`": `"$tgz`" } }"
        Write-Text "$p\.gitignore" "node_modules/`n.next/`n"
        Write-Text "$p\.next\cache\build.bin" ('x' * 4096)
        Write-Text "$p\dist\app.js" "// tracked build`n"
        Invoke-Tool $p 'pnpm.exe' @('install', '--store-dir', "$Root\data\pnpm\store")
        cmd /c mklink /J "$p\node_modules\outside-link" $Outside | Out-Null
        New-Item -ItemType Directory -Force "$Root\tmp\gone" | Out-Null
        cmd /c mklink /J "$p\node_modules\broken-link" "$Root\tmp\gone" | Out-Null
        Remove-Item -LiteralPath "$Root\tmp\gone"
        New-Repo $p; Save-Repo $p

        # npm (npm ci) and yarn.
        $n = "$Root\apps\npm-app"
        Write-Text "$n\package.json" "{ `"name`": `"npm-app`", `"version`": `"1.0.0`", `"dependencies`": { `"wb-hello`": `"$tgz`" } }"
        Invoke-Tool $n 'npm.cmd' @('install')
        $y = "$Root\apps\yarn-app"
        Write-Text "$y\package.json" "{ `"name`": `"yarn-app`", `"version`": `"1.0.0`", `"dependencies`": { `"wb-hello`": `"$tgz`" } }"
        Invoke-Tool $y 'yarn.cmd' @('install', '--non-interactive', '--no-progress')
        # No lockfile.
        $nl = "$Root\apps\nolock-app"
        Write-Text "$nl\package.json" '{ "name": "nolock-app", "version": "1.0.0" }'
        Write-Text "$nl\node_modules\loose\index.js" "module.exports = 1;`n"

        # Composer: a Laravel-like site and a tracked vendor.
        $php = "$Root\bin\php\current\php.exe"
        $phar = "$Root\bin\composer\composer.phar"
        $libUrl = ($Root -replace '\\', '/') + '/pkgs/wb-lib'
        $composerJson = "{ `"name`": `"test/site`", `"require`": { `"wb/lib`": `"1.0.0`" }, `"repositories`": [ { `"type`": `"path`", `"url`": `"$libUrl`", `"options`": { `"symlink`": false } }, { `"packagist.org`": false } ] }"
        $c = "$Root\www\laravel-site"
        Write-Text "$c\composer.json" $composerJson
        Write-Text "$c\artisan" "<?php`n"
        Write-Text "$c\public\index.php" "<?php echo 'site';`n"
        Write-Text "$c\public\vendor\theme\theme.css" "body{}`n"
        Write-Text "$c\.gitignore" "/vendor`n"
        Write-Text "$c\storage\framework\views\.gitignore" "*`n!.gitignore`n"
        Write-Text "$c\storage\framework\views\0123abcd.php" "<?php // compiled`n"
        Write-Text "$c\storage\framework\cache\data\.gitignore" "*`n!.gitignore`n"
        Write-Text "$c\storage\framework\cache\data\ab\cd\entry" 'cached'
        Write-Text "$c\storage\logs\.gitignore" "*`n!.gitignore`n"
        Write-Text "$c\storage\logs\laravel.log" "log`n"
        Invoke-Tool $c $php @($phar, 'install', '--no-progress')
        New-Repo $c; Save-Repo $c
        $t = "$Root\www\tracked-vendor"
        Write-Text "$t\composer.json" $composerJson
        Invoke-Tool $t $php @($phar, 'install', '--no-progress')
        New-Repo $t; Save-Repo $t

        # Workbench data: a few things for the other categories.
        Write-Text "$Root\data\downloads\manifest.json" '{ "schemaVersion": 1, "files": {} }'
        Write-Text "$Root\data\downloads\php\php-8.1.0-nts-Win32-vs16-x64.zip" 'old zip'
        Write-Text "$Root\data\logs\mysql.1.log" 'rotated'
        Write-Text "$Root\data\logs\mysql.log" 'current'
        foreach ($ts in @('20261001-100000', '20261002-100000', '20261003-100000')) {
            Write-Text "$Root\data\backup\$ts-nginx\nginx.conf" 'x'
        }
        Write-Output 'Setup done.'
    }
    'Scenario' {
        Write-Output "Run the acceptance scenario of phase 11 in $Root (removes things INSIDE the fake root only)."
        if (-not $Apply) { Write-Output 'Simulation: nothing was run. Run again with -Apply.'; return }
        if (-not (Test-Path -LiteralPath $Root)) { throw "No ${Root}: run -Action Setup -Apply first." }
        Set-ToolEnv
        $realNpm = Get-Size "$RealRoot\data\npm-cache"
        $realStore = Get-Size "$RealRoot\data\pnpm\store"
        $realComposer = Get-Size "$RealRoot\data\composer\cache"

        Write-Output "`n1. The analysis"
        $r = Invoke-Wb @('clean', 'scan', '--json')
        $scan = ($r.Text -join "`n") | ConvertFrom-Json
        $items = @($scan.items)
        function Find-Item([string]$Project, [string]$Kind, [string]$Label) {
            # The comma keeps an array of 0 or 1 item an array.
            return , @($items | Where-Object { $_.kind -eq $Kind -and $_.label -eq $Label -and $_.PSObject.Properties['project'] -and $_.project -like "*\$Project" })
        }
        $pnpmNm = Find-Item 'pnpm-app' 'node-modules' 'node_modules'
        Assert ($pnpmNm.Count -eq 1 -and $pnpmNm[0].reinstall -eq 'pnpm install') 'pnpm-app node_modules, then pnpm install'
        Assert ($pnpmNm[0].size.links -ge 2) 'its junctions are counted, not followed'
        Assert ($pnpmNm[0].size.freeable -lt $pnpmNm[0].size.bytes) 'hard links to the store: frees less than it measures'
        Assert ((Find-Item 'npm-app' 'node-modules' 'node_modules')[0].reinstall -eq 'npm ci') 'npm-app: npm ci'
        Assert ((Find-Item 'yarn-app' 'node-modules' 'node_modules')[0].reinstall -eq 'yarn install') 'yarn-app: yarn install'
        $nl = Find-Item 'nolock-app' 'node-modules' 'node_modules'
        Assert ($nl.Count -eq 1 -and -not $nl[0].marked) 'no lockfile: listed, not marked'
        Assert ((Find-Item 'pnpm-app' 'build-output' '.next').Count -eq 1) '.next ignored by git: listed'
        Assert ((Find-Item 'pnpm-app' 'build-output' 'dist').Count -eq 0) 'dist tracked by git: not listed'
        Assert ((Find-Item 'laravel-site' 'vendor' 'vendor').Count -eq 1) 'laravel-site vendor: listed'
        Assert ((Find-Item 'laravel-site' 'vendor' 'public\vendor').Count -eq 0) 'public\vendor (no composer.json): not listed'
        Assert ((Find-Item 'tracked-vendor' 'vendor' 'vendor').Count -eq 0) 'tracked vendor: not listed'
        Assert ((Find-Item 'laravel-site' 'laravel-views' 'storage\framework\views').Count -eq 1) 'compiled views: listed'

        Write-Output "`n2. The simulation"
        $r = Invoke-Wb @('clean', 'run', '--category', 'deps', '--category', 'build', '--category', 'laravel')
        Assert (($r.Text -join "`n") -match 'Simulation: nothing was removed') 'simulation says so'
        Assert (Test-Path -LiteralPath "$Root\apps\pnpm-app\node_modules") 'nothing removed'

        Write-Output "`n3. The cleaning, with a locked file"
        $lockedFile = "$Root\apps\npm-app\node_modules\wb-hello\index.js"
        $fs = [IO.File]::Open($lockedFile, 'Open', 'Read', 'None')
        try {
            $r = Invoke-Wb @('clean', 'run', '--category', 'deps', '--category', 'build', '--category', 'laravel', '--apply') -AllowFail
        } finally { $fs.Close() }
        $text = $r.Text -join "`n"
        $r.Text | Where-Object { $_ -match 'removed|NOT removed|PARTIAL|gained|cd ' } | ForEach-Object { "  | $_" }
        Assert ($r.Code -eq 1) 'exit code 1: an item stayed'
        Assert ((Get-Content -LiteralPath "$Outside\keep.txt") -eq 'outside') 'the folder outside the root is intact'
        Assert (Test-Path -LiteralPath $lockedFile) 'the locked item is intact'
        Assert ($text -match 'NOT removed .*npm-app\\node_modules') 'the locked item is reported as not removed'
        Assert (-not (Test-Path -LiteralPath "$Root\apps\pnpm-app\node_modules")) 'pnpm-app node_modules removed'
        Assert (-not (Test-Path -LiteralPath "$Root\apps\yarn-app\node_modules")) 'yarn-app node_modules removed'
        Assert (-not (Test-Path -LiteralPath "$Root\apps\pnpm-app\.next")) '.next removed'
        Assert (Test-Path -LiteralPath "$Root\apps\pnpm-app\dist\app.js") 'tracked dist stays'
        Assert (Test-Path -LiteralPath "$Root\apps\nolock-app\node_modules") 'no lockfile: stays'
        Assert (-not (Test-Path -LiteralPath "$Root\www\laravel-site\vendor")) 'laravel-site vendor removed'
        Assert (Test-Path -LiteralPath "$Root\www\laravel-site\public\vendor\theme\theme.css") 'public\vendor stays'
        Assert (Test-Path -LiteralPath "$Root\www\tracked-vendor\vendor\autoload.php") 'tracked vendor stays'
        Assert (Test-Path -LiteralPath "$Root\www\laravel-site\storage\framework\views\.gitignore") 'the .gitignore of the views stays'
        Assert (-not (Test-Path -LiteralPath "$Root\www\laravel-site\storage\framework\views\0123abcd.php")) 'compiled view removed'
        Assert (Test-Path -LiteralPath "$Root\www\laravel-site\storage\logs\laravel.log") 'the logs are not marked by default'

        Write-Output "`n4. Installing again by the commands shown (offline), then the locked item"
        Invoke-Tool "$Root\apps\pnpm-app" 'pnpm.exe' @('install', '--store-dir', "$Root\data\pnpm\store", '--offline')
        Invoke-Tool "$Root\apps\yarn-app" 'yarn.cmd' @('install', '--non-interactive', '--no-progress', '--offline')
        Invoke-Tool "$Root\www\laravel-site" "$Root\bin\php\current\php.exe" @("$Root\bin\composer\composer.phar", 'install', '--no-progress')
        Assert (Test-Path -LiteralPath "$Root\apps\pnpm-app\node_modules\wb-hello\index.js") 'pnpm install brought it back'
        Assert (Test-Path -LiteralPath "$Root\apps\yarn-app\node_modules\wb-hello\index.js") 'yarn install brought it back'
        Assert (Test-Path -LiteralPath "$Root\www\laravel-site\vendor\wb\lib\src\Hello.php") 'composer install brought it back'
        $r = Invoke-Wb @('clean', 'run', '--category', 'deps', '--project', "$Root\apps\npm-app", '--apply')
        Assert (-not (Test-Path -LiteralPath "$Root\apps\npm-app\node_modules")) 'npm-app node_modules removed once the file is closed'
        Invoke-Tool "$Root\apps\npm-app" 'npm.cmd' @('ci', '--offline')
        Assert (Test-Path -LiteralPath "$Root\apps\npm-app\node_modules\wb-hello\index.js") 'npm ci brought it back'

        Write-Output "`n5. The package managers, on the caches of the fake root"
        $before = @{ npm = Get-Size "$Root\data\npm-cache\_cacache"; composer = Get-Size "$Root\data\composer\cache" }
        $r = Invoke-Wb @('clean', 'run', '--category', 'npm', '--category', 'pnpm', '--category', 'composer', '--apply') -AllowFail
        $r.Text | Where-Object { $_ -match 'removed|NOT removed|PARTIAL|gained' } | ForEach-Object { "  | $_" }
        Assert ($r.Code -eq 0) 'the three commands exited with 0'
        Assert ((Get-Size "$Root\data\npm-cache\_cacache") -eq 0) "npm cache clean emptied the fake _cacache (was $($before.npm) bytes)"
        Assert ((Get-Size "$Root\data\composer\cache") -lt [Math]::Max(1, $before.composer)) "composer clear-cache emptied the fake cache (was $($before.composer) bytes)"
        Assert ((Get-Size "$RealRoot\data\npm-cache") -eq $realNpm) 'the real npm cache did not change'
        Assert ((Get-Size "$RealRoot\data\pnpm\store") -eq $realStore) 'the real pnpm store did not change'
        Assert ((Get-Size "$RealRoot\data\composer\cache") -eq $realComposer) 'the real Composer cache did not change'
        Write-Output "`nThe phase 11 steps passed."
    }
    'Launch' {
        $exePath = "$Root\Workbench.exe"
        if (Get-Process Workbench -ErrorAction SilentlyContinue) {
            throw 'Workbench.exe is running: quit it from the tray first (a second copy only focuses the first).'
        }
        $keyArgs = ConvertTo-ArgText (Get-KeyArgs)
        $cmd = "`"$exePath`" $keyArgs"
        Write-Output $cmd
        $r = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = $cmd; CurrentDirectory = $Root }
        if ($r.ReturnValue -ne 0) { throw "Win32_Process.Create returned $($r.ReturnValue)" }
    }
    'Wb' {
        $wbPath = (Resolve-Path $WbExe).Path
        $keyArgs = Get-KeyArgs
        & $wbPath @keyArgs @WbArgs
        exit $LASTEXITCODE
    }
    'Cleanup' {
        Write-Output "End the processes of $Root, remove its junctions as links, send it and $Outside to the Recycle Bin and remove HKCU\$KeyBase."
        if (-not $Apply) { Write-Output 'Simulation: nothing was removed. Run again with -Apply.'; return }
        if (-not $Root.StartsWith((Join-Path $Temp 'workbench-tests'))) { throw "Unexpected folder: $Root" }
        Get-RootProcesses | Stop-Process -Force
        Start-Sleep -Seconds 1
        # Every junction of the root first, as a link (never its target: the
        # real bin\node, bin\pnpm, bin\php and the outside folder).
        if (Test-Path -LiteralPath $Root) {
            $links = New-Object System.Collections.ArrayList
            $stack = New-Object System.Collections.Stack
            $stack.Push((New-Object IO.DirectoryInfo $Root))
            while ($stack.Count) {
                $d = $stack.Pop()
                foreach ($i in $d.GetDirectories()) {
                    if ($i.Attributes -band [IO.FileAttributes]::ReparsePoint) { [void]$links.Add($i.FullName) } else { $stack.Push($i) }
                }
            }
            foreach ($l in $links) { [IO.Directory]::Delete($l) }
            Write-Output "  $($links.Count) junction(s) removed as links"
        }
        Add-Type -AssemblyName Microsoft.VisualBasic
        foreach ($d in @($Root, $Outside)) {
            if (Test-Path -LiteralPath $d) {
                [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory($d, 'OnlyErrorDialogs', 'SendToRecycleBin')
            }
        }
        [Microsoft.Win32.Registry]::CurrentUser.DeleteSubKeyTree($KeyBase, $false)
        Write-Output 'Cleanup done.'
    }
}
