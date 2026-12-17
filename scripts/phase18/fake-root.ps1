<#
.SYNOPSIS
  Fake Workbench root for the phase 18 tests (Composer and Git), with real
  downloads (getcomposer.org and the PortableGit of Git for Windows), without
  touching C:\workbench\bin, the real environment, the real .gitconfig or the
  real .ssh.

.DESCRIPTION
  Setup creates %TEMP%\workbench-tests\phase18 with:
    - bin\wb (wb.exe and Workbench.exe copied), a copy of the active real PHP
      (without .pdb) and its current junction, an empty bin\composer with a
      loose composer.phar copied from the real one and the OLD launchers (the
      state before phase 18), bin\git empty, etc\php\profile.json and
      etc\ssl\cacert.pem (copies), tmp, data, www and apps;
    - home\: the fake user profile (.gitconfig, .ssh with a decoy private key
      and no .pub). Every wb of the scenario gets --home <root>\home and the
      Git of the scenario never sees %USERPROFILE%;
    - fake registry keys HKCU\Software\WorkbenchTest\phase18\{Environment,
      SystemEnvironment,Run}.

  Scenario runs the acceptance criteria of phase 18 with wb.exe (REAL
  downloads: the LTS Composer, about 2 MB, and the PortableGit, about 70 MB):
    1. Composer: wb composer migrate (simulated, then --apply), the fixed
       launchers refuse self-update, available, install lts, use, remove;
       undo of the migration.
    2. Git: wb git install --apply (digest and Authenticode checked), git
       --version, git lfs version, the etc\git\gitconfig with the [include];
       an "older" version made by renaming the folder, then wb git update
       --apply (one version only, the old one in the Recycle Bin).
    3. The user's Git in the fake home: wb git config set (with the diff),
       wb git ignore add, wb git ssh list (the decoy is never opened),
       wb git status, wb doctor.

  Launch starts Workbench.exe against the root, the keys and the fake home
  (quit the tray Workbench first: a second copy only focuses the first).
  Wb runs wb.exe against the root, the keys and the fake home.
  Cleanup sends the root to the Recycle Bin and removes the fake keys.

  Without -Apply, Setup, Scenario and Cleanup only print what they would do.
  Run Setup and Launch from your own PowerShell: keys written from a shell
  started by the Claude desktop app are not visible to the Workbench of the
  desktop session (phase 4 report, 4.7).

.EXAMPLE
  .\fake-root.ps1 -Action Setup -Apply
  .\fake-root.ps1 -Action Scenario -Apply
  .\fake-root.ps1 -Action Launch
  .\fake-root.ps1 -Action Wb -WbArgs git,status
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
$Root = Join-Path $Temp 'workbench-tests\phase18'
$Home18 = Join-Path $Root 'home'
$KeyBase = 'Software\WorkbenchTest\phase18'
$Real = 'C:\workbench'
$Utf8 = New-Object System.Text.UTF8Encoding $false

function Get-KeyArgs {
    @('--root', $Root, '--home', $Home18, '--user-env-key', "HKCU\$KeyBase\Environment", '--system-env-key', "HKCU\$KeyBase\SystemEnvironment", '--run-key', "HKCU\$KeyBase\Run")
}

function Set-Value([string]$Sub, [string]$Name, [string]$Value, [string]$Kind = 'String') {
    $k = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$KeyBase\$Sub")
    try { $k.SetValue($Name, $Value, [Microsoft.Win32.RegistryValueKind]$Kind) }
    finally { $k.Close() }
}

