<#
.SYNOPSIS
  Phase 20: tests java-system-ADMIN.ps1 against fake registry keys under
  HKCU\Software\WorkbenchTest and a fake root in %TEMP% (both removed at the
  end). Nothing of the system is read or written. Exits 1 on a failed check.
#>
param([string]$Script = (Join-Path $PSScriptRoot 'java-system-ADMIN.ps1'))
$ErrorActionPreference = 'Stop'
$script:failed = 0

$name = "p20-script-$PID"
$base = Join-Path $env:TEMP "workbench-tests\$name"
$root = Join-Path $base 'root'
$msi = Join-Path $base 'Eclipse Adoptium\jdk-17.0.1-hotspot'
$android = Join-Path $base 'Sdk\platform-tools'
$own = Join-Path $root 'bin\java\jdk-17.0.1-win-x64'
foreach ($d in @("$own\bin", "$msi\bin", $android)) { New-Item -ItemType Directory -Force -Path $d | Out-Null }
foreach ($f in @("$own\bin\java.exe", "$msi\bin\java.exe", "$android\adb.exe")) { [IO.File]::WriteAllText($f, '') }
$link = Join-Path $root 'bin\java\current'
New-Item -ItemType Junction -Path $link -Target $own | Out-Null

$sys = "Software\WorkbenchTest\$name\sys"
$usr = "Software\WorkbenchTest\$name\user"
$hkcu = [Microsoft.Win32.Registry]::CurrentUser
$s = $hkcu.CreateSubKey($sys)
$u = $hkcu.CreateSubKey($usr)
# As the MSI writes them: a doubled backslash and a trailing one.
$rawPath = "$msi\\bin;%SystemRoot%\system32;$android;;C:\x"
$rawHome = "$msi\"
$s.SetValue('Path', $rawPath, [Microsoft.Win32.RegistryValueKind]::ExpandString)
$s.SetValue('JAVA_HOME', $rawHome, [Microsoft.Win32.RegistryValueKind]::String)
$u.SetValue('Path', "$link\bin;C:\y", [Microsoft.Win32.RegistryValueKind]::String)

function Run([string[]]$More) {
    $o = & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $Script -TestKey $sys -TestUserKey $usr -Root $root @More 2>&1
    return @{ Code = $LASTEXITCODE; Text = ($o | Out-String) }
}
function Raw([string]$n) { return $s.GetValue($n, '<absent>', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames) }
function Kind([string]$n) { return $s.GetValueKind($n).ToString() }
function Check([string]$What, [bool]$Ok) {
    if ($Ok) { "ok   $What" } else { $script:failed++; "FAIL $What" }
}
$afterPath = "%SystemRoot%\system32;$android;;C:\x"

try {
    $r = Run @()
    Check 'refuses without a user JAVA_HOME' ($r.Code -eq 2 -and $r.Text -match 'user JAVA_HOME')
    $u.SetValue('JAVA_HOME', $link)

    $r = Run @()
    Check 'simulation writes nothing' ($r.Code -eq 0 -and (Raw 'Path') -ceq $rawPath -and (Raw 'JAVA_HOME') -ceq $rawHome -and -not (Test-Path "$root\data"))

    $r = Run @('-Apply')
    Check 'apply removes only the Java entry' ((Raw 'Path') -ceq $afterPath)
    Check 'apply keeps the value kind' ((Kind 'Path') -eq 'ExpandString')
    Check 'apply removes the system JAVA_HOME' ((Raw 'JAVA_HOME') -eq '<absent>')
    $backup = (Get-ChildItem "$root\data\backup" -Directory | Select-Object -First 1).FullName

    $r = Run @('-Undo', $backup)
    Check 'undo simulation writes nothing' ($r.Code -eq 0 -and (Raw 'JAVA_HOME') -eq '<absent>')
    $r = Run @('-Undo', $backup, '-Apply')
    Check 'undo restores both values and kinds' ((Raw 'Path') -ceq $rawPath -and (Raw 'JAVA_HOME') -ceq $rawHome -and (Kind 'JAVA_HOME') -eq 'String' -and (Kind 'Path') -eq 'ExpandString')

    $r = Run @('-Apply', '-KeepJavaHome')
    Check 'KeepJavaHome keeps it' ((Raw 'JAVA_HOME') -ceq $rawHome -and (Raw 'Path') -ceq $afterPath)
    $backup2 = (Get-ChildItem "$root\data\backup" -Directory | Sort-Object Name | Select-Object -Last 1).FullName
    $s.SetValue('Path', 'C:\changed', [Microsoft.Win32.RegistryValueKind]::ExpandString)
    $r = Run @('-Undo', $backup2, '-Apply')
    Check 'undo refuses a changed PATH' ($r.Code -eq 1 -and (Raw 'Path') -ceq 'C:\changed')

    $r = Run @('-Apply')
    Check 'only JAVA_HOME left to remove' ($r.Code -eq 0 -and (Raw 'JAVA_HOME') -eq '<absent>' -and (Raw 'Path') -ceq 'C:\changed')
    $r = Run @('-Apply')
    Check 'a second run has nothing to change' ($r.Code -eq 0 -and $r.Text -match 'Nothing to change')

    [IO.Directory]::Delete($link)
    $r = Run @()
    Check 'refuses without the junction' ($r.Code -eq 2 -and $r.Text -match 'not a junction')
} finally {
    $s.Close(); $u.Close()
    $hkcu.DeleteSubKeyTree("Software\WorkbenchTest\$name", $false)
    # The junction first: never delete through it.
    if (Test-Path -LiteralPath $link) { [IO.Directory]::Delete($link) }
    Remove-Item -LiteralPath $base -Recurse -Force
}
if ($script:failed -gt 0) { exit 1 }
exit 0
