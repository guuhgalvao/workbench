<#
.SYNOPSIS
  A fake root that updates Workbench itself (phase 24): real executables, a
  local folder in place of the GitHub releases, a real guardian and a real
  tray, without touching C:\workbench, the real environment or the network.

.DESCRIPTION
  Setup builds Workbench.exe and wb.exe twice (the tags <version>-rc.1 and
  <version>-rc.2, the version of Cargo.toml) and creates, under
  %TEMP%\workbench-tests\phase24:
    - builds\   the executables of each tag (kept: -Rebuild makes them again);
    - hub\      the releases: rc.2, and rc.3, a broken one that brings the
                files of rc.2 and so never answers as rc.3;
    - root\     a root with rc.1, fake registry keys and a copy of the active
                Mailpit of C:\workbench on high ports.

  Scenario THROWS when something is not as expected: a file that was changed is
  refused; rc.1 -> rc.2 with the tray open and Mailpit running, which comes
  back; rc.3 does not answer and rc.2 returns by itself; the rollback to rc.1;
  and rc.1 -> rc.2 again with the tray closed. Nothing may be gone from
  data\backup.

  Launch opens the window of the root ("Workbench (teste)"), to do the same by
  hand in Settings > About. Wb runs wb.exe of the root. Cleanup sends the
  folder to the Recycle Bin and removes the fake keys.

  Only one Workbench runs per user: quit the one in the tray before Scenario
  and Launch. Without -Apply, Setup, Scenario and Cleanup only print what they
  would do. Run them from your own PowerShell: keys written from a shell
  started by the Claude desktop app are not visible to the desktop session.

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
    [string[]]$WbArgs = @(),
    # The real root Mailpit is copied from (only read).
    [string]$RealRoot = 'C:\workbench',
    # Node for the build (20.19 or newer). Default: the one in the PATH.
    [string]$NodeDir = '',
    [switch]$Rebuild,
    [switch]$Apply
)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'

$Repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$Temp = (Get-Item -LiteralPath $env:TEMP).FullName
$Base = Join-Path $Temp 'workbench-tests\phase24'
$Root = Join-Path $Base 'root'
$Hub = Join-Path $Base 'hub'
$Builds = Join-Path $Base 'builds'
$KeyBase = 'Software\WorkbenchTest\phase24'
$Utf8 = New-Object System.Text.UTF8Encoding $false

$m = [regex]::Match([IO.File]::ReadAllText("$Repo\Cargo.toml"), '(?ms)^\[workspace\.package\].*?^version = "([^"]+)"')
if (-not $m.Success) { throw 'the version was not found in Cargo.toml' }
$Version = $m.Groups[1].Value
$Rc1 = "$Version-rc.1"
$Rc2 = "$Version-rc.2"
$Rc3 = "$Version-rc.3"

function Write-Text([string]$Path, [string]$Text) {
    $dir = Split-Path $Path
    if (-not (Test-Path -LiteralPath $dir)) { New-Item -ItemType Directory -Force $dir | Out-Null }
    [IO.File]::WriteAllText($Path, $Text, $Utf8)
}

function Assert([bool]$Ok, [string]$What) {
    if (-not $Ok) { throw "FAILED: $What" }
    Write-Output "  ok: $What"
}

