<#
.SYNOPSIS
  Fake Workbench root for the phase 25 tests (the managed CLIs: GitHub CLI,
  flyctl and kubectl), with the real downloads, without touching
  C:\workbench, the real environment or the configuration of any CLI of
  this PC.

.DESCRIPTION
  Setup creates %TEMP%\workbench-tests\phase25\root with:
    - bin\wb (wb.exe, and Workbench.exe when there is one), tmp, data;
    - home\: the configuration of the CLIs for the runs of the scenario
      (GH_CONFIG_DIR, KUBECONFIG with a fake context, FLY_CONFIG_DIR), so
      that the real ones of this PC are never read;
    - ..\desktop\bin, beside the root: a fake kubectl.exe on the fake system
      PATH (as the one of Docker Desktop), found before the one of Workbench;
    - ..\fly\bin: a fake flyctl.exe at the end of the fake user PATH (as the
      one of %USERPROFILE%\.fly\bin), found after it;
    - fake registry keys HKCU\Software\WorkbenchTest\phase25\{Environment,
      SystemEnvironment,Run}.
  The downloads of %TEMP%\workbench-tests\clis25-real are reused when there.

  Scenario runs the acceptance criteria of phase 25 for the CLIs with wb.exe:
    1. available and install of the three (REAL downloads: github.com for gh,
       about 15 MB, and flyctl, about 55 MB; dl.k8s.io for kubectl, about
       60 MB), each checked by its SHA-256, gh also by its signature; the
       signature of each program is printed;
    2. an update of gh from an "old" folder (a second download of gh);
    3. integrate: the PATH entries and the variables; list --run; the doctor
       (cli-shadowed, cli-other-copy, then cli-modified after a change of
       flyctl.exe, as its own update would do); the account of kubectl (the
       fake context; gh and flyctl go to the network and are not asked);
    4. remove of kubectl, then disconnect.
  It refuses a root outside %TEMP%\workbench-tests.

  Launch starts Workbench.exe against the root and the keys (quit the tray
  Workbench first: a second copy only focuses the first).
  Wb runs wb.exe against the root and the keys.
  Cleanup sends %TEMP%\workbench-tests\phase25 to the Recycle Bin and
  removes the fake keys.

  Without -Apply, Setup, Scenario and Cleanup only print what they would do.
  Run Setup and Launch from your own PowerShell: keys written from a shell
  started by the Claude desktop app are not visible to the Workbench of the
  desktop session (phase 4 report, 4.7).

.EXAMPLE
  .\fake-root.ps1 -Action Setup -Apply
  .\fake-root.ps1 -Action Scenario -Apply
  .\fake-root.ps1 -Action Launch
  .\fake-root.ps1 -Action Wb -WbArgs cli,list,--run
  .\fake-root.ps1 -Action Cleanup -Apply
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidateSet('Setup', 'Scenario', 'Launch', 'Wb', 'Cleanup')]
    [string]$Action,
    # Default: target\release\Workbench.exe of this repository (optional).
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
$Base = Join-Path $Temp 'workbench-tests\phase25'
$Root = Join-Path $Base 'root'
$Home25 = Join-Path $Root 'home'
$Desktop = Join-Path $Base 'desktop\bin'
$Fly = Join-Path $Base 'fly\bin'
$KeyBase = 'Software\WorkbenchTest\phase25'
$Reuse = Join-Path $Temp 'workbench-tests\clis25-real\root\data\downloads'
$Utf8 = New-Object System.Text.UTF8Encoding $false
$Clis = 'gh', 'flyctl', 'kubectl'

