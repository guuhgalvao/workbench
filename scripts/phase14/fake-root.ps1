<#
.SYNOPSIS
  Fake Workbench root for the phase 14 tests (Python and uv), with real
  downloads from GitHub (python-build-standalone and astral-sh/uv), without
  touching C:\workbench\bin, the real environment or the real projects.

.DESCRIPTION
  Setup creates %TEMP%\workbench-tests\phase14 with:
    - bin\wb (wb.exe and Workbench.exe copied), an empty bin\python and
      bin\uv, etc\php\profile.json and etc\ssl\cacert.pem (copies), tmp,
      data, www and apps;
    - three projects in apps: pydemo (.python-version 3.12 and a
      requirements.txt), pycur (requires-python >=3.13; its venv is made on
      the current junction, to be fixed) and uvdemo (pyproject, uv);
    - fake registry keys HKCU\Software\WorkbenchTest\phase14\{Environment,
      SystemEnvironment,Run}: the user PATH with bin\wb and, at its end, the
      WindowsApps folder of this user (the aliases of python.exe).
  The PEP 514 keys of this root go to
  HKCU\Software\WorkbenchTest\pep514-<hash>\Python\Workbench (the core picks
  that base for any root other than C:\workbench).

  Scenario runs the acceptance criteria of phase 14 with wb.exe (REAL
  downloads: Python 3.13 and 3.12, install_only_stripped, about 45 MB, and
  uv, about 15 MB):
    1. wb python available; installs 3.13, 3.12 and uv (SHA-256 checked);
    2. wb integrate --apply (PATH, PIP_CACHE_DIR, PYTHONUSERBASE, UV_*,
       PEP 514);
    3. a session with the fake user PATH: python, python3, pip, ssl,
       sqlite3, the caches; wb python use 3.12 changes python -V;
    4. a wheel built locally (no network): a venv on the 3.12 line junction
       with the wheel and its console script; a venv on current, found by
       the doctor and fixed by wb python venv fix;
    5. uv venv and uv pip install --offline with the same wheel;
    6. wb project list, wb clean scan (deps, build, python), wb doctor and
       wb python remove 3.12 (simulated: lists the venvs).

  Launch starts Workbench.exe against the root and the keys (quit the tray
  Workbench first: a second copy only focuses the first).
  Wb runs wb.exe against the root and the keys (the arguments after -WbArgs).
  Cleanup sends the root to the Recycle Bin and removes the fake keys,
  including the PEP 514 ones of this root.

  Without -Apply, Setup, Scenario and Cleanup only print what they would do.
  Run Setup and Launch from your own PowerShell: keys written from a shell
  started by the Claude desktop app are not visible to the Workbench of the
  desktop session (phase 4 report, 4.7).

.EXAMPLE
  .\fake-root.ps1 -Action Setup -Apply
  .\fake-root.ps1 -Action Scenario -Apply
  .\fake-root.ps1 -Action Launch
  .\fake-root.ps1 -Action Wb -WbArgs python,list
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
$Root = Join-Path $Temp 'workbench-tests\phase14'
$KeyBase = 'Software\WorkbenchTest\phase14'
$Real = 'C:\workbench'
$Utf8 = New-Object System.Text.UTF8Encoding $false
$WindowsApps = Join-Path $env:LOCALAPPDATA 'Microsoft\WindowsApps'
# The variables of the integration read into the session of the scenario.
$SessionVars = @('PIP_CACHE_DIR', 'PYTHONUSERBASE', 'UV_PYTHON_DOWNLOADS', 'UV_PYTHON_PREFERENCE', 'UV_CACHE_DIR', 'UV_PYTHON_INSTALL_DIR', 'UV_TOOL_DIR', 'UV_TOOL_BIN_DIR')