function Get-Sha([string]$Path) { (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant() }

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

# The wb.exe of the root itself: only that one may update it.
function Get-Wb([string[]]$Arguments) {
    $out = Invoke-NativeText { & "$Root\bin\wb\wb.exe" --root $Root --update-dir $Hub --trash-dir "$Base\trash" @Arguments }
    $script:Code = $LASTEXITCODE
    $out
}

function Invoke-Wb([string[]]$Arguments, [switch]$AllowFail) {
    Write-Output "> wb $($Arguments -join ' ')"
    $script:Out = @(Get-Wb $Arguments)
    $script:Out | ForEach-Object { Write-Output "    $_" }
    if ($script:Code -ne 0 -and -not $AllowFail) { throw "wb exited with $($script:Code)" }
}

function Get-Status { ((Get-Wb @('self', 'status', '--json')) -join "`n") | ConvertFrom-Json }

# Only the processes of the fake root: the tray, the guardian, the services.
function Get-Own {
    @(Get-Process -ErrorAction SilentlyContinue | Where-Object {
            $_.Path -and $_.Path.StartsWith("$Root\", [StringComparison]::OrdinalIgnoreCase) })
}

function Stop-Own { Get-Own | Stop-Process -Force -ErrorAction SilentlyContinue }

function Assert-NoOther {
    $other = @(Get-Process Workbench -ErrorAction SilentlyContinue | Where-Object {
            -not $_.Path -or -not $_.Path.StartsWith("$Root\", [StringComparison]::OrdinalIgnoreCase) })
    if ($other.Count) { throw 'Workbench.exe is running: quit it from the tray first (only one runs per user).' }
}

function Wait-For([scriptblock]$Test, [int]$Seconds, [string]$What) {
    $limit = (Get-Date).AddSeconds($Seconds)
    while (-not (& $Test)) {
        if ((Get-Date) -gt $limit) { throw "FAILED: $What ($Seconds s)" }
        Start-Sleep -Milliseconds 300
    }
    Write-Output "  ok: $What"
}

function Test-Port([int]$Port) {
    $c = New-Object Net.Sockets.TcpClient
    try { $c.Connect('127.0.0.1', $Port); $true } catch { $false } finally { $c.Close() }
}

function Invoke-Build([string]$V) {
    $out = Join-Path $Builds $V
    if (-not $Rebuild -and (Test-Path "$out\Workbench.exe") -and (Test-Path "$out\wb.exe")) {
        Write-Output "  $V is already built (-Rebuild makes it again)"
        return
    }
    Write-Output "  building $V"
    $path = $env:PATH
    Push-Location $Repo
    try {
        if ($NodeDir) { $env:PATH = "$NodeDir;$path" }
        $env:WB_RELEASE = "v$V"
        $log = Invoke-NativeText { & npx.cmd tauri build --no-bundle }
        if ($LASTEXITCODE -ne 0) { $log | Select-Object -Last 30; throw 'tauri build failed' }
        $log = Invoke-NativeText { & cargo.exe build --release -p wb }
        if ($LASTEXITCODE -ne 0) { $log | Select-Object -Last 30; throw 'cargo build failed' }
    } finally {
        $env:PATH = $path
        Remove-Item Env:\WB_RELEASE -ErrorAction SilentlyContinue
        Pop-Location
    }
    New-Item -ItemType Directory -Force $out | Out-Null
    Copy-Item "$Repo\target\release\Workbench.exe", "$Repo\target\release\wb.exe" $out -Force
}

# One release: the files of the build $From, under the tag v$V.
function New-Release([string]$V, [string]$From) {
    $dir = Join-Path $Hub "guuhgalvao\workbench\releases\download\v$V"
    $zipDir = Join-Path $Base "zip-$V"
    New-Item -ItemType Directory -Force $dir, "$zipDir\bin\wb" | Out-Null
    Copy-Item "$Builds\$From\Workbench.exe", "$Builds\$From\wb.exe" $dir -Force
    Write-Text "$dir\THIRD-PARTY-NOTICES.txt" "notices of $V`n"
    Copy-Item "$dir\Workbench.exe" $zipDir -Force
    Copy-Item "$dir\wb.exe", "$dir\THIRD-PARTY-NOTICES.txt" "$zipDir\bin\wb" -Force
    Copy-Item "$Repo\LICENSE" "$zipDir\bin\wb\LICENSE.txt" -Force
    Compress-Archive -Path "$zipDir\*" -DestinationPath "$dir\workbench-$V.zip" -Force
    $lines = Get-ChildItem $dir -File | Where-Object { $_.Name -ne 'SHA256SUMS' } | Sort-Object Name |
        ForEach-Object { "$(Get-Sha $_.FullName)  $($_.Name)" }
    Write-Text "$dir\SHA256SUMS" (($lines -join "`n") + "`n")
    $assets = foreach ($name in "workbench-$V.zip", 'SHA256SUMS') {
        [ordered]@{ name = $name; size = (Get-Item "$dir\$name").Length; digest = "sha256:$(Get-Sha "$dir\$name")" }
    }
    [ordered]@{
        tag_name = "v$V"; prerelease = $V.Contains('-'); draft = $false
        published_at = '2026-12-20T12:00:00Z'
        body = "### Features`r`n`r`n- what is new in $V`r`n"; assets = @($assets)
    }
}

switch ($Action) {
    'Setup' {
        Write-Output "Build $Rc1 and $Rc2 (in target\release) and create $Base, with the keys HKCU\$KeyBase."
        if (-not $Apply) { Write-Output 'Simulation: nothing was created. Run again with -Apply.'; return }
        if (Test-Path -LiteralPath $Root) { throw "$Root already exists: run Cleanup first." }
        Invoke-Build $Rc1
        Invoke-Build $Rc2
        $rows = @((New-Release $Rc3 $Rc2), (New-Release $Rc2 $Rc2))
        Write-Text "$Hub\repos\guuhgalvao\workbench\releases\index.json" (ConvertTo-Json $rows -Depth 6)

        New-Item -ItemType Directory -Force "$Root\bin\wb", "$Root\etc\php", "$Base\trash" | Out-Null
        Copy-Item "$Builds\$Rc1\Workbench.exe" $Root
        Copy-Item "$Builds\$Rc1\wb.exe" "$Root\bin\wb"
        Copy-Item "$Repo\docs\spec\profile.json" "$Root\etc\php\profile.json"
        $key = $KeyBase.Replace('\', '\\')
        Write-Text "$Root\etc\test-root.json" "{`n  `"userEnvKey`": `"$key\\Environment`",`n  `"systemEnvKey`": `"$key\\SystemEnvironment`",`n  `"runKey`": `"$key\\Run`"`n}`n"
        foreach ($sub in 'Environment', 'SystemEnvironment', 'Run') {
            [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$KeyBase\$sub").Close()
        }
        Write-Text "$Root\data\settings.json" "{`n  `"schemaVersion`": 1,`n  `"services`": {`n    `"mailpit`": { `"autostart`": false, `"smtpPort`": 47025, `"httpPort`": 47825 }`n  },`n  `"dns`": { `"enabled`": false, `"address`": `"127.0.0.1`", `"port`": 47053 },`n  `"update`": { `"auto`": false, `"channel`": `"pre`" }`n}`n"
        $link = Get-Item -LiteralPath "$RealRoot\bin\mailpit\current" -Force -ErrorAction SilentlyContinue
        if (-not $link -or -not $link.LinkType) { throw 'Setup needs a Mailpit installed in the real root (only read).' }
        $dir = @($link.Target)[0]
        $leaf = Split-Path $dir -Leaf
        Copy-Item -LiteralPath $dir "$Root\bin\mailpit\$leaf" -Recurse
        New-Item -ItemType Junction -Path "$Root\bin\mailpit\current" -Target "$Root\bin\mailpit\$leaf" | Out-Null
        Write-Output "Done: $Root. Next: -Action Scenario -Apply, or -Action Launch."
    }
    'Scenario' {
        Write-Output "Update the fake root: $Rc1 -> $Rc2, the broken $Rc3, the rollback, and again with the tray closed."
        if (-not $Apply) { Write-Output 'Simulation: nothing ran. Run again with -Apply.'; return }
        if (-not (Test-Path "$Root\Workbench.exe")) { throw 'Run Setup first.' }
        Assert-NoOther
        try {
            $s = Get-Status
            Assert ($s.current -eq $Rc1) "the root starts at $Rc1"
            Invoke-Wb @('self', 'status', '--refresh')
            $s = Get-Status
            Assert ($s.available.version -eq $Rc3) 'the newest release is offered'
            Invoke-Wb @('self', 'update', $Rc2)
            Assert (-not (Test-Path "$Root\data\backup")) 'a simulation writes nothing'

            Write-Output '--- a file that was changed on the way'
            $zip = "$Hub\guuhgalvao\workbench\releases\download\v$Rc2\workbench-$Rc2.zip"
            $good = [IO.File]::ReadAllBytes($zip)
            $bad = [byte[]]$good.Clone()
            $bad[$bad.Length / 2] = $bad[$bad.Length / 2] -bxor 1
            [IO.File]::WriteAllBytes($zip, $bad)
            Invoke-Wb @('self', 'update', $Rc2, '--apply') -AllowFail
            [IO.File]::WriteAllBytes($zip, $good)
            Assert ($script:Code -ne 0) 'it is refused'
            Assert ((Get-Sha "$Root\Workbench.exe") -eq (Get-Sha "$Builds\$Rc1\Workbench.exe")) 'and the Workbench is the same'

            Write-Output "--- $Rc1 -> $Rc2, with the tray open and Mailpit running"
            Invoke-Wb @('service', 'start', 'mailpit')
            Wait-For { Test-Port 47825 } 20 'Mailpit answers'
            Invoke-Wb @('self', 'update', $Rc2, '--apply')
            Assert ((Get-Status).current -eq $Rc2) "wb is $Rc2"
            Assert ((Get-Sha "$Root\Workbench.exe") -eq (Get-Sha "$Builds\$Rc2\Workbench.exe")) "Workbench.exe is the one of $Rc2"
            Wait-For { Test-Port 47825 } 60 'Mailpit came back by itself'
            $backup = @(Get-ChildItem "$Root\data\backup" -Directory | Where-Object { $_.Name -like '*-update*' })
            Assert ($backup.Count -eq 1 -and (Get-Sha "$($backup[0].FullName)\Workbench.exe") -eq (Get-Sha "$Builds\$Rc1\Workbench.exe")) "data\backup has the $Rc1"
            Wait-For { -not (Test-Path "$Root\tmp\staging\self-update.json") } 30 'the journal was put away'

            Write-Output "--- $Rc3 does not answer as $Rc3"
            Invoke-Wb @('self', 'update', $Rc3, '--apply') -AllowFail
            Assert ($script:Code -ne 0) 'the update ends as undone'
            Assert ((Get-Status).current -eq $Rc2) "wb is $Rc2 again"
            Assert ((Get-Sha "$Root\Workbench.exe") -eq (Get-Sha "$Builds\$Rc2\Workbench.exe")) 'Workbench.exe too'
            Wait-For { Test-Port 47825 } 60 'Mailpit came back by itself'
            # The guardian shows a message and waits for someone to close it.
            Get-Own | Where-Object { $_.Path -like "$Root\data\backup\*" } | Stop-Process -Force
            Wait-For { -not (Test-Path "$Root\tmp\staging\self-update.json") } 30 'the journal was put away'

            Write-Output '--- the rollback'
            Invoke-Wb @('self', 'rollback', '--apply')
            Assert ((Get-Status).current -eq $Rc1) "wb is $Rc1"
            Wait-For { Test-Port 47825 } 60 'Mailpit came back by itself'
            Wait-For { -not (Test-Path "$Root\tmp\staging\self-update.json") } 30 'the journal was put away'

            Write-Output '--- the same update with the tray closed'
            Stop-Own
            Wait-For { @(Get-Own).Count -eq 0 } 20 'the tray is closed'
            Invoke-Wb @('self', 'update', $Rc2, '--apply')
            Assert ((Get-Status).current -eq $Rc2) "wb is $Rc2"
            Wait-For { @(Get-Own | Where-Object { $_.Path -eq "$Root\Workbench.exe" }).Count -eq 1 } 30 'one tray is open'

            $kept = @(Get-ChildItem "$Root\data\backup" -Directory | Where-Object { $_.Name -like '*-update*' })
            Assert ($kept.Count -eq 4) 'the executables of every swap are in data\backup'
            foreach ($d in $kept) {
                if (-not (Test-Path "$($d.FullName)\Workbench.exe")) { throw "FAILED: $($d.Name) has no Workbench.exe" }
            }
            Write-Output 'All as expected.'
        } finally { Stop-Own }
    }
    'Launch' {
        Assert-NoOther
        $cmd = "`"$Root\Workbench.exe`" --root `"$Root`" --update-dir `"$Hub`""
        Write-Output $cmd
        $r = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = $cmd; CurrentDirectory = $Root }
        if ($r.ReturnValue -ne 0) { throw "Win32_Process.Create returned $($r.ReturnValue)" }
    }
    'Wb' {
        Invoke-Wb $WbArgs -AllowFail
        exit $script:Code
    }
    'Cleanup' {
        Write-Output "Close what runs from $Root, send $Base to the Recycle Bin (the junction is removed first, as a link) and remove HKCU\$KeyBase."
        if (-not $Apply) { Write-Output 'Simulation: nothing was removed. Run again with -Apply.'; return }
        if (-not $Base.StartsWith("$Temp\workbench-tests\", [StringComparison]::OrdinalIgnoreCase)) { throw "$Base is not a test folder" }
        Stop-Own
        Wait-For { @(Get-Own).Count -eq 0 } 20 'nothing runs from the root'
        if (Test-Path -LiteralPath $Base) {
            $link = "$Root\bin\mailpit\current"
            if (Test-Path -LiteralPath $link) { [IO.Directory]::Delete($link) }
            Add-Type -AssemblyName Microsoft.VisualBasic
            [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory($Base, 'OnlyErrorDialogs', 'SendToRecycleBin')
        }
        $parent = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\WorkbenchTest', $true)
        if ($null -ne $parent) {
            $parent.DeleteSubKeyTree('phase24', $false)
            $empty = $parent.SubKeyCount -eq 0 -and $parent.ValueCount -eq 0
            $parent.Close()
            if ($empty) { [Microsoft.Win32.Registry]::CurrentUser.DeleteSubKey('Software\WorkbenchTest', $false) }
        }
        Write-Output 'Done.'
    }
}