function Write-Text([string]$Path, [string]$Text) {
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

switch ($Action) {
    'Setup' {
        $userPath = @("$Root\bin\wb", "$Root\bin\php\current", "$Root\bin\composer", 'C:\Users\fake\bin') -join ';'
        # The Git of the system comes first here on purpose (the doctor says so).
        $systemPath = 'C:\Windows\System32;C:\Windows;C:\Program Files\Git\cmd'
        Write-Output "Folder: $Root"
        Write-Output '  bin\wb (wb.exe, Workbench.exe), a copy of the active real PHP with its current junction, bin\composer (the loose phar and the old launchers), bin\git, tmp, data, www, apps'
        Write-Output "  copy $Real\etc\php\profile.json and $Real\etc\ssl\cacert.pem"
        Write-Output "  home\.gitconfig (a fake user), home\.ssh\id_decoy (a decoy private file, no .pub)"
        Write-Output "Keys: HKCU\$KeyBase"
        Write-Output "  Environment\Path       = $userPath"
        Write-Output "  SystemEnvironment\Path = $systemPath"
        if (-not $Apply) { Write-Output 'Simulation: nothing was written. Run again with -Apply.'; return }
        if (Test-Path $Root) { throw "$Root already exists: run Cleanup first." }
        New-Item -ItemType Directory -Force "$Root\bin\wb", "$Root\bin\php", "$Root\bin\composer", "$Root\bin\git", "$Root\etc\php", "$Root\etc\ssl", "$Root\tmp", "$Root\data", "$Root\www", "$Root\apps", "$Home18\.ssh" | Out-Null
        Copy-Item (Resolve-Path $WbExe).Path "$Root\bin\wb\wb.exe"
        Copy-Item (Resolve-Path $Exe).Path "$Root\bin\wb\Workbench.exe"
        Copy-Item "$Real\etc\php\profile.json" "$Root\etc\php\profile.json"
        Copy-Item "$Real\etc\ssl\cacert.pem" "$Root\etc\ssl\cacert.pem"
        # The active PHP, copied without the .pdb (a junction is not a version).
        $php = [string]((Get-Item -LiteralPath "$Real\bin\php\current").Target | Select-Object -First 1)
        $name = Split-Path $php -Leaf
        Write-Output "  copying $php"
        $null = robocopy $php "$Root\bin\php\$name" /E /COPY:DT /R:1 /W:1 /NFL /NDL /NJH /NJS /NP /XF *.pdb /XD debug
        if ($LASTEXITCODE -ge 8) { throw "robocopy of $php failed ($LASTEXITCODE)" }
        New-Item -ItemType Junction -Path "$Root\bin\php\current" -Target "$Root\bin\php\$name" | Out-Null
        # The state before phase 18: a loose phar and the launchers of the
        # C:\composer of phase 1.
        Copy-Item "$Real\bin\composer\composer.phar" "$Root\bin\composer\composer.phar"
        Write-Text "$Root\bin\composer\composer.bat" "@php `"%~dp0composer.phar`" %*`r`n"
        Write-Text "$Root\bin\composer\composer" "#!/usr/bin/env sh`nexec php `"`$(dirname `"`$0`")/composer.phar`" `"`$@`"`n"
        Write-Text "$Home18\.gitconfig" "[user]`n`tname = Fake User`n[core]`n`teditor = notepad`n"
        Write-Text "$Home18\.ssh\id_decoy" "NOT A REAL KEY: Workbench must never read this file`n"
        Write-Text "$Root\data\settings.json" "{`n  `"schemaVersion`": 1,`n  `"accent`": `"brand`"`n}`n"
        Set-Value 'Environment' 'Path' $userPath 'ExpandString'
        Set-Value 'SystemEnvironment' 'Path' $systemPath 'ExpandString'
        [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$KeyBase\Run").Close()
        Write-Output 'Done.'
    }
    'Scenario' {
        Write-Output "Root: $Root (real downloads: Composer LTS from getcomposer.org, about 2 MB; PortableGit from github.com, about 70 MB)"
        Write-Output '  1. Composer: migrate, launchers, available, install lts, use, remove, undo'
        Write-Output '  2. Git: install, git --version, git lfs version, an older version by rename, update'
        Write-Output '  3. The user Git of the fake home: config set, ignore add, ssh list (decoy), status, doctor'
        if (-not $Apply) { Write-Output 'Simulation: nothing was run. Run again with -Apply.'; return }
        if (-not (Test-Path $Root)) { throw "$Root does not exist: run Setup first." }

        Write-Output "`n== 1. Composer"
        Invoke-Wb @('composer', 'migrate')
        if (-not (Test-Path "$Root\bin\composer\current")) {
            Invoke-Wb @('composer', 'migrate', '--apply')
        }
        Invoke-Wb @('composer', 'list')
        Invoke-Wb @('composer', 'available')
        $savedPath = $env:Path
        try {
            $env:Path = "$Root\bin\php\current;$Root\bin\composer;C:\Windows\System32;C:\Windows"
            Show 'composer --version' { composer --version }
            Show 'composer self-update (refused)' { composer self-update }
            Show 'composer selfupdate (refused)' { composer selfupdate }
            if (-not (Get-ChildItem "$Root\bin\composer" -Directory -Filter 'composer-2.2.*' -ErrorAction SilentlyContinue)) {
                Invoke-Wb @('composer', 'install', 'lts', '--apply')
            }
            Invoke-Wb @('composer', 'list')
            $lts = (Get-ChildItem "$Root\bin\composer" -Directory -Filter 'composer-2.2.*' | Select-Object -First 1)
            if (-not $lts) { throw 'the LTS was not installed' }
            Invoke-Wb @('composer', 'use', ($lts.Name -replace '^composer-', ''))
            Show 'composer --version (LTS)' { composer --version }
            Invoke-Wb @('composer', 'use', '2.11.0')
            Invoke-Wb @('composer', 'remove', ($lts.Name -replace '^composer-', ''), '--apply') -AllowFail
        } finally { $env:Path = $savedPath }
        Invoke-Wb @('composer', 'info')

        Write-Output "`n== 2. Git (the digest and the Authenticode signature are checked before the installer runs)"
        if (-not (Get-ChildItem "$Root\bin\git" -Directory -Filter 'git-*' -ErrorAction SilentlyContinue)) {
            Invoke-Wb @('git', 'install')
            Invoke-Wb @('git', 'install', '--apply')
        }
        Invoke-Wb @('git', 'list')
        $dir = (Get-ChildItem "$Root\bin\git" -Directory -Filter 'git-*' | Select-Object -First 1)
        Show 'git --version' { & "$Root\bin\git\current\cmd\git.exe" --version }
        Show 'git lfs version' { & "$Root\bin\git\current\cmd\git.exe" lfs version }
        Show 'etc\git\gitconfig' { Get-Content "$Root\etc\git\gitconfig" | Select-Object -First 6 }
        # An older version, only in the fake root: the folder is renamed, so the
        # update has something to replace (one version only).
        if ($dir.Name -notmatch '^git-2\.0\.') {
            Write-Output '  making the installed version look older (rename + junction), only in the fake root'
            $old = "$Root\bin\git\git-2.0.0.1-win-x64"
            [System.IO.Directory]::Delete("$Root\bin\git\current")
            Rename-Item -LiteralPath $dir.FullName -NewName 'git-2.0.0.1-win-x64'
            New-Item -ItemType Junction -Path "$Root\bin\git\current" -Target $old | Out-Null
            Invoke-Wb @('git', 'list') -AllowFail
        }
        Invoke-Wb @('git', 'update')
        Invoke-Wb @('git', 'update', '--apply') -AllowFail
        Invoke-Wb @('git', 'list')
        Show 'folders in bin\git' { (Get-ChildItem "$Root\bin\git" -Directory | ForEach-Object Name) -join ', ' }
        Invoke-Wb @('git', 'repair')

        Write-Output "`n== 3. The Git of the user (the fake home: $Home18)"
        Invoke-Wb @('git', 'config', 'show')
        Invoke-Wb @('git', 'config', 'set', 'user.email', 'fake@example.com')
        Invoke-Wb @('git', 'config', 'set', 'user.email', 'fake@example.com', '--apply')
        Invoke-Wb @('git', 'config', 'set', 'init.defaultBranch', 'main', '--apply')
        Invoke-Wb @('git', 'ignore', 'add', '.idea/', '--apply')
        Invoke-Wb @('git', 'ignore', 'show')
        Invoke-Wb @('git', 'ssh', 'list')
        Show 'decoy untouched' { (Get-Content "$Home18\.ssh\id_decoy" -Raw).Trim() }
        Show 'backups of the config' { (Get-ChildItem "$Root\data\backup" -Directory | ForEach-Object Name) -join ', ' }
        Invoke-Wb @('git', 'status')
        Invoke-Wb @('doctor') -AllowFail
    }
    'Launch' {
        $exePath = "$Root\bin\wb\Workbench.exe"
        if (Get-Process Workbench -ErrorAction SilentlyContinue) {
            throw 'Workbench.exe is running: quit it from the tray first (a second copy only focuses the first).'
        }
        $cmd = "`"$exePath`" --root `"$Root`" --home `"$Home18`" --user-env-key HKCU\$KeyBase\Environment --system-env-key HKCU\$KeyBase\SystemEnvironment --run-key HKCU\$KeyBase\Run"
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