# Builds wbdemo-1.0-py3-none-any.whl (a module and a console script) with
# the zipfile module of the Python it runs on: no build backend, no network.
$WheelPy = @'
import base64, hashlib, os, sys, zipfile
out = sys.argv[1]
os.makedirs(out, exist_ok=True)
files = {
    "wbdemo/__init__.py": "def main():\n    print('wbdemo ok')\n",
    "wbdemo-1.0.dist-info/METADATA": "Metadata-Version: 2.1\nName: wbdemo\nVersion: 1.0\n",
    "wbdemo-1.0.dist-info/WHEEL": "Wheel-Version: 1.0\nGenerator: workbench-phase14\nRoot-Is-Purelib: true\nTag: py3-none-any\n",
    "wbdemo-1.0.dist-info/entry_points.txt": "[console_scripts]\nwbdemo = wbdemo:main\n",
}
path = os.path.join(out, "wbdemo-1.0-py3-none-any.whl")
record = []
with zipfile.ZipFile(path, "w") as z:
    for name, text in files.items():
        data = text.encode()
        z.writestr(name, data)
        digest = base64.urlsafe_b64encode(hashlib.sha256(data).digest()).rstrip(b"=").decode()
        record.append("%s,sha256=%s,%d" % (name, digest, len(data)))
    record.append("wbdemo-1.0.dist-info/RECORD,,")
    z.writestr("wbdemo-1.0.dist-info/RECORD", "\n".join(record) + "\n")
print(path)
'@

function Get-KeyArgs {
    @('--root', $Root, '--user-env-key', "HKCU\$KeyBase\Environment", '--system-env-key', "HKCU\$KeyBase\SystemEnvironment", '--run-key', "HKCU\$KeyBase\Run")
}

function Set-Value([string]$Sub, [string]$Name, [string]$Value, [string]$Kind = 'String') {
    $k = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$KeyBase\$Sub")
    try { $k.SetValue($Name, $Value, [Microsoft.Win32.RegistryValueKind]$Kind) }
    finally { $k.Close() }
}

function Get-Value([string]$Sub, [string]$Name) {
    $k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("$KeyBase\$Sub")
    if ($null -eq $k) { return $null }
    try { return $k.GetValue($Name, $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames) }
    finally { $k.Close() }
}

function Write-Text([string]$Path, [string]$Text) {
    [System.IO.File]::WriteAllText($Path, $Text, $Utf8)
}

# Runs a native program with its stderr as plain text: in Windows PowerShell
# 5.1, with $ErrorActionPreference = 'Stop', a redirected stderr line of a
# native program would stop the script.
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
    $wbPath = "$Root\bin\wb\wb.exe"
    Write-Output "> wb $($WbArguments -join ' ')"
    $keyArgs = Get-KeyArgs
    Invoke-NativeText { & $wbPath @keyArgs @WbArguments }
    if ($LASTEXITCODE -ne 0 -and -not $AllowFail) { throw "wb exited with $LASTEXITCODE" }
}

function Show([string]$Label, [scriptblock]$Block) {
    $out = (Invoke-NativeText $Block | Out-String).Trim()
    Write-Output ("  {0,-34} {1}" -f $Label, ($out -replace "`r?`n", ' | '))
}

# The PEP 514 keys of this root: HKCU\Software\WorkbenchTest\pep514-*
# whose Python\Workbench\<x.y>\InstallPath is under the root.
function Get-Pep514Keys {
    $base = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\WorkbenchTest')
    if ($null -eq $base) { return @() }
    try {
        foreach ($name in $base.GetSubKeyNames() | Where-Object { $_ -like 'pep514-*' }) {
            $company = $base.OpenSubKey("$name\Python\Workbench")
            if ($null -eq $company) { continue }
            try {
                foreach ($line in $company.GetSubKeyNames()) {
                    $ip = $company.OpenSubKey("$line\InstallPath")
                    if ($null -eq $ip) { continue }
                    $dir = [string]$ip.GetValue('')
                    $ip.Close()
                    if ($dir.StartsWith($Root, [StringComparison]::OrdinalIgnoreCase)) { "Software\WorkbenchTest\$name"; break }
                }
            } finally { $company.Close() }
        }
    } finally { $base.Close() }
}

