<#
.SYNOPSIS
  Fake Workbench root for the phase 21 tests (the SQLite tools and the SQLite
  files of the projects), with the real sqlite3 from sqlite.org, without
  touching C:\workbench, the real environment, the real profile or any SQLite
  file of this PC.

.DESCRIPTION
  Setup creates %TEMP%\workbench-tests\phase21\root with:
    - bin\wb (wb.exe and Workbench.exe copied), a copy of the active PHP of
      C:\workbench (without the .pdb), the profile of docs\spec, tmp, data,
      www, apps and outside\;
    - home\: the fake user profile, with a .sqliterc that would change every
      output if it were read;
    - ..\android\platform-tools, beside the root: a fake 32-bit sqlite3.exe
      (only a PE header);
    - the projects (see below);
    - fake registry keys HKCU\Software\WorkbenchTest\phase21\{Environment,
      SystemEnvironment,Run}, with that folder on the fake system PATH.
  The download of %TEMP%\workbench-tests\sqlite21-real is reused when there.

  Scenario runs the acceptance criteria of phase 21 with wb.exe:
    1. available, install (REAL download of sqlite.org, about 5 MB, SHA3-256),
       use, an update from an "old" folder, the removal down to no version,
       integrate; the databases of the projects are then made with it;
    2. the list (no file changes), backup, export and import (the content
       compared), imports that must be refused, empty and delete with the -wal;
    3. wb new laravel --db sqlite with and without pdo_sqlite, the doctor,
       the Cleanup (no database selected);
    4. disconnect.
  It refuses a root outside %TEMP%\workbench-tests.

  Launch starts Workbench.exe against the root, the keys and the fake home
  (quit the tray Workbench first: a second copy only focuses the first).
  Wb runs wb.exe against the root, the keys and the fake home.
  Cleanup sends %TEMP%\workbench-tests\phase21 to the Recycle Bin and
  removes the fake keys.

  Without -Apply, Setup, Scenario and Cleanup only print what they would do.
  Run Setup and Launch from your own PowerShell: keys written from a shell
  started by the Claude desktop app are not visible to the Workbench of the
  desktop session (phase 4 report, 4.7).

  The projects:
    www\loja       Laravel, DB_CONNECTION=sqlite with a relative DB_DATABASE
    www\blog       Laravel, DB_CONNECTION=sqlite with no DB_DATABASE
    www\fora       an absolute DB_DATABASE outside every project (outside\)
    apps\painel    prisma\dev.db
    apps\django    db.sqlite3
    apps\movel     a copy inside .tmp\ (never listed) and a notas.db that is text

.EXAMPLE
  .\fake-root.ps1 -Action Setup -Apply
  .\fake-root.ps1 -Action Scenario -Apply
  .\fake-root.ps1 -Action Launch
  .\fake-root.ps1 -Action Wb -WbArgs db,list,--engine,sqlite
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
    # The PHP copied into the root (only executed): the active one.
    [string]$RealPhp = 'C:\workbench\bin\php\current',
    [switch]$Apply
)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'

if (-not $Exe) { $Exe = Join-Path $PSScriptRoot '..\..\target\release\Workbench.exe' }
if (-not $WbExe) { $WbExe = Join-Path $PSScriptRoot '..\..\target\release\wb.exe' }

# Long form of %TEMP%: junction targets are stored long, and the core
# compares paths as text.
$Temp = (Get-Item -LiteralPath $env:TEMP).FullName
$Base = Join-Path $Temp 'workbench-tests\phase21'
$Root = Join-Path $Base 'root'
$Home21 = Join-Path $Root 'home'
$KeyBase = 'Software\WorkbenchTest\phase21'
$Reuse = Join-Path $Temp 'workbench-tests\sqlite21-real\root\data\downloads'
# Outside the root: the doctor never reports a sqlite3 of Workbench itself.
$Android = Join-Path $Base 'android\platform-tools'
$Utf8 = New-Object System.Text.UTF8Encoding $false

function Get-KeyArgs {
    @('--root', $Root, '--home', $Home21, '--user-env-key', "HKCU\$KeyBase\Environment", '--system-env-key', "HKCU\$KeyBase\SystemEnvironment", '--run-key', "HKCU\$KeyBase\Run", '--trash-dir', "$Root\trash")
}

function Set-Value([string]$Sub, [string]$Name, [string]$Value, [string]$Kind = 'String') {
    $k = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$KeyBase\$Sub")
    try { $k.SetValue($Name, $Value, [Microsoft.Win32.RegistryValueKind]$Kind) }
    finally { $k.Close() }
}

