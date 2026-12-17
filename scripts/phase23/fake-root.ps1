<#
.SYNOPSIS
  Fake Workbench roots for the phase 23 tests (test mode, a moved and a copied
  root, another PC, export and import), without touching C:\workbench, the real
  environment, the real profile or the registry keys of this PC.

.DESCRIPTION
  Setup creates under %TEMP%\workbench-tests\phase23:
    - a\  an empty root (marker only, plus bin\wb);
    - b\  a full root: copies, only executed, of the active PHP, Node, Python,
          Composer and Nginx of C:\workbench (no network), a site, a fake user
          profile and etc\test-root.json with fake registry keys;
  Scenario runs wb.exe against them and THROWS when something is not as
  expected: integrate and configure b; export it; move it to b-moved, repair,
  compare the doctor findings, search for the old path, undo and repair again;
  copy it with Copy-Item and robocopy (what happens to the junctions); make a
  copy look like another PC; import the export into a new root c and export
  again; the empty root a; a bare wb.exe stays in test mode.
  Length (with -Apply) pads a root to -RootLength characters, copies also MySQL
  and PostgreSQL and runs each tool and a venv there.

  Launch starts Workbench.exe on b (quit the tray Workbench first). Wb runs
  wb.exe on b. Cleanup sends %TEMP%\workbench-tests\phase23 to the Recycle Bin
  and removes the fake keys, the PEP 514 ones included.

  Without -Apply, Setup, Scenario, Length and Cleanup only print what they
  would do. Run Setup and Launch from your own PowerShell: keys written from a
  shell started by the Claude desktop app are not visible to the Workbench of
  the desktop session (phase 4 report, 4.7).

.EXAMPLE
  .\fake-root.ps1 -Action Setup -Apply
  .\fake-root.ps1 -Action Scenario -Apply
  .\fake-root.ps1 -Action Length -Apply
  .\fake-root.ps1 -Action Cleanup -Apply
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidateSet('Setup', 'Scenario', 'Length', 'Launch', 'Wb', 'Cleanup')]
    [string]$Action,
    # Default: target\release\Workbench.exe and wb.exe of this repository.
    [string]$Exe = '',
    [string]$WbExe = '',
    [string[]]$WbArgs = @(),
    # The real root the versions are copied from (only read).
    [string]$RealRoot = 'C:\workbench',
    [int]$RootLength = 80,
    [switch]$Apply
)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'

if (-not $Exe) { $Exe = Join-Path $PSScriptRoot '..\..\target\release\Workbench.exe' }
if (-not $WbExe) { $WbExe = Join-Path $PSScriptRoot '..\..\target\release\wb.exe' }

# Long form of %TEMP%: junction targets are stored long.
$Temp = (Get-Item -LiteralPath $env:TEMP).FullName
$Base = Join-Path $Temp 'workbench-tests\phase23'
$KeyBase = 'Software\WorkbenchTest\phase23'
$Utf8 = New-Object System.Text.UTF8Encoding $false
$A = Join-Path $Base 'a'
$B = Join-Path $Base 'b'
$Moved = Join-Path $Base 'b-moved'
$C = Join-Path $Base 'c'
$Export = Join-Path $Base 'export-b.json'

function Write-Text([string]$Path, [string]$Text) {
    $dir = Split-Path $Path
    if (-not (Test-Path -LiteralPath $dir)) { New-Item -ItemType Directory -Force $dir | Out-Null }
    [System.IO.File]::WriteAllText($Path, $Text, $Utf8)
}