switch ($Action) {
    'Setup' {
        $userPath = @("$Root\bin\wb", 'C:\Users\fake\bin', $WindowsApps) -join ';'
        $systemPath = 'C:\Windows\System32;C:\Windows'
        Write-Output "Folder: $Root"
        Write-Output '  bin\wb (wb.exe, Workbench.exe), bin\python, bin\uv, tmp, data, www'
        Write-Output "  copy $Real\etc\php\profile.json and $Real\etc\ssl\cacert.pem"
        Write-Output '  apps\pydemo (.python-version 3.12, requirements.txt), apps\pycur (requires-python >=3.13), apps\uvdemo (pyproject, .python-version 3.12)'
        Write-Output "Keys: HKCU\$KeyBase"
        Write-Output "  Environment\Path       = $userPath"
        Write-Output "  SystemEnvironment\Path = $systemPath"
        Write-Output '  Run                    = (empty)'
        if (-not $Apply) { Write-Output 'Simulation: nothing was written. Run again with -Apply.'; return }
        if (Test-Path $Root) { throw "$Root already exists: run Cleanup first." }
        New-Item -ItemType Directory -Force "$Root\bin\wb", "$Root\bin\python", "$Root\bin\uv", "$Root\etc\php", "$Root\etc\ssl", "$Root\tmp", "$Root\data", "$Root\www", "$Root\apps\pydemo", "$Root\apps\pycur", "$Root\apps\uvdemo\src\uvdemo" | Out-Null
        Copy-Item (Resolve-Path $WbExe).Path "$Root\bin\wb\wb.exe"
        Copy-Item (Resolve-Path $Exe).Path "$Root\bin\wb\Workbench.exe"
        Copy-Item "$Real\etc\php\profile.json" "$Root\etc\php\profile.json"
        Copy-Item "$Real\etc\ssl\cacert.pem" "$Root\etc\ssl\cacert.pem"
        Write-Text "$Root\apps\pydemo\.python-version" "3.12`n"
        Write-Text "$Root\apps\pydemo\requirements.txt" "wbdemo==1.0`n"
        Write-Text "$Root\apps\pydemo\main.py" "import wbdemo`nwbdemo.main()`n"
        Write-Text "$Root\apps\pycur\pyproject.toml" "[project]`nname = `"pycur`"`nversion = `"0.1.0`"`nrequires-python = `">=3.13`"`ndependencies = []`n"
        Write-Text "$Root\apps\uvdemo\.python-version" "3.12`n"
        Write-Text "$Root\apps\uvdemo\pyproject.toml" "[project]`nname = `"uvdemo`"`nversion = `"0.1.0`"`nrequires-python = `">=3.12,<3.13`"`ndependencies = [`"wbdemo==1.0`"]`n"
        Write-Text "$Root\apps\uvdemo\src\uvdemo\__init__.py" "def hello():`n    return 'uvdemo'`n"
        Set-Value 'Environment' 'Path' $userPath 'ExpandString'
        Set-Value 'SystemEnvironment' 'Path' $systemPath 'ExpandString'
        [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("$KeyBase\Run").Close()
        Write-Output 'Done.'
    }
    'Scenario' {
        Write-Output "Root: $Root (real downloads from GitHub: Python 3.13 and 3.12, about 45 MB; uv, about 15 MB)"
        Write-Output '  wb python available; wb python install 3.13 / 3.12 --apply; wb uv install latest --apply'
        Write-Output '  wb python use 3.13; wb integrate --apply'
        Write-Output '  python, python3, pip, ssl, sqlite3 and the caches in a session with the fake user PATH; wb python use 3.12 and back'
        Write-Output '  a local wheel; a venv on the 3.12 line (pip install of the wheel, its console script); a venv on current, then wb python venv fix'
        Write-Output '  uv venv and uv pip install --offline of the wheel in apps\uvdemo'
        Write-Output '  wb project list; wb clean scan --category deps --category build --category python; wb doctor; wb python remove 3.12 (simulated)'
        if (-not $Apply) { Write-Output 'Simulation: nothing was run. Run again with -Apply.'; return }
        if (-not (Test-Path $Root)) { throw "$Root does not exist: run Setup first." }

        Invoke-Wb @('python', 'available'); Write-Output ''
        # Rerunnable: what is installed already (its line junction, the uv
        # current junction) is not downloaded again.
        foreach ($v in @('3.13', '3.12')) {
            if (Test-Path -LiteralPath "$Root\bin\python\$v") { Write-Output "Python $v already installed."; continue }
            Invoke-Wb @('python', 'install', $v, '--apply'); Write-Output ''
        }
        if (Test-Path -LiteralPath "$Root\bin\uv\current") { Write-Output 'uv already installed.' }
        else { Invoke-Wb @('uv', 'install', 'latest', '--apply'); Write-Output '' }
        Invoke-Wb @('python', 'use', '3.13')
        Invoke-Wb @('python', 'list')
        Invoke-Wb @('uv', 'list')
        Write-Output ''
        Invoke-Wb @('integrate', '--apply')
        Write-Output ''
        Write-Output 'PEP 514:'
        foreach ($k in Get-Pep514Keys) {
            Get-ChildItem "HKCU:\$k\Python\Workbench" | ForEach-Object {
                $ip = Get-ItemProperty "$($_.PSPath)\InstallPath"
                Write-Output ("  {0,-6} {1} | {2}" -f $_.PSChildName, $ip.'(default)', $ip.ExecutablePath)
            }
        }
        Write-Output ''

        # A session like a terminal opened after the integration: its PATH is
        # the fake user PATH (expanded), then the system one; the variables
        # come from the fake user key.
        $savedPath = $env:Path
        $saved = @{}
        foreach ($n in $SessionVars + @('VIRTUAL_ENV', 'PYTHONHOME', 'PYTHONPATH')) {
            $saved[$n] = [Environment]::GetEnvironmentVariable($n, 'Process')
            [Environment]::SetEnvironmentVariable($n, (Get-Value 'Environment' $n), 'Process')
        }
        try {
            $env:Path = [Environment]::ExpandEnvironmentVariables((Get-Value 'Environment' 'Path')) + ';C:\Windows\System32;C:\Windows'
            Write-Output 'Session (PATH from the fake user key):'
            foreach ($n in $SessionVars) { Write-Output ("  {0,-34} {1}" -f $n, [Environment]::GetEnvironmentVariable($n, 'Process')) }
            Show 'where.exe python' { where.exe python }
            Show 'where.exe python3' { where.exe python3 }
            Show 'where.exe pip' { where.exe pip }
            Show 'python -V' { python -V }
            Show 'python3 -V' { python3 -V }
            Show 'pip -V' { pip -V }
            Show 'python ssl, sqlite3' { python -I -c 'import ssl, sqlite3; print(ssl.OPENSSL_VERSION, sqlite3.sqlite_version)' }
            Show 'python -m pip cache dir' { python -m pip cache dir }
            Show 'python -m site --user-base' { python -m site --user-base }
            Show 'where.exe uv' { where.exe uv }
            Show 'uv --version' { uv --version }
            Show 'uv python find' { uv python find }
            # The PEP 514 keys of a fake root are under WorkbenchTest, which uv
            # does not read: 3.12 is not found here (on the real root it is).
            Show 'uv python find 3.12 (fails here)' { uv python find 3.12 }
            Show 'uv cache dir' { uv cache dir }
            Write-Output ''
            Write-Output 'The same session, after wb python use 3.12 (PATH not reread):'
            Invoke-Wb @('python', 'use', '3.12') | Out-Null
            Show 'python -V' { python -V }
            Show 'pip -V' { pip -V }
            Invoke-Wb @('python', 'use', '3.13') | Out-Null
            Show 'python -V (back to 3.13)' { python -V }
            Write-Output ''

            # A file, not -c: Windows PowerShell 5.1 mangles the double quotes
            # of an argument passed to a native program.
            Write-Text "$Root\tmp\make_wheel.py" $WheelPy
            $wheel = (Invoke-NativeText { python -I "$Root\tmp\make_wheel.py" "$Root\tmp\wheels" } | Select-Object -Last 1)
            Write-Output "Wheel: $wheel"
            Write-Output ''
            Invoke-Wb @('python', 'which', "$Root\apps\pydemo")
            Write-Output 'pydemo: a venv on the 3.12 line junction (bin\python\3.12\python.exe -m venv .venv)'
            Push-Location "$Root\apps\pydemo"
            try {
                Show 'python -m venv .venv' { & "$Root\bin\python\3.12\python.exe" -m venv .venv }
                Show 'pyvenv.cfg home' { Select-String -Path .venv\pyvenv.cfg -Pattern '^home' | ForEach-Object Line }
                Show 'pip install --no-index (wheel)' { .\.venv\Scripts\python.exe -m pip install --no-index --disable-pip-version-check $wheel }
                Show '.venv\Scripts\wbdemo.exe' { .\.venv\Scripts\wbdemo.exe }
                Show 'python main.py (venv)' { .\.venv\Scripts\python.exe main.py }
            } finally { Pop-Location }
            Write-Output ''
            Write-Output 'pycur: a venv on current (python -m venv .venv from the PATH)'
            Push-Location "$Root\apps\pycur"
            try {
                Show 'python -m venv .venv' { python -m venv .venv }
                Show 'pyvenv.cfg home' { Select-String -Path .venv\pyvenv.cfg -Pattern '^home' | ForEach-Object Line }
            } finally { Pop-Location }
            Invoke-Wb @('python', 'venv', 'fix', "$Root\apps\pycur")
            Invoke-Wb @('python', 'venv', 'fix', "$Root\apps\pycur", '--apply')
            Show 'pyvenv.cfg home (fixed)' { Select-String -Path "$Root\apps\pycur\.venv\pyvenv.cfg" -Pattern '^home' | ForEach-Object Line }
            Show '.venv python -V (fixed)' { & "$Root\apps\pycur\.venv\Scripts\python.exe" -V }
            Write-Output ''
            Write-Output 'uvdemo: uv venv and uv pip install --offline'
            Push-Location "$Root\apps\uvdemo"
            try {
                Show 'uv venv --python <3.12 line>' { uv venv --clear --python "$Root\bin\python\3.12\python.exe" }
                Show 'pyvenv.cfg home' { Select-String -Path .venv\pyvenv.cfg -Pattern '^home' | ForEach-Object Line }
                Show 'uv pip install --offline (wheel)' { uv pip install --offline $wheel }
                Show '.venv\Scripts\wbdemo.exe' { .\.venv\Scripts\wbdemo.exe }
                Show 'uv cache dir' { uv cache dir }
            } finally { Pop-Location }
            Write-Output ''
            Show 'data\pip-cache, data\uv-cache' { Get-ChildItem "$Root\data" -Directory | Where-Object Name -in 'pip-cache', 'uv-cache', 'uv', 'python-user' | ForEach-Object Name }
            Show 'AppData\Roaming\uv untouched' { (Get-Item "$env:APPDATA\uv\python" -ErrorAction SilentlyContinue).LastWriteTime }
        } finally {
            $env:Path = $savedPath
            foreach ($n in $saved.Keys) { [Environment]::SetEnvironmentVariable($n, $saved[$n], 'Process') }
        }
        Write-Output ''
        Invoke-Wb @('project', 'list')
        Write-Output ''
        Invoke-Wb @('clean', 'scan', '--category', 'deps', '--category', 'build', '--category', 'python')
        Write-Output ''
        Invoke-Wb @('python', 'remove', '3.12') -AllowFail
        Write-Output ''
        Invoke-Wb @('doctor') -AllowFail
    }
    'Launch' {
        $exePath = "$Root\bin\wb\Workbench.exe"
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
        $pep = @(Get-Pep514Keys)
        Write-Output "Send $Root to the Recycle Bin (the junctions are removed first, as links) and remove HKCU\$KeyBase."
        foreach ($k in $pep) { Write-Output "Remove HKCU\$k (PEP 514 of this root)." }
        if (-not $Apply) { Write-Output 'Simulation: nothing was removed. Run again with -Apply.'; return }
        if (-not $Root.StartsWith((Join-Path $Temp 'workbench-tests'))) { throw "Unexpected folder: $Root" }
        foreach ($dir in @("$Root\bin\python", "$Root\bin\uv")) {
            if (-not (Test-Path -LiteralPath $dir)) { continue }
            Get-ChildItem -LiteralPath $dir -Force | Where-Object { $_.LinkType } | ForEach-Object { [System.IO.Directory]::Delete($_.FullName) }
        }
        if (Test-Path $Root) {
            Add-Type -AssemblyName Microsoft.VisualBasic
            [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory($Root, 'OnlyErrorDialogs', 'SendToRecycleBin')
        }
        [Microsoft.Win32.Registry]::CurrentUser.DeleteSubKeyTree($KeyBase, $false)
        foreach ($k in $pep) { [Microsoft.Win32.Registry]::CurrentUser.DeleteSubKeyTree($k, $false) }
        $parent = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\WorkbenchTest')
        if ($null -ne $parent) {
            $empty = $parent.SubKeyCount -eq 0 -and $parent.ValueCount -eq 0
            $parent.Close()
            if ($empty) { [Microsoft.Win32.Registry]::CurrentUser.DeleteSubKey('Software\WorkbenchTest', $false) }
        }
        Write-Output 'Done.'
    }
}