function Get-Value([string]$Sub, [string]$Name) {
    $k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("$KeyBase\$Sub")
    try { "$($k.GetValue($Name, '<absent>', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames))" }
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

# The same, only the lines that match.
function Select-Wb([string]$Pattern, [string[]]$WbArguments) {
    Invoke-Wb $WbArguments -AllowFail | Where-Object { $_ -like '> wb *' -or $_ -match $Pattern }
}

# sqlite3 of the root, with the fake profile (its .sqliterc is not read:
# -init gives an empty file).
function Invoke-Sqlite([string[]]$SqliteArguments) {
    $exe = "$Root\bin\sqlite\current\sqlite3.exe"
    $empty = "$Root\tmp\scenario.sqliterc"
    if (-not (Test-Path -LiteralPath $empty)) { Write-Text $empty '' }
    $saved = $env:HOME, $env:USERPROFILE
    try {
        $env:HOME = $Home21; $env:USERPROFILE = $Home21
        Invoke-NativeText { & $exe -batch -bail -init $empty @SqliteArguments }
    } finally { $env:HOME, $env:USERPROFILE = $saved }
}

function New-Database([string]$Path, [string]$Table) {
    New-Item -ItemType Directory -Force (Split-Path $Path) | Out-Null
    # Text with a CRLF, text outside ASCII and a BLOB, to compare after a round trip.
    Invoke-Sqlite @($Path, "CREATE TABLE $Table(id INTEGER PRIMARY KEY, t TEXT, b BLOB); INSERT INTO $Table VALUES(1,'a'||char(13)||char(10)||'b',x'00ff'),(2,'Jo'||char(227)||'o',NULL),(3,'',x'');") | Out-Null
}

function Get-Content-Hash([string]$Database) {
    "$(Invoke-Sqlite @('-readonly', $Database, '.sha3sum'))"
}

# Every file under the projects and outside\, so that nothing changes unseen.
function Get-Hashes {
    $h = [ordered]@{}
    foreach ($base in 'www', 'apps', 'outside') {
        foreach ($f in @(Get-ChildItem -LiteralPath "$Root\$base" -Recurse -File -Force | Sort-Object FullName)) {
            $h[$f.FullName.Substring($Root.Length)] = (Get-FileHash -LiteralPath $f.FullName -Algorithm SHA256).Hash
        }
    }
    $h
}

function Compare-Hashes($Before, $After, [string]$Label) {
    $changed = @($Before.Keys | Where-Object { $Before[$_] -ne $After[$_] })
    $added = @($After.Keys | Where-Object { -not $Before.Contains($_) })
    if ($changed.Count -or $added.Count) { Write-Output "  CHANGED by $Label`: $($changed -join ', ') ADDED: $($added -join ', ')" }
    else { Write-Output "  $Label`: no file changed or created" }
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

# A PE header that says x86, enough for the doctor to say "32-bit".
function Write-FakePe([string]$Path) {
    $b = New-Object byte[] 256
    $b[0] = 0x4D; $b[1] = 0x5A          # MZ
    $b[0x3C] = 0x80                     # e_lfanew
    $b[0x80] = 0x50; $b[0x81] = 0x45    # PE\0\0
    $b[0x84] = 0x4C; $b[0x85] = 0x01    # i386
    New-Item -ItemType Directory -Force (Split-Path $Path) | Out-Null
    [System.IO.File]::WriteAllBytes($Path, $b)
}

function New-Projects {
    foreach ($p in 'loja', 'blog') {
        Write-Text "$Root\www\$p\artisan" "<?php`n"
        Write-Text "$Root\www\$p\composer.json" "{ `"require`": { `"laravel/framework`": `"^12.0`" } }`n"
        Write-Text "$Root\www\$p\public\index.php" "<?php`n"
    }
    Write-Text "$Root\www\loja\.env" "DB_CONNECTION=sqlite`nDB_DATABASE=database/database.sqlite`n"
    Write-Text "$Root\www\blog\.env" "DB_CONNECTION=sqlite`n"
    Write-Text "$Root\www\fora\public\index.php" "<?php`n"
    Write-Text "$Root\www\fora\.env" "DB_CONNECTION=sqlite`nDB_DATABASE=$($Root -replace '\\', '/')/outside/relatorios.sqlite`n"
    Write-Text "$Root\apps\painel\package.json" "{ `"name`": `"painel`" }`n"
    Write-Text "$Root\apps\django\manage.py" "# django`n"
    Write-Text "$Root\apps\movel\package.json" "{ `"name`": `"movel`" }`n"
    Write-Text "$Root\apps\movel\notas.db" "just text, not a database`n"
}