function Assert([bool]$Ok, [string]$What) {
    if (-not $Ok) { throw "FAILED: $What" }
    Write-Output "  ok: $What"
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

# The output of wb on a root, as lines. $script:Code is the exit code.
function Get-Wb([string]$Root, [string[]]$Arguments) {
    $wbPath = (Resolve-Path $WbExe).Path
    $out = Invoke-NativeText { & $wbPath --root $Root --trash-dir "$Base\trash" @Arguments }
    $script:Code = $LASTEXITCODE
    $out
}

function Invoke-Wb([string]$Root, [string[]]$Arguments, [switch]$AllowFail) {
    Write-Output "> wb $($Arguments -join ' ')   [$(Split-Path $Root -Leaf)]"
    $out = Get-Wb $Root $Arguments
    $out | ForEach-Object { Write-Output "    $_" }
    if ($script:Code -ne 0 -and -not $AllowFail) { throw "wb exited with $($script:Code)" }
}

# The finding codes of the doctor, without the ones about the root itself.
function Get-Codes([string]$Root) {
    $json = (Get-Wb $Root @('doctor', '--json')) -join "`n"
    $start = $json.IndexOf('[')
    @($json.Substring($start) | ConvertFrom-Json | ForEach-Object { $_ } |
        Where-Object { $_.code -notlike 'root-*' } |
        ForEach-Object { "$($_.severity) $($_.code)" } | Sort-Object)
}

# The files of a folder, never through a junction.
function Get-Files([string]$Dir, [string]$Prefix = '') {
    foreach ($i in @(Get-ChildItem -LiteralPath $Dir -Force)) {
        if ($i.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
        if ($i.PSIsContainer) { Get-Files $i.FullName "$Prefix$($i.Name)\" }
        else { "$Prefix$($i.Name)" }
    }
}

function Get-Junctions([string]$Dir) {
    foreach ($i in @(Get-ChildItem -LiteralPath $Dir -Force -Directory)) {
        if ($i.Attributes -band [IO.FileAttributes]::ReparsePoint) { $i.FullName }
        else { Get-Junctions $i.FullName }
    }
}

# Where a junction of bin points, or 'folder'.
function Get-Current([string]$Root, [string]$Tool) {
    $i = Get-Item -LiteralPath "$Root\bin\$Tool\current" -Force -ErrorAction SilentlyContinue
    if (-not $i) { return 'missing' }
    if ($i.LinkType) { return "junction -> $(@($i.Target)[0])" }
    'folder'
}

# Files that still name $Old, outside what may keep it: backups, logs, caches,
# temporaries and the projects.
function Find-OldPath([string]$Root, [string]$Old) {
    $fso = New-Object -ComObject Scripting.FileSystemObject
    $forms = @($Old)
    if (Test-Path -LiteralPath (Split-Path $Old)) {
        $forms += Join-Path ($fso.GetFolder((Split-Path $Old)).ShortPath) (Split-Path $Old -Leaf)
    }
    $patterns = $forms | ForEach-Object {
        $parts = $_.TrimEnd('\').Split('\') | ForEach-Object { [regex]::Escape($_) }
        ($parts -join '[\\/]+') + '(?![\w.-])'
    }
    $re = New-Object regex (($patterns -join '|'), 'IgnoreCase')
    $latin = [Text.Encoding]::GetEncoding(28591)
    foreach ($rel in (Get-Files $Root)) {
        if ($rel -match '^(_archive|tmp|www|apps)\\|^data\\(backup|logs|downloads|[^\\]+\\(pip-)?cache)\\') { continue }
        $path = Join-Path $Root $rel
        if ((Get-Item -LiteralPath $path -Force).Length -gt 30MB) { continue }
        if ($re.IsMatch($latin.GetString([IO.File]::ReadAllBytes($path)))) { $rel }
    }
}

# The version folders to copy: the target of `current` of each tool.
function Get-Versions([string[]]$Tools) {
    foreach ($tool in $Tools) {
        $link = Get-Item -LiteralPath "$RealRoot\bin\$tool\current" -Force -ErrorAction SilentlyContinue
        if ($link -and $link.LinkType) { [pscustomobject]@{ Tool = $tool; Dir = @($link.Target)[0] } }
    }
}

# Real folders (never junctions), without the .pdb files.
function Copy-Versions([string]$From, [string]$Root, $Versions) {
    foreach ($v in $Versions) {
        $leaf = Split-Path $v.Dir -Leaf
        $source = if ($From) { "$From\bin\$($v.Tool)\$leaf" } else { $v.Dir }
        $to = "$Root\bin\$($v.Tool)\$leaf"
        Write-Output "  copying $source"
        New-Item -ItemType Directory -Force $to | Out-Null
        Get-ChildItem -LiteralPath $source -Force | Copy-Item -Destination $to -Recurse -Exclude '*.pdb'
    }
}

function Get-VersionOf([string]$Dir) {
    ([regex]'\d+\.\d+(\.\d+)*').Match((Split-Path $Dir -Leaf)).Value
}

function New-Root([string]$Root, [string]$Keys) {
    New-Item -ItemType Directory -Force "$Root\bin\wb", "$Root\etc\php", "$Root\tmp\home", "$Root\data", "$Root\www", "$Root\apps" | Out-Null
    Copy-Item (Resolve-Path $WbExe).Path "$Root\bin\wb\wb.exe"
    Copy-Item (Resolve-Path $Exe).Path "$Root\Workbench.exe"
    $key = "HKCU\\$($KeyBase.Replace('\', '\\'))\\$Keys"
    Write-Text "$Root\etc\test-root.json" "{`n  `"userEnvKey`": `"$key\\Environment`",`n  `"systemEnvKey`": `"$key\\SystemEnvironment`",`n  `"runKey`": `"$key\\Run`"`n}`n"
    foreach ($sub in 'Environment', 'SystemEnvironment', 'Run') {
        [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$KeyBase\$Keys\$sub").Close()
    }
    Set-Value "$Keys\Environment" 'Path' 'C:\Users\fake\bin'
    Set-Value "$Keys\SystemEnvironment" 'Path' 'C:\Windows\System32;C:\Windows'
}

function Set-Value([string]$Sub, [string]$Name, [string]$Value) {
    $k = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$KeyBase\$Sub")
    try { $k.SetValue($Name, $Value, [Microsoft.Win32.RegistryValueKind]::ExpandString) }
    finally { $k.Close() }
}

function Get-Value([string]$Sub, [string]$Name) {
    $k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("$KeyBase\$Sub")
    if ($null -eq $k) { return '' }
    try { "$($k.GetValue($Name, '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames))" }
    finally { $k.Close() }
}

# Rewrites the pip launchers of the copied Python for this root, as an install
# does (the copies name C:\workbench).
function Set-PipLaunchers([string]$Root, $Python) {
    $leaf = Split-Path $Python.Dir -Leaf
    $line = ([regex]'\d+\.\d+').Match((Get-VersionOf $Python.Dir)).Value
    $script = "import sys`nfrom pip._vendor.distlib.scripts import ScriptMaker`nexe, scripts, line = sys.argv[1:4]`nm = ScriptMaker(None, scripts)`nm.executable = exe`nm.clobber = True`nm.variants = set([''])`nspec = ' = pip._internal.cli.main:main'`nfor f in m.make_multiple(['pip' + spec, 'pip3' + spec, 'pip' + line + spec]):`n    print(f)`n"
    Write-Text "$Base\launchers.py" $script
    $py = "$Root\bin\python\$leaf\python.exe"
    Invoke-NativeText { & $py -I "$Base\launchers.py" "$Root\bin\python\$line\python.exe" "$Root\bin\python\$leaf\Scripts" $line } | Out-Null
}

function Assert-Under([string]$Path) {
    if (-not $Path.StartsWith((Join-Path $Temp 'workbench-tests') + '\')) { throw "Unexpected folder: $Path" }
}

switch ($Action) {
    'Setup' {
        $versions = @(Get-Versions 'php', 'node', 'python', 'composer', 'nginx')
        Write-Output "Folder: $Base (a: empty root; b: full root)"
        $versions | ForEach-Object { Write-Output "  b\bin\$($_.Tool) <- a copy of $($_.Dir)" }
        Write-Output "Keys: HKCU\$KeyBase"
        if (-not $Apply) { Write-Output 'Simulation: nothing was written. Run again with -Apply.'; return }
        if (Test-Path $Base) { throw "$Base already exists: run Cleanup first." }
        New-Root $A 'a'
        # As the first run leaves an empty root (folders and the profile).
        Copy-Item (Join-Path $PSScriptRoot '..\..\docs\spec\profile.json') "$A\etc\php\profile.json"
        New-Root $B 'b'
        Copy-Versions '' $B $versions
        Copy-Item (Join-Path $PSScriptRoot '..\..\docs\spec\profile.json') "$B\etc\php\profile.json"
        Write-Text "$B\data\settings.json" "{`n  `"schemaVersion`": 1,`n  `"web`": { `"httpPort`": 47080, `"httpsPort`": 47443, `"phpPortBase`": 47000 }`n}`n"
        Write-Text "$B\www\loja\public\index.php" "<?php echo 'loja';`n"
        Write-Output 'Done.'
    }
    'Scenario' {
        Write-Output "Roots under $Base (no network)"
        if (-not $Apply) { Write-Output 'Simulation: nothing was run. Run again with -Apply.'; return }
        if (-not (Test-Path $B)) { throw "$B does not exist: run Setup first." }
        Assert-Under $Base
        $versions = @(Get-Versions 'php', 'node', 'python', 'composer', 'nginx')

        Write-Output "`n== 1. the full root"
        foreach ($v in $versions) { Invoke-Wb $B @($v.Tool, 'use', (Get-VersionOf $v.Dir)) -AllowFail }
        Invoke-Wb $B @('integrate', '--apply')
        foreach ($v in $versions | Where-Object { $_.Tool -eq 'python' }) { Set-PipLaunchers $B $v }
        Invoke-Wb $B @('php', 'apply-profile', (Get-VersionOf ($versions | Where-Object { $_.Tool -eq 'php' }).Dir), '--apply')
        Invoke-Wb $B @('nginx', 'config', '--apply')
        Invoke-Wb $B @('shell', 'hook', 'install', '--apply')
        $before = Get-Codes $B
        Write-Output "  doctor: $($before -join ', ')"
        $files = @(Get-Files $B | Where-Object { $_ -notmatch '^(tmp|data\\backup|data\\logs)\\' })
        Invoke-Wb $B @('export', $Export)
        Assert (Test-Path $Export) 'the export was written'
        $text = [IO.File]::ReadAllText($Export)
        Assert (-not ($text -match [regex]::Escape($env:USERNAME))) 'the export does not have the Windows user name'
        Assert (-not ($text -match '[A-Za-z]:(\\\\|/)')) 'the export has no absolute path'

        Write-Output "`n== 2. moved"
        [IO.Directory]::Move($B, $Moved)
        Invoke-Wb $Moved @('root', 'status')
        Assert ((Get-Value 'b\Environment' 'Path') -like "*$B\bin\wb*") 'the fake PATH still names the old folder'
        Invoke-Wb $Moved @('root', 'repair')
        Invoke-Wb $Moved @('root', 'repair', '--apply')
        $after = Get-Codes $Moved
        $diff = @(Compare-Object $before $after -ErrorAction SilentlyContinue)
        $diff | ForEach-Object { Write-Output "    doctor $($_.SideIndicator) $($_.InputObject)" }
        Assert ($diff.Count -eq 0) 'the doctor findings are the same as before the move'
        $old = @(Find-OldPath $Moved $B)
        $old | ForEach-Object { Write-Output "    still names the old folder: $_" }
        Assert ($old.Count -eq 0) 'no file names the old folder'
        Assert (-not ((Get-Value 'b\Environment' 'Path') -like "*$B\*")) 'the fake PATH no longer names the old folder'
        $now = @(Get-Files $Moved | Where-Object { $_ -notmatch '^(tmp|data\\backup|data\\logs)\\' })
        Assert (@($files | Where-Object { $now -notcontains $_ }).Count -eq 0) 'the repair removed no file'
        @($now | Where-Object { $files -notcontains $_ }) | ForEach-Object { Write-Output "    added: $_" }
        $backup = @(Get-ChildItem "$Moved\data\backup" -Directory -Filter '*-root')[-1].FullName
        Invoke-Wb $Moved @('root', 'repair', '--undo', $backup)
        Invoke-Wb $Moved @('root', 'repair', '--undo', $backup, '--apply') -AllowFail
        $status = (Get-Wb $Moved @('root', 'status', '--json')) -join ''
        Assert ($status -match '"moved"') 'after the undo the root is seen as moved again'
        Invoke-Wb $Moved @('root', 'repair', '--apply')

        Write-Output "`n== 3. copies: what happens to the junctions"
        $copy1 = Join-Path $Base 'b-copy'
        $copy2 = Join-Path $Base 'b-robocopy'
        Copy-Item -LiteralPath $Moved -Destination $copy1 -Recurse
        Invoke-NativeText { & robocopy.exe $Moved $copy2 /E /NFL /NDL /NJH /NJS /NP } | Out-Null
        foreach ($tool in 'php', 'node', 'nginx') {
            Write-Output "  original   bin\$tool\current: $(Get-Current $Moved $tool)"
            Write-Output "  Copy-Item  bin\$tool\current: $(Get-Current $copy1 $tool)"
            Write-Output "  robocopy   bin\$tool\current: $(Get-Current $copy2 $tool)"
        }
        $original = @{}
        foreach ($rel in 'etc\sites.json', 'data\root.json', 'etc\nginx\nginx.conf') {
            if (Test-Path "$Moved\$rel") { $original[$rel] = [IO.File]::ReadAllText("$Moved\$rel") }
        }
        Invoke-Wb $copy1 @('root', 'status')
        Invoke-Wb $copy1 @('root', 'repair', '--apply') -AllowFail
        foreach ($rel in $original.Keys) {
            Assert ([IO.File]::ReadAllText("$Moved\$rel") -ceq $original[$rel]) "repairing the copy left $rel of the original"
        }
        Assert ((Get-Value 'b\Environment' 'Path') -like "*$Moved\bin\wb*") 'the fake PATH still names the original'
        # /SJ copies the junctions as junctions (still pointing at the original).
        $copy3 = Join-Path $Base 'b-robocopy-sj'
        Invoke-NativeText { & robocopy.exe $Moved $copy3 /E /SJ /NFL /NDL /NJH /NJS /NP } | Out-Null
        Write-Output "  robocopy /SJ, before the repair: $(Get-Current $copy3 'php')"
        Invoke-Wb $copy3 @('root', 'repair', '--apply')
        foreach ($tool in 'php', 'node', 'nginx', 'python', 'composer') {
            Assert ((Get-Current $copy3 $tool) -like "junction -> $copy3\*") "robocopy /SJ and a repair leave bin\$tool\current in the copy"
        }

        Write-Output "`n== 4. another PC"
        $record = "$copy1\data\root.json"
        $json = [IO.File]::ReadAllText($record) | ConvertFrom-Json
        $json.machine = '0' * 64
        $json.user = '0' * 64
        Write-Text $record ($json | ConvertTo-Json)
        Write-Text "$copy1\data\secrets\mysql-workbench.dpapi" 'not a secret of this PC'
        $n = @(Get-Files $copy1).Count
        Invoke-Wb $copy1 @('root', 'status')
        Invoke-Wb $copy1 @('root', 'repair')
        Assert (@(Get-Files $copy1).Count -eq $n) 'looking at another PC changed nothing'
        Assert (Test-Path "$copy1\data\secrets\mysql-workbench.dpapi") 'the foreign secret is still there'

        Write-Output "`n== 5. import into a new root"
        New-Root $C 'c'
        Copy-Versions $Moved $C $versions
        Copy-Item (Join-Path $PSScriptRoot '..\..\docs\spec\profile.json') "$C\etc\php\profile.json"
        Write-Text "$C\data\settings.json" "{`n  `"schemaVersion`": 1`n}`n"
        Write-Text "$C\www\loja\public\index.php" "<?php echo 'loja';`n"
        # c has versions and settings, so it is not a new root: its ports stay
        # unless asked for.
        Invoke-Wb $C @('import', $Export)
        Invoke-Wb $C @('import', $Export, '--replace', 'setting:web.httpPort', '--replace', 'setting:web.httpsPort', '--apply')
        $again = Join-Path $Base 'export-c.json'
        Invoke-Wb $C @('export', $again)
        # The terminal hook is never installed by an import.
        $strip = { param($p) [IO.File]::ReadAllText($p) -replace '(?m)^\s*"(exportedAt|exportedBy)".*$', '' -replace '"shellHook": \[[^\]]*\]', '"shellHook"' }
        $x = & $strip $Export
        $y = & $strip $again
        if ($x -cne $y) { Compare-Object ($x -split "`n") ($y -split "`n") | Select-Object -First 30 | ForEach-Object { Write-Output "    $($_.SideIndicator) $($_.InputObject.Trim())" } }
        Assert ($x -ceq $y) 'export, import and export again give the same content'

        Write-Output "`n== 6. the empty root and a bare wb.exe"
        $errors = @(Get-Codes $A | Where-Object { $_ -like 'error *' })
        Assert ($errors.Count -eq 0) "the doctor has no error on an empty root ($($errors -join ', '))"
        Invoke-Wb $A @('setup', '--suggested') -AllowFail
        $bare = "$A\bin\wb\wb.exe"
        Invoke-NativeText { & $bare integrate --apply } | ForEach-Object { Write-Output "    $_" }
        Assert ((Get-Value 'a\Environment' 'Path') -like "*$A\bin\wb*") 'a bare wb.exe of a test root writes to the keys of its marker'
        Write-Output "`nAll assertions passed."
    }
    'Length' {
        $name = 'x' * [Math]::Max(1, $RootLength - $Base.Length - 1)
        $long = Join-Path $Base $name
        $versions = @(Get-Versions 'php', 'node', 'python', 'nginx', 'mysql', 'postgresql')
        Write-Output "A root of $($long.Length) characters: $long"
        if (-not $Apply) { Write-Output 'Simulation: nothing was run. Run again with -Apply.'; return }
        if (Test-Path $long) { throw "$long already exists: run Cleanup first." }
        New-Root $long 'length'
        Copy-Versions '' $long $versions
        $longPaths = (Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\FileSystem').LongPathsEnabled
        Write-Output "LongPathsEnabled of this PC: $longPaths (with 1 this proves little: the Sandbox is the real check)"
        $exes = @{ php = 'php.exe'; node = 'node.exe'; python = 'python.exe'; nginx = 'nginx.exe'; mysql = 'bin\mysqld.exe'; postgresql = 'bin\postgres.exe' }
        foreach ($v in $versions) {
            $exe = "$long\bin\$($v.Tool)\$(Split-Path $v.Dir -Leaf)\$($exes[$v.Tool])"
            $arg = if ($v.Tool -eq 'nginx') { '-v' } else { '--version' }
            $line = @(Invoke-NativeText { & $exe $arg })[0]
            Assert ($LASTEXITCODE -eq 0) "$($v.Tool) runs: $line"
        }
        foreach ($v in $versions | Where-Object { $_.Tool -eq 'python' }) {
            $py = "$long\bin\python\$(Split-Path $v.Dir -Leaf)\python.exe"
            $venv = "$long\apps\shop\.venv"
            Invoke-NativeText { & $py -m venv $venv } | Out-Null
            Invoke-NativeText { & "$venv\Scripts\python.exe" -m pip --version } | ForEach-Object { Write-Output "    $_" }
            Assert ($LASTEXITCODE -eq 0) 'a venv and its pip work'
        }
    }
    'Launch' {
        $root = if (Test-Path $B) { $B } else { $Moved }
        if (Get-Process Workbench -ErrorAction SilentlyContinue) {
            throw 'Workbench.exe is running: quit it from the tray first (a second copy only focuses the first).'
        }
        $cmd = "`"$root\Workbench.exe`" --root `"$root`""
        Write-Output $cmd
        $r = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = $cmd; CurrentDirectory = $root }
        if ($r.ReturnValue -ne 0) { throw "Win32_Process.Create returned $($r.ReturnValue)" }
    }
    'Wb' {
        $root = if (Test-Path $B) { $B } else { $Moved }
        Invoke-Wb $root $WbArgs -AllowFail
        exit $script:Code
    }
    'Cleanup' {
        Write-Output "Send $Base to the Recycle Bin (the junctions are removed first, as links) and remove HKCU\$KeyBase and the PEP 514 keys of these roots."
        if (-not $Apply) { Write-Output 'Simulation: nothing was removed. Run again with -Apply.'; return }
        Assert-Under $Base
        if (Test-Path -LiteralPath $Base) {
            foreach ($j in @(Get-Junctions $Base)) { [System.IO.Directory]::Delete($j) }
            Add-Type -AssemblyName Microsoft.VisualBasic
            [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory($Base, 'OnlyErrorDialogs', 'SendToRecycleBin')
        }
        $parent = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\WorkbenchTest', $true)
        if ($null -ne $parent) {
            foreach ($name in @($parent.GetSubKeyNames() | Where-Object { $_ -like 'pep514-*' })) {
                $text = (& reg.exe query "HKCU\Software\WorkbenchTest\$name" /s) -join "`n"
                if ($text -like "*$Base\*") {
                    $parent.DeleteSubKeyTree($name, $false)
                    Write-Output "  removed the PEP 514 key $name"
                }
            }
            $parent.DeleteSubKeyTree('phase23', $false)
            $empty = $parent.SubKeyCount -eq 0 -and $parent.ValueCount -eq 0
            $parent.Close()
            if ($empty) { [Microsoft.Win32.Registry]::CurrentUser.DeleteSubKey('Software\WorkbenchTest', $false) }
        }
        Write-Output 'Done.'
    }
}
