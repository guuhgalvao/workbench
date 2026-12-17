<#
.SYNOPSIS
  Fake Workbench root for the phase 20 tests (the Temurin JDK, JAVA_HOME, the
  Java projects and the Android SDK checks), with real downloads from
  Adoptium, without touching C:\workbench\bin, the real environment, the real
  profile, the real Gradle folder, the real Android SDK or the Java of this PC.

.DESCRIPTION
  Setup creates %TEMP%\workbench-tests\phase20 with:
    - bin\wb (wb.exe and Workbench.exe copied), tmp, data, www and apps;
    - home\: the fake user profile, and gradle\: the fake GRADLE_USER_HOME;
    - system-jdk\: a fake Java of the system (empty java.exe and a release
      file), and sdk\: a fake Android SDK (empty folders and an empty adb.exe);
    - one project of each kind in apps\ (see below);
    - fake registry keys HKCU\Software\WorkbenchTest\phase20\{Environment,
      SystemEnvironment,Run}, with the system PATH and JAVA_HOME written as
      the Temurin MSI writes them (a doubled and a trailing backslash).
  The downloads of %TEMP%\workbench-tests\java-real are reused when there.

  Scenario runs the acceptance criteria of phase 20 with wb.exe (REAL
  downloads: JDK 17 and 25, about 320 MB):
    1. available, install of the two lines (SHA-256 of the Adoptium API and
       the Authenticode signature), list, an update from an "old" folder;
    2. use, integrate, JAVA_HOME, java -version, javac and java through the
       junction, the refusal to remove a JDK that is running;
    3. the projects: wb java which, wb java env, wb project list, the doctor;
       no file of any project changes (the hash before and after);
    4. java-system-ADMIN.ps1 against the fake keys: simulation, -Apply, -Undo;
    5. disconnect.

  Launch starts Workbench.exe against the root, the keys and the fake home
  (quit the tray Workbench first: a second copy only focuses the first).
  Wb runs wb.exe against the root, the keys and the fake home.
  Cleanup sends the root to the Recycle Bin and removes the fake keys.

  Without -Apply, Setup, Scenario and Cleanup only print what they would do.
  Run Setup and Launch from your own PowerShell: keys written from a shell
  started by the Claude desktop app are not visible to the Workbench of the
  desktop session (phase 4 report, 4.7).

  The projects (apps\):
    j-file         .java-version 21 + build.gradle
    j-sdkman       .sdkmanrc java=17.0.9-tem + pom.xml
    j-asdf         .tool-versions java temurin-11.0.22+7 + settings.gradle
    j-toolchain    Gradle toolchain 25 (Kotlin DSL)
    j-compat       sourceCompatibility 11
    j-agp          an explicit Android Gradle plugin 8
    expo-app       react-native 0.88 + android\ with the Gradle 9.4.1 wrapper
    j-oldgradle    the Gradle 7.2 wrapper, which a JDK 17 cannot run

  The fake keys also carry a JAVA_TOOL_OPTIONS and an ANDROID_SDK_ROOT that
  differs from ANDROID_HOME, for the doctor to report.

.EXAMPLE
  .\fake-root.ps1 -Action Setup -Apply
  .\fake-root.ps1 -Action Scenario -Apply
  .\fake-root.ps1 -Action Launch
  .\fake-root.ps1 -Action Wb -WbArgs java,list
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
$Root = Join-Path $Temp 'workbench-tests\phase20'
$Home20 = Join-Path $Root 'home'
$KeyBase = 'Software\WorkbenchTest\phase20'
$Reuse = Join-Path $Temp 'workbench-tests\java-real\data\downloads'
$SystemJdk = Join-Path $Root 'system-jdk\Eclipse Adoptium\jdk-17.0.20.101-hotspot'
$Sdk = Join-Path $Root 'sdk'
$Utf8 = New-Object System.Text.UTF8Encoding $false