function Get-KeyArgs {
    @('--root', $Root, '--user-env-key', "HKCU\$KeyBase\Environment", '--system-env-key', "HKCU\$KeyBase\SystemEnvironment", '--run-key', "HKCU\$KeyBase\Run", '--trash-dir', "$Root\trash")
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

# The configuration of the CLIs of the runs: the fake one, never the real
# one. Only for the call: the variables of the session are put back after.
$CliHome = [ordered]@{
    GH_CONFIG_DIR  = "$Home25\gh"
    FLY_CONFIG_DIR = "$Home25\fly"
    KUBECONFIG     = "$Home25\kube\config"
}

function Invoke-Wb([string[]]$WbArguments, [switch]$AllowFail) {
    $wbPath = (Resolve-Path $WbExe).Path
    Write-Output "> wb $($WbArguments -join ' ')"
    $keyArgs = Get-KeyArgs
    $saved = @{}
    foreach ($n in $CliHome.Keys) { $saved[$n] = [Environment]::GetEnvironmentVariable($n, 'Process') }
    try {
        foreach ($n in $CliHome.Keys) { [Environment]::SetEnvironmentVariable($n, $CliHome[$n], 'Process') }
        $out = Invoke-NativeText { & $wbPath @keyArgs @WbArguments }
        $code = $LASTEXITCODE
    } finally {
        foreach ($n in $CliHome.Keys) { [Environment]::SetEnvironmentVariable($n, $saved[$n], 'Process') }
    }
    $out | ForEach-Object { Write-Output "  $_" }
    if ($code -ne 0 -and -not $AllowFail) { throw "wb exited with $code" }
}

# The same, only the lines that match.
function Select-Wb([string]$Pattern, [string[]]$WbArguments) {
    Invoke-Wb $WbArguments -AllowFail | Where-Object { $_ -like '> wb *' -or $_ -match $Pattern }
}

function Get-Folder([string]$Id) {
    $c = "$Root\bin\$Id\current"
    if (-not (Test-Path -LiteralPath $c)) { return $null }
    @((Get-Item -LiteralPath $c -Force).Target)[0]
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
        $userPath = @("$Root\bin\wb", 'C:\Users\fake\bin', $Fly) -join ';'
        $systemPath = "C:\Windows\System32;C:\Windows;$Desktop"
        Write-Output "Folder: $Root"
        Write-Output '  bin\wb (wb.exe, Workbench.exe), tmp, data, home (the configuration of the CLIs, fake)'
        Write-Output "  $Desktop\kubectl.exe and $Fly\flyctl.exe (fake copies)"
        Write-Output "Keys: HKCU\$KeyBase"
        Write-Output "  Environment\Path       = $userPath"
        Write-Output "  SystemEnvironment\Path = $systemPath"
        if (-not $Apply) { Write-Output 'Simulation: nothing was written. Run again with -Apply.'; return }
        if (Test-Path $Base) { throw "$Base already exists: run Cleanup first." }
        New-Item -ItemType Directory -Force "$Root\bin\wb", "$Root\tmp", "$Root\data", "$Root\trash", "$Home25\gh", "$Home25\fly" | Out-Null
        Copy-Item (Resolve-Path $WbExe).Path "$Root\bin\wb\wb.exe"
        if (Test-Path -LiteralPath $Exe) { Copy-Item (Resolve-Path $Exe).Path "$Root\bin\wb\Workbench.exe" }
        Write-Text "$Root\data\settings.json" "{`n  `"schemaVersion`": 1,`n  `"accent`": `"brand`"`n}`n"
        Write-Text "$Home25\kube\config" "apiVersion: v1`nkind: Config`nclusters:`n- name: test-cluster`n  cluster:`n    server: https://127.0.0.1:6443`ncontexts:`n- name: test-context`n  context:`n    cluster: test-cluster`n    user: test-user`ncurrent-context: test-context`nusers:`n- name: test-user`n  user: {}`n"
        Write-Text "$Desktop\kubectl.exe" 'a fake kubectl (not a program)'
        Write-Text "$Fly\flyctl.exe" 'a fake flyctl (not a program)'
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
        Write-Output "Root: $Root (real downloads: gh and flyctl from github.com, kubectl from dl.k8s.io, about 130 MB)"
        Write-Output '  1. available and install of the three, the signatures'
        Write-Output '  2. an update of gh from an "old" folder'
        Write-Output '  3. integrate, list --run, the doctor, the account of kubectl'
        Write-Output '  4. remove of kubectl, disconnect'
        if (-not $Apply) { Write-Output 'Simulation: nothing was run. Run again with -Apply.'; return }
        if (-not (Test-Path $Root)) { throw "$Root does not exist: run Setup first." }
        if (-not $Root.StartsWith((Join-Path $Temp 'workbench-tests') + '\')) { throw "Unexpected folder: $Root" }

        Write-Output "`n== 1. Install"
        Invoke-Wb @('cli', 'list')
        foreach ($id in $Clis) {
            # The three newest (kubectl has no dates).
            @(Select-Wb '^\s*\d+\.\d+\.\d+|error' @('cli', 'available', $id)) | Select-Object -First 4
            if (-not (Get-Folder $id)) { Invoke-Wb @('cli', 'install', $id, '--apply') }
        }
        foreach ($id in $Clis) {
            $dir = Get-Folder $id
            $exe = @(Get-ChildItem -LiteralPath $dir -Recurse -Filter "$(if ($id -eq 'flyctl') { 'flyctl' } else { $id }).exe" -File)[0].FullName
            $s = Get-AuthenticodeSignature -LiteralPath $exe
            $by = if ($s.SignerCertificate) { $s.SignerCertificate.Subject -replace ',.*$', '' } else { '-' }
            Write-Output "  $id`: $(Split-Path $dir -Leaf), signature $($s.Status) $by, sealed: $(Test-Path -LiteralPath (Join-Path (Split-Path $exe) 'workbench-exe.sha256'))"
        }
        Write-Output "  fly.exe beside flyctl.exe: $(Test-Path -LiteralPath (Join-Path (Get-Folder 'flyctl') 'fly.exe'))"
        $left = @(Get-ChildItem -LiteralPath "$Root\data\downloads" -Recurse -File -ErrorAction SilentlyContinue | Where-Object { $_.Extension -in '.zip', '.exe' })
        Write-Output "  packages left in data\downloads: $($left.Count)"
        Invoke-Wb @('cli', 'install', 'gh', '--apply') -AllowFail

        Write-Output "`n== 2. An update of gh from an `"old`" folder"
        $now = Get-Folder 'gh'
        $old = Join-Path (Split-Path $now) 'gh-2.0.0-win-x64'
        [System.IO.Directory]::Delete("$Root\bin\gh\current")
        Rename-Item -LiteralPath $now -NewName (Split-Path $old -Leaf)
        Invoke-NativeText { cmd /c mklink /J "$Root\bin\gh\current" $old } | Out-Null
        Invoke-Wb @('cli', 'update', 'gh')
        Invoke-Wb @('cli', 'update', 'gh', '--apply')
        Write-Output "  bin\gh now: $(@(Get-ChildItem -LiteralPath "$Root\bin\gh" -Directory | ForEach-Object Name) -join ', ')"
        Write-Output "  in the Recycle Bin of the test root: $(@(Get-ChildItem -LiteralPath "$Root\trash" -Directory | ForEach-Object Name) -join ', ')"

        Write-Output "`n== 3. integrate, list, the doctor, the account"
        Invoke-Wb @('integrate', '--apply')
        Write-Output "  Environment\Path = $(Get-Value 'Environment' 'Path')"
        foreach ($v in 'GH_NO_UPDATE_NOTIFIER', 'FLY_NO_UPDATE_CHECK') { Write-Output "  $v = $(Get-Value 'Environment' $v)" }
        Invoke-Wb @('cli', 'list', '--run')
        Select-Wb 'cli-|kubectl|flyctl|gh' @('doctor')
        $flyExe = Join-Path (Get-Folder 'flyctl') 'flyctl.exe'
        $saved = "$Root\tmp\flyctl.exe.saved"
        Copy-Item -LiteralPath $flyExe $saved
        [System.IO.File]::AppendAllText($flyExe, 'changed', $Utf8)
        Select-Wb 'cli-modified|changed after' @('doctor')
        Copy-Item -LiteralPath $saved $flyExe -Force
        Invoke-Wb @('cli', 'account', 'kubectl')
        Invoke-Wb @('cli', 'account', 'gh')
        Invoke-Wb @('cli', 'account', 'flyctl')

        Write-Output "`n== 4. remove, disconnect"
        Invoke-Wb @('cli', 'remove', 'kubectl')
        Invoke-Wb @('cli', 'remove', 'kubectl', '--apply')
        Write-Output "  bin\kubectl: $(@(Get-ChildItem -LiteralPath "$Root\bin\kubectl" -Force -ErrorAction SilentlyContinue | ForEach-Object Name) -join ', ')"
        Invoke-Wb @('integrate')
        Invoke-Wb @('disconnect', '--apply') -AllowFail
        Write-Output "  Environment\Path = $(Get-Value 'Environment' 'Path')"
        foreach ($v in 'GH_NO_UPDATE_NOTIFIER', 'FLY_NO_UPDATE_CHECK') { Write-Output "  $v = $(Get-Value 'Environment' $v)" }
    }
    'Launch' {
        $exePath = "$Root\bin\wb\Workbench.exe"
        if (-not (Test-Path -LiteralPath $exePath)) { throw "$exePath does not exist: build it and run Setup again." }
        if (Get-Process Workbench -ErrorAction SilentlyContinue) {
            throw 'Workbench.exe is running: quit it from the tray first (a second copy only focuses the first).'
        }
        $cmd = "`"$exePath`" --root `"$Root`" --user-env-key HKCU\$KeyBase\Environment --system-env-key HKCU\$KeyBase\SystemEnvironment --run-key HKCU\$KeyBase\Run"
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