switch ($Action) {
    'Setup' {
        $php = (Get-Item -LiteralPath $RealPhp -Force)
        $phpDir = if ($php.LinkType) { @($php.Target)[0] } else { $php.FullName }
        $phpName = Split-Path $phpDir -Leaf
        $userPath = @("$Root\bin\wb", 'C:\Users\fake\bin') -join ';'
        $systemPath = "C:\Windows\System32;C:\Windows;$Android"
        Write-Output "Folder: $Root"
        Write-Output "  bin\wb (wb.exe, Workbench.exe), bin\php\$phpName (copied), etc\php\profile.json, tmp, data, www, apps, outside, home (with a .sqliterc)"
        Write-Output "  android\platform-tools\sqlite3.exe (a fake 32-bit one)"
        Write-Output "Keys: HKCU\$KeyBase"
        Write-Output "  Environment\Path       = $userPath"
        Write-Output "  SystemEnvironment\Path = $systemPath"
        if (-not $Apply) { Write-Output 'Simulation: nothing was written. Run again with -Apply.'; return }
        if (Test-Path $Base) { throw "$Base already exists: run Cleanup first." }
        New-Item -ItemType Directory -Force "$Root\bin\wb", "$Root\bin\composer", "$Root\bin\php\$phpName", "$Root\etc\php", "$Root\tmp", "$Root\data", "$Root\www", "$Root\apps", "$Root\outside", $Home21 | Out-Null
        Copy-Item (Resolve-Path $WbExe).Path "$Root\bin\wb\wb.exe"
        Copy-Item (Resolve-Path $Exe).Path "$Root\bin\wb\Workbench.exe"
        Write-Output "  copying $phpDir"
        Get-ChildItem -LiteralPath $phpDir -Force | Copy-Item -Destination "$Root\bin\php\$phpName" -Recurse -Exclude '*.pdb'
        Copy-Item (Join-Path $PSScriptRoot '..\..\docs\spec\profile.json') "$Root\etc\php\profile.json"
        Write-Text "$Root\bin\composer\composer.phar" 'not run by the scenario'
        Write-Text "$Home21\.sqliterc" ".headers on`n.mode box`n.print THE SQLITERC WAS READ`n"
        Write-Text "$Root\data\settings.json" "{`n  `"schemaVersion`": 1,`n  `"accent`": `"brand`"`n}`n"
        Write-FakePe "$Android\sqlite3.exe"
        New-Projects
        if (Test-Path -LiteralPath $Reuse) {
            Write-Output "  copying the downloads of $Reuse"
            Copy-Item -LiteralPath $Reuse -Destination "$Root\data\downloads" -Recurse
        }
        Set-Value 'Environment' 'Path' $userPath 'ExpandString'
        Set-Value 'SystemEnvironment' 'Path' $systemPath 'ExpandString'
        [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$KeyBase\Run").Close()
        Write-Output 'Done.'
    }
    'Scenario' {
        Write-Output "Root: $Root (a real download: the SQLite tools of sqlite.org, about 5 MB)"
        Write-Output '  1. available, install, update, remove, integrate, the databases of the projects'
        Write-Output '  2. list, backup, export, import, refused imports, empty, delete'
        Write-Output '  3. wb new laravel --db sqlite, the doctor, the Cleanup'
        Write-Output '  4. disconnect'
        if (-not $Apply) { Write-Output 'Simulation: nothing was run. Run again with -Apply.'; return }
        if (-not (Test-Path $Root)) { throw "$Root does not exist: run Setup first." }
        if (-not $Root.StartsWith((Join-Path $Temp 'workbench-tests') + '\')) { throw "Unexpected folder: $Root" }

        Write-Output "`n== 1. The tools"
        Invoke-Wb @('sqlite', 'available')
        if (-not (Test-Path "$Root\bin\sqlite\current")) {
            $v = (Invoke-NativeText { & (Resolve-Path $WbExe).Path @(Get-KeyArgs) sqlite available --json }) -join "`n"
            $version = ([regex]'"version":\s*"([^"]+)"').Match($v).Groups[1].Value
            if (-not $version) { throw 'No version in the catalog.' }
            Invoke-Wb @('sqlite', 'install', $version, '--apply')
        }
        Invoke-Wb @('sqlite', 'list')

        # An update from an "old" folder, and the removal down to no version.
        $now = (Get-ChildItem "$Root\bin\sqlite" -Directory -Filter 'sqlite-*' | Select-Object -First 1).Name
        $version = $now -replace '^sqlite-|-win-x64$', ''
        Write-Output "  renaming $now to sqlite-3.54.0-win-x64, an older version for the update"
        Rename-Item -LiteralPath "$Root\bin\sqlite\$now" -NewName 'sqlite-3.54.0-win-x64'
        Invoke-Wb @('sqlite', 'use', '3.54.0')
        Invoke-Wb @('sqlite', 'update', '3.54.0')
        Invoke-Wb @('sqlite', 'update', '3.54.0', '--apply')
        Invoke-Wb @('sqlite', 'list')
        Invoke-Wb @('sqlite', 'remove', $version, '--apply')
        Invoke-Wb @('sqlite', 'list')
        # The install deletes its package: leave one behind to delete by hand.
        $left = "$Root\data\downloads\sqlite\$version\sqlite-tools-win-x64-3550000.zip"
        Write-Text $left 'a package left behind'
        Invoke-Wb @('sqlite', 'delete-package', $version)
        Invoke-Wb @('sqlite', 'delete-package', $version, '--apply')
        Write-Output "  the package left behind is still there: $(Test-Path $left)"
        Write-Output "  bin\sqlite\current left: $(Test-Path "$Root\bin\sqlite\current")"
        Invoke-Wb @('sqlite', 'install', $version, '--apply')

        Invoke-Wb @('php', 'use', (Split-Path (Get-ChildItem "$Root\bin\php" -Directory -Filter 'php-*' | Select-Object -First 1).Name -Leaf)) -AllowFail
        Invoke-Wb @('integrate', '--apply') -AllowFail
        Write-Output "  Environment\Path = $(Get-Value 'Environment' 'Path')"
        Write-Output "  SystemEnvironment\Path = $(Get-Value 'SystemEnvironment' 'Path')"
        Write-Output "  $(Invoke-Sqlite @('-version'))"

        New-Database "$Root\www\loja\database\database.sqlite" 'orders'
        New-Database "$Root\www\blog\database\database.sqlite" 'posts'
        New-Database "$Root\outside\relatorios.sqlite" 'reports'
        New-Database "$Root\apps\painel\prisma\dev.db" 'users'
        New-Database "$Root\apps\django\db.sqlite3" 'items'
        New-Database "$Root\apps\movel\.tmp\copy.db" 'hidden'
        # A database in WAL whose -wal stays after sqlite3 closes it.
        Invoke-Sqlite @("$Root\apps\django\db.sqlite3", '.filectrl persist_wal 1', 'PRAGMA journal_mode=WAL;', "INSERT INTO items VALUES(4,'in the wal',NULL);") | Out-Null

        Write-Output "`n== 2. The files of the projects"
        Write-Output "  the -wal of django is there: $(Test-Path "$Root\apps\django\db.sqlite3-wal")"
        $before = Get-Hashes
        Invoke-Wb @('db', 'list', '--engine', 'sqlite')
        Compare-Hashes $before (Get-Hashes) 'the list'

        $loja = "$Root\www\loja\database\database.sqlite"
        $hash = Get-Content-Hash $loja
        Invoke-Wb @('sqlite', 'backup', 'loja', '--apply')
        $sql = "$Root\tmp\loja.sql"
        if (Test-Path $sql) { Remove-Item -LiteralPath $sql }
        Invoke-Wb @('db', 'export', 'sqlite', 'loja', '--out', $sql)
        Write-Output '  a second export to the same file is refused:'
        Invoke-Wb @('db', 'export', 'sqlite', 'loja', '--out', $sql) -AllowFail
        $copy = "$Root\apps\painel\copia.sqlite"
        Invoke-Wb @('db', 'import', 'sqlite', $copy, $sql, '--apply')
        $same = (Get-Content-Hash $copy) -eq $hash
        Write-Output "  export and import give the same content: $same"

        Write-Output '  imports that must be refused (the database stays, nothing is created):'
        $proof = "$Root\tmp\proof.txt" -replace '\\', '/'
        $bad = [ordered]@{
            'shell'       = ".shell echo x > $proof"
            'system'      = ".system echo x > $proof"
            'load'        = '.load whatever'
            'output'      = ".output $proof`nSELECT 1;"
            'once'        = ".once $proof`nSELECT 1;"
            'attach'      = "ATTACH DATABASE '$proof' AS x;"
            'writefile'   = "SELECT writefile('$proof','x');"
            'extension'   = "SELECT load_extension('whatever');"
            'vacuum-into' = "VACUUM INTO '$proof';"
            'halfway'     = "CREATE TABLE half(a);`nINSERT INTO half VALUES(1);`nTHIS IS NOT SQL;"
            'ctrl-z'      = "CREATE TABLE z(a);`n$([char]26)`nINSERT INTO z VALUES(1);"
        }
        $state = Get-Hashes
        foreach ($name in $bad.Keys) {
            $file = "$Root\tmp\bad-$name.sql"
            Write-Text $file $bad[$name]
            Select-Wb '^\s*error|refus' @('db', 'import', 'sqlite', 'loja', $file, '--no-backup', '--apply')
        }
        Compare-Hashes $state (Get-Hashes) 'the refused imports'
        Write-Output "  the file the imports tried to write exists: $(Test-Path "$Root\tmp\proof.txt")"

        Write-Output '  a file held by another program is left as it is:'
        $held = [System.IO.File]::Open("$Root\www\blog\database\database.sqlite", 'Open', 'Read', 'Read')
        try { Invoke-Wb @('db', 'drop', 'sqlite', 'blog', '--no-backup', '--apply') -AllowFail }
        finally { $held.Close() }
        Write-Output "  still there: $(Test-Path "$Root\www\blog\database\database.sqlite")"

        Write-Output '  a database outside its project is only read:'
        Invoke-Wb @('db', 'empty', 'sqlite', 'fora', '--apply') -AllowFail
        Invoke-Wb @('sqlite', 'backup', 'fora', '--apply')

        Write-Output '  empty and delete (the -wal and -shm go with the file):'
        $django = "$Root\apps\django\db.sqlite3"
        Write-Text "$django-journal" ''
        Invoke-Wb @('db', 'empty', 'sqlite', 'django')
        Invoke-Wb @('db', 'empty', 'sqlite', 'django', '--apply')
        Write-Output "  tables after: '$(Invoke-Sqlite @('-readonly', $django, '.tables'))'; journal mode: $(Invoke-Sqlite @('-readonly', $django, 'PRAGMA journal_mode;'))"
        Invoke-Wb @('db', 'drop', 'sqlite', 'loja', '--apply')
        Write-Output "  loja still there: $(Test-Path $loja)"
        Write-Output '  the Recycle Bin of the test root:'
        Get-ChildItem -LiteralPath "$Root\trash" -Recurse -File -Force | ForEach-Object { Write-Output "    $($_.FullName.Substring($Root.Length))" }
        Write-Output '  the backups:'
        Get-ChildItem -LiteralPath "$Root\data\backup\sqlite" -Directory | ForEach-Object { Write-Output "    $($_.Name)" }

        Write-Output "`n== 3. A new project, the doctor and the Cleanup"
        Select-Wb 'PHP:|database:|refused' @('new', 'laravel', 'novo', '--db', 'sqlite')
        Select-Wb 'PHP:|database:|refused' @('new', 'laravel', 'novo', '--db', 'none')
        Select-Wb 'refused' @('new', 'blank', 'novo', '--db', 'sqlite')
        $line = (Get-ChildItem "$Root\bin\php" -Directory -Filter 'php-*' | Select-Object -First 1).Name -replace '^php-(\d+\.\d+).*$', '$1'
        Invoke-Wb @('php', 'ext', $line, 'off', 'pdo_sqlite', '--apply') -AllowFail
        Select-Wb 'refused' @('new', 'laravel', 'novo', '--db', 'sqlite')
        Select-Wb 'sqlite|SQLite' @('doctor')
        Invoke-Wb @('php', 'ext', $line, 'on', 'pdo_sqlite', '--apply') -AllowFail
        Select-Wb 'sqlite|SQLite' @('doctor')
        $keyArgs = Get-KeyArgs
        $scan = (Invoke-NativeText { & (Resolve-Path $WbExe).Path @keyArgs clean scan --json }) -join "`n"
        $taken = @([regex]::Matches($scan, '\.(sqlite3?|db3?)"'))
        Write-Output "  databases of the projects in the Cleanup analysis: $($taken.Count)"

        Write-Output "`n== 4. disconnect"
        Invoke-Wb @('disconnect', '--apply') -AllowFail
        Write-Output "  Environment\Path = $(Get-Value 'Environment' 'Path')"
    }
    'Launch' {
        $exePath = "$Root\bin\wb\Workbench.exe"
        if (Get-Process Workbench -ErrorAction SilentlyContinue) {
            throw 'Workbench.exe is running: quit it from the tray first (a second copy only focuses the first).'
        }
        $cmd = "`"$exePath`" --root `"$Root`" --home `"$Home21`" --user-env-key HKCU\$KeyBase\Environment --system-env-key HKCU\$KeyBase\SystemEnvironment --run-key HKCU\$KeyBase\Run"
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
        Remove-Junctions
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