function Get-KeyArgs {
    @('--root', $Root, '--home', $Home20, '--user-env-key', "HKCU\$KeyBase\Environment", '--system-env-key', "HKCU\$KeyBase\SystemEnvironment", '--run-key', "HKCU\$KeyBase\Run", '--trash-dir', "$Root\trash")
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

function Show([string]$Label, [scriptblock]$Block) {
    $out = (Invoke-NativeText $Block | Out-String).Trim()
    Write-Output ("  {0,-30} {1}" -f $Label, ($out -replace "`r?`n", ' | '))
}

# The environment a Java of the scenario runs in: the fake profile and Gradle
# folder, and no variable that changes the JVM.
function Use-FakeEnvironment([scriptblock]$Block) {
    $names = 'HOME', 'USERPROFILE', 'JAVA_HOME', 'GRADLE_USER_HOME', 'ANDROID_USER_HOME', 'JAVA_TOOL_OPTIONS', '_JAVA_OPTIONS', 'JDK_JAVA_OPTIONS', 'Path'
    $saved = @{}
    foreach ($n in $names) { $saved[$n] = [Environment]::GetEnvironmentVariable($n, 'Process') }
    try {
        $env:HOME = $Home20
        $env:USERPROFILE = $Home20
        $env:JAVA_HOME = "$Root\bin\java\current"
        $env:GRADLE_USER_HOME = "$Root\gradle"
        $env:ANDROID_USER_HOME = "$Home20\.android"
        foreach ($n in 'JAVA_TOOL_OPTIONS', '_JAVA_OPTIONS', 'JDK_JAVA_OPTIONS') { [Environment]::SetEnvironmentVariable($n, $null, 'Process') }
        $env:Path = "$Root\bin\java\current\bin;C:\Windows\System32;C:\Windows"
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

# The Java of the real system environment, only read: the scenario must not
# change it.
function Get-RealSystemJava {
    $k = [Microsoft.Win32.Registry]::LocalMachine.OpenSubKey('SYSTEM\CurrentControlSet\Control\Session Manager\Environment')
    try {
        $raw = [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames
        "$($k.GetValue('Path', '', $raw))|$($k.GetValue('JAVA_HOME', '', $raw))"
    } finally { $k.Close() }
}

function New-Projects {
    Write-Text "$Root\apps\j-file\.java-version" "21`n"
    Write-Text "$Root\apps\j-file\build.gradle" "plugins { id 'java' }`n"
    Write-Text "$Root\apps\j-sdkman\.sdkmanrc" "java=17.0.9-tem`n"
    Write-Text "$Root\apps\j-sdkman\pom.xml" "<project/>`n"
    Write-Text "$Root\apps\j-asdf\.tool-versions" "nodejs 24.1.0`njava temurin-11.0.22+7`n"
    Write-Text "$Root\apps\j-asdf\settings.gradle" "rootProject.name = 'j-asdf'`n"
    Write-Text "$Root\apps\j-toolchain\build.gradle.kts" "plugins { java }`njava { toolchain { languageVersion.set(JavaLanguageVersion.of(25)) } }`n"
    Write-Text "$Root\apps\j-compat\build.gradle" "plugins { id 'java' }`njava { sourceCompatibility = JavaVersion.VERSION_11 }`n"
    Write-Text "$Root\apps\j-agp\build.gradle" "buildscript { dependencies { classpath('com.android.tools.build:gradle:8.9.1') } }`n"
    Write-Text "$Root\apps\expo-app\package.json" "{`n  `"name`": `"expo-app`",`n  `"dependencies`": { `"expo`": `"~58.0.0`", `"react-native`": `"0.88.1`" }`n}`n"
    Write-Text "$Root\apps\expo-app\android\settings.gradle" "rootProject.name = 'expo-app'`n"
    Write-Text "$Root\apps\expo-app\android\gradle\wrapper\gradle-wrapper.properties" "distributionUrl=https\://services.gradle.org/distributions/gradle-9.4.1-bin.zip`n"
    Write-Text "$Root\apps\expo-app\android\local.properties" "sdk.dir=C\:\\another\\sdk`n"
    Write-Text "$Root\apps\j-oldgradle\build.gradle" "plugins { id 'java' }`n"
    Write-Text "$Root\apps\j-oldgradle\gradle\wrapper\gradle-wrapper.properties" "distributionUrl=https\://services.gradle.org/distributions/gradle-7.2-bin.zip`n"
}

function Get-Jdk([int]$Line) {
    Get-ChildItem "$Root\bin\java" -Directory -Filter "jdk-$Line.*" -ErrorAction SilentlyContinue | Select-Object -First 1
}

switch ($Action) {
    'Setup' {
        $userPath = @("$Root\bin\wb", 'C:\Users\fake\bin') -join ';'
        # The Java of the system comes first, written as the MSI writes it.
        $systemPath = "$SystemJdk\\bin;C:\Windows\System32;C:\Windows;$Sdk\platform-tools"
        Write-Output "Folder: $Root"
        Write-Output '  bin\wb (wb.exe, Workbench.exe), tmp, data, www, apps (8 projects), home, gradle'
        Write-Output '  system-jdk (a fake Java of the system) and sdk (a fake Android SDK), all empty files'
        Write-Output "Keys: HKCU\$KeyBase"
        Write-Output "  Environment\Path       = $userPath"
        Write-Output "  SystemEnvironment\Path = $systemPath"
        Write-Output "  SystemEnvironment\JAVA_HOME = $SystemJdk\"
        Write-Output "  SystemEnvironment\ANDROID_HOME = $Sdk, ANDROID_SDK_ROOT = $Sdk-old"
        Write-Output "  Environment\JAVA_TOOL_OPTIONS  = -Dfile.encoding=UTF-8"
        if (-not $Apply) { Write-Output 'Simulation: nothing was written. Run again with -Apply.'; return }
        if (Test-Path $Root) { throw "$Root already exists: run Cleanup first." }
        New-Item -ItemType Directory -Force "$Root\bin\wb", "$Root\tmp", "$Root\data", "$Root\www", "$Root\apps", $Home20, "$Root\gradle\wrapper\dists\gradle-9.4.1-bin" | Out-Null
        Copy-Item (Resolve-Path $WbExe).Path "$Root\bin\wb\wb.exe"
        Copy-Item (Resolve-Path $Exe).Path "$Root\bin\wb\Workbench.exe"
        Write-Text "$SystemJdk\bin\java.exe" ''
        Write-Text "$SystemJdk\release" "JAVA_VERSION=`"17.0.20.1`"`n"
        Write-Text "$Sdk\platform-tools\adb.exe" ''
        New-Item -ItemType Directory -Force "$Sdk\platforms\android-36", "$Sdk\build-tools\36.0.0", "$Sdk\cmdline-tools\latest\bin" | Out-Null
        Write-Text "$Root\data\settings.json" "{`n  `"schemaVersion`": 1,`n  `"accent`": `"brand`"`n}`n"
        New-Projects
        if (Test-Path -LiteralPath $Reuse) {
            Write-Output "  copying the downloads of $Reuse"
            Copy-Item -LiteralPath $Reuse -Destination "$Root\data\downloads" -Recurse
        }
        Set-Value 'Environment' 'Path' $userPath 'ExpandString'
        Set-Value 'SystemEnvironment' 'Path' $systemPath 'ExpandString'
        Set-Value 'SystemEnvironment' 'JAVA_HOME' "$SystemJdk\"
        Set-Value 'SystemEnvironment' 'ANDROID_HOME' $Sdk
        Set-Value 'SystemEnvironment' 'ANDROID_SDK_ROOT' "$Sdk-old"
        Set-Value 'Environment' 'JAVA_TOOL_OPTIONS' '-Dfile.encoding=UTF-8'
        [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$KeyBase\Run").Close()
        Write-Output 'Done.'
    }
    'Scenario' {
        Write-Output "Root: $Root (real downloads: JDK 17 and 25 from Adoptium, about 320 MB)"
        Write-Output '  1. available, install, list, an update from an "old" folder'
        Write-Output '  2. use, integrate, JAVA_HOME, java and javac, no removal of a running JDK'
        Write-Output '  3. the projects, wb java which and env, the doctor, no file changes'
        Write-Output '  4. java-system-ADMIN.ps1 against the fake keys'
        Write-Output '  5. disconnect'
        if (-not $Apply) { Write-Output 'Simulation: nothing was run. Run again with -Apply.'; return }
        if (-not (Test-Path $Root)) { throw "$Root does not exist: run Setup first." }
        $realBefore = Get-RealSystemJava

        Write-Output "`n== 1. The JDK"
        Invoke-Wb @('java', 'available')
        Invoke-Wb @('java', 'available', '--all')
        foreach ($line in 17, 25) {
            if (-not (Get-Jdk $line)) { Invoke-Wb @('java', 'install', "$line", '--apply') }
        }
        Invoke-Wb @('java', 'list')
        $jdk17 = Get-Jdk 17
        Write-Output "  renaming $($jdk17.Name) to jdk-17.0.1-win-x64, an older version for the update"
        Rename-Item -LiteralPath $jdk17.FullName -NewName 'jdk-17.0.1-win-x64'
        Invoke-Wb @('java', 'update', '17.0.1')
        Invoke-Wb @('java', 'update', '17.0.1', '--apply')
        Invoke-Wb @('java', 'list')

        Write-Output "`n== 2. JAVA_HOME and the tools through the junction"
        $v17 = (Get-Jdk 17).Name -replace '^jdk-|-win-x64$', ''
        $v25 = (Get-Jdk 25).Name -replace '^jdk-|-win-x64$', ''
        Invoke-Wb @('java', 'use', '25')
        Invoke-Wb @('integrate', '--apply') -AllowFail
        Write-Output "  Environment\JAVA_HOME = $(Get-Value 'Environment' 'JAVA_HOME')"
        Write-Output "  Environment\Path      = $(Get-Value 'Environment' 'Path')"
        Write-Output '  a JAVA_HOME of another owner is only replaced with --replace:'
        Set-Value 'Environment' 'JAVA_HOME' $SystemJdk
        Invoke-Wb @('doctor') -AllowFail
        Invoke-Wb @('integrate', '--apply') -AllowFail
        Write-Output "  Environment\JAVA_HOME = $(Get-Value 'Environment' 'JAVA_HOME')"
        Invoke-Wb @('integrate', '--apply', '--replace', 'JAVA_HOME') -AllowFail
        Write-Output "  Environment\JAVA_HOME = $(Get-Value 'Environment' 'JAVA_HOME')"
        $work = "$Root\tmp\hello"
        Write-Text "$work\Hello.java" "public class Hello { public static void main(String[] a) { System.out.println(`"hello from `" + System.getProperty(`"java.version`")); } }`n"
        Write-Text "$work\Sleep.java" "public class Sleep { public static void main(String[] a) throws Exception { Thread.sleep(60000); } }`n"
        Use-FakeEnvironment {
            Push-Location $work
            try {
                Show 'java -version' { java -version }
                Show 'javac' { javac Hello.java Sleep.java }
                Show 'java Hello' { java -cp . Hello }
            } finally { Pop-Location }
        }
        $running = Start-Process -FilePath "$Root\bin\java\jdk-$v25-win-x64\bin\java.exe" -ArgumentList '-cp', "`"$work`"", 'Sleep' -WindowStyle Hidden -PassThru
        try {
            Start-Sleep -Seconds 2
            Invoke-Wb @('java', 'use', '17')
            Invoke-Wb @('java', 'remove', $v25, '--apply') -AllowFail
            Invoke-Wb @('doctor') -AllowFail
        } finally { Stop-Process -Id $running.Id -Force -ErrorAction SilentlyContinue }

        Write-Output "`n== 3. The projects and the PC (nothing is written in the projects)"
        $before = Get-ProjectHashes
        foreach ($p in 'j-file', 'j-sdkman', 'j-asdf', 'j-toolchain', 'j-compat', 'j-agp', 'expo-app', 'j-oldgradle') {
            Invoke-Wb @('java', 'which', "$Root\apps\$p")
        }
        Invoke-Wb @('project', 'list')
        Write-Output '  the pending items of each project (wb project list --json):'
        $wbPath = (Resolve-Path $WbExe).Path
        $keyArgs = Get-KeyArgs
        $json = (Invoke-NativeText { & $wbPath @keyArgs project list --json }) -join "`n" | ConvertFrom-Json
        foreach ($p in @($json)) {
            Write-Output ("    {0,-14} {1}" -f $p.name, (@($p.issues | ForEach-Object { $_.code }) -join ', '))
        }
        Invoke-Wb @('java', 'env')
        $after = Get-ProjectHashes
        $changed = @($before.Keys | Where-Object { $before[$_] -ne $after[$_] })
        $added = @($after.Keys | Where-Object { -not $before.Contains($_) })
        Write-Output ("  files changed in the projects: {0}; added: {1}" -f $changed.Count, $added.Count)
        if ($changed.Count -or $added.Count) { Write-Output "  CHANGED: $($changed -join ', ') ADDED: $($added -join ', ')" }

        Write-Output "`n== 4. The Java of the system out of the system PATH (fake keys)"
        $script = Join-Path $PSScriptRoot 'java-system-ADMIN.ps1'
        $common = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $script, '-TestKey', "$KeyBase\SystemEnvironment", '-TestUserKey', "$KeyBase\Environment", '-Root', $Root)
        Invoke-NativeText { powershell.exe @common }
        Invoke-NativeText { powershell.exe @common -Apply }
        Write-Output "  SystemEnvironment\Path      = $(Get-Value 'SystemEnvironment' 'Path')"
        Write-Output "  SystemEnvironment\JAVA_HOME = $(Get-Value 'SystemEnvironment' 'JAVA_HOME')"
        Invoke-Wb @('doctor') -AllowFail
        $backup = Get-ChildItem "$Root\data\backup" -Directory -Filter '*-java-system' | Sort-Object Name -Descending | Select-Object -First 1
        Invoke-NativeText { powershell.exe @common -Undo $backup.FullName -Apply }
        Write-Output "  SystemEnvironment\Path      = $(Get-Value 'SystemEnvironment' 'Path')"

        Write-Output "`n== 5. disconnect"
        Invoke-Wb @('disconnect', '--apply') -AllowFail
        Write-Output "  Environment\JAVA_HOME = $(Get-Value 'Environment' 'JAVA_HOME')"
        Write-Output "  Environment\Path      = $(Get-Value 'Environment' 'Path')"
        Write-Output ("  real system PATH and JAVA_HOME unchanged: {0}" -f ($realBefore -ceq (Get-RealSystemJava)))
    }
    'Launch' {
        $exePath = "$Root\bin\wb\Workbench.exe"
        if (Get-Process Workbench -ErrorAction SilentlyContinue) {
            throw 'Workbench.exe is running: quit it from the tray first (a second copy only focuses the first).'
        }
        $cmd = "`"$exePath`" --root `"$Root`" --home `"$Home20`" --user-env-key HKCU\$KeyBase\Environment --system-env-key HKCU\$KeyBase\SystemEnvironment --run-key HKCU\$KeyBase\Run"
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
