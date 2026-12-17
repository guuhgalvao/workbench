<#
.SYNOPSIS
  Phase 1, step 04: validates every NTS build against the profile. Read-only.

.DESCRIPTION
  For each NTS build, calling php.exe by its full path:
    php -v       NTS and the expected version
    php -m       the 18 profile modules (16 extensions + Zend OPcache + msgpack)
    warnings     any startup warning/notice/deprecation in any output fails
    php --ini    the loaded php.ini is the one in the version folder
    probe.php    effective values of the profile settings and paths (for
                 max_execution_time and max_input_time, which the CLI forces to
                 0 and -1, the value written in php.ini), and HTTPS
                 through cURL and through the openssl stream wrapper

  -Environment also checks: where php, the bin\php\current junction, the system
  and user PATH, COMPOSER_HOME, where composer, and whether C:\laragon and
  C:\composer exist. Run it in a NEW terminal after 06/07.

  -Composer runs "composer --version", "composer config --global home" and
  "composer diagnose" through the PATH.

  Exit code: 0 when everything passes, 1 otherwise.

.EXAMPLE
  .\04-validate-php.ps1
  .\04-validate-php.ps1 -Environment -Composer
#>
[CmdletBinding()]
param(
    [string[]]$Only,
    [switch]$IncludeTs,
    [switch]$Environment,
    [switch]$Composer,
    [string]$ExpectedCurrent
)

. "$PSScriptRoot\_common.ps1"
if (-not $ExpectedCurrent) { $ExpectedCurrent = $InitialTarget }
Write-Host ''
Write-Host '[04-validate-php] Read-only checks.' -ForegroundColor Cyan

$profilePath = Join-Path $EtcPhpDir 'profile.json'
if (-not (Test-Path -LiteralPath $profilePath)) { $profilePath = $RepoProfile }
$profileData = Read-Json $profilePath
Write-Info "Profile: $profilePath"
$expectedModules = Get-ExpectedModules $profileData
$probe = Join-Path $PSScriptRoot 'probe.php'
$warningRe = '(?im)(PHP Startup|^\s*(PHP\s+)?(Warning|Fatal error|Parse error|Deprecated|Notice)\b)'
$failures = 0
$summary = @()
# Directives the CLI SAPI overrides at runtime (max_execution_time=0, max_input_time=-1).
$CliOverridden = @('max_execution_time', 'max_input_time')

function Get-NormalizedIni($Value) {
    if ($null -eq $Value) { return '<null>' }
    $v = ([string]$Value).Trim()
    if ($v.Length -ge 2 -and $v.StartsWith('"') -and $v.EndsWith('"')) { $v = $v.Substring(1, $v.Length - 2) }
    $v = $v.Replace('\', '/').ToLowerInvariant()
    if (@('on', 'yes', 'true') -contains $v) { return '1' }
    if (@('off', 'no', 'false') -contains $v) { return '' }
    return $v
}

function Add-Check([System.Collections.ArrayList]$List, [string]$Name, [bool]$Ok, [string]$Detail) {
    [void]$List.Add([pscustomobject]@{ Name = $Name; Ok = $Ok; Detail = $Detail })
}

function Write-Checks([System.Collections.ArrayList]$List) {
    foreach ($c in $List) {
        if ($c.Ok) { Write-Mark 'v' ("{0}: {1}" -f $c.Name, $c.Detail) } else { Write-Mark 'x' ("{0}: {1}" -f $c.Name, $c.Detail) }
    }
}

# ---------------------------------------------------------------- NTS builds
foreach ($t in (Get-Targets $Only)) {
    $dir = Join-Path $PhpDir $t.Name
    $checks = New-Object System.Collections.ArrayList
    Write-Section $t.Name
    if (-not (Test-Path -LiteralPath (Get-PhpExe $dir))) {
        Add-Check $checks 'folder' $false "$dir\php.exe not found"
        Write-Checks $checks
        $failures++
        $summary += [pscustomobject]@{ Version = $t.Name; Result = 'FAIL'; Failed = 'folder' }
        continue
    }
    $exe = Get-PhpExe $dir
    $outputs = @()

    $v = Invoke-Native -FilePath $exe -Arguments @('-v')
    $outputs += $v.StdOut + $v.StdErr
    $first = (($v.StdOut -split "`r?`n") | Where-Object { $_ -match '^PHP \d' } | Select-Object -First 1)
    if ($null -eq $first) { $first = '' }
    $okV = ($v.ExitCode -eq 0 -and $first -match ("^PHP {0} " -f [regex]::Escape($t.Version)) -and $first -match 'NTS')
    Add-Check $checks 'php -v' $okV $first.Trim()

    $m = Get-PhpModules $dir
    $outputs += $m.Result.StdOut + $m.Result.StdErr
    $missing = @($expectedModules | Where-Object { $m.Modules -notcontains $_ })
    $okM = ($m.Result.ExitCode -eq 0 -and $missing.Count -eq 0)
    $detail = "{0}/{1} profile modules ({2} modules loaded)" -f ($expectedModules.Count - $missing.Count), $expectedModules.Count, $m.Modules.Count
    if ($missing.Count -gt 0) { $detail += '; missing: ' + ($missing -join ', ') }
    Add-Check $checks 'php -m' $okM $detail

    $i = Invoke-Native -FilePath $exe -Arguments @('--ini')
    $outputs += $i.StdOut + $i.StdErr
    $loaded = ''
    # PHP 8.5 prints the path in quotes.
    if ($i.StdOut -match '(?m)^Loaded Configuration File:\s*(.+?)\s*$') { $loaded = $Matches[1].Trim('"') }
    $expectedIni = Join-Path $dir 'php.ini'
    Add-Check $checks 'php --ini' ($loaded -ne '' -and (Compare-PathEntry $loaded $expectedIni)) "loaded: $loaded"

    $keys = @($profileData.paths.PSObject.Properties.Name) + @($profileData.settings.PSObject.Properties.Name)
    $pr = Invoke-Native -FilePath $exe -Arguments (@($probe, $HttpsTestUrl) + $keys)
    $outputs += $pr.StdErr
    $json = $null
    $marker = '@@WORKBENCH-JSON@@'
    $pos = $pr.StdOut.IndexOf($marker)
    if ($pos -ge 0) {
        $outputs += $pr.StdOut.Substring(0, $pos)
        $json = $pr.StdOut.Substring($pos + $marker.Length).Trim() | ConvertFrom-Json
    } else {
        $outputs += $pr.StdOut
    }
    if ($null -eq $json) {
        Add-Check $checks 'probe' $false "no JSON from probe.php (exit $($pr.ExitCode))"
    } else {
        $bad = @()
        foreach ($p in $profileData.paths.PSObject.Properties) {
            $exp = Expand-ProfilePath ([string]$p.Value) $dir
            $act = Get-Prop $json.ini $p.Name
            if ((Get-NormalizedIni $exp) -ne (Get-NormalizedIni $act)) { $bad += "$($p.Name)='$act' (expected '$exp')" }
        }
        foreach ($p in $profileData.settings.PSObject.Properties) {
            $exp = [string]$p.Value
            if ($exp -eq 'E_ALL') { $exp = [string]$json.e_all }
            $act = Get-Prop $json.ini $p.Name
            # The CLI forces these at runtime; check the value written in php.ini instead.
            if ($CliOverridden -contains $p.Name) { $act = Get-Prop $json.file $p.Name }
            if ((Get-NormalizedIni $exp) -ne (Get-NormalizedIni $act)) { $bad += "$($p.Name)='$act' (expected '$exp')" }
        }
        $n = $keys.Count
        $d = "{0}/{1} values match" -f ($n - $bad.Count), $n
        if ($bad.Count -gt 0) { $d += '; ' + ($bad -join '; ') }
        Add-Check $checks 'ini values' ($bad.Count -eq 0) $d

        $c = $json.https.curl; $s = $json.https.stream
        $okH = ([bool]$c.ok -and [bool]$s.ok)
        $hd = "curl: {0} (HTTP {1}{2}); stream: {3}{4}" -f $(if ($c.ok) { 'ok' } else { 'FAIL' }), $c.code, $(if ($c.error) { ", $($c.error)" } else { '' }), $(if ($s.ok) { 'ok' } else { 'FAIL' }), $(if ($s.error) { ", $($s.error)" } else { '' })
        Add-Check $checks 'https' $okH $hd
    }

    $warn = @()
    foreach ($o in $outputs) {
        foreach ($line in ($o -split "`r?`n")) { if ($line -match $warningRe) { $warn += $line.Trim() } }
    }
    $warn = @($warn | Select-Object -Unique)
    $wd = 'none'
    if ($warn.Count -gt 0) { $wd = ($warn -join ' | ') }
    Add-Check $checks 'warnings' ($warn.Count -eq 0) $wd

    Write-Checks $checks
    $failed = @($checks | Where-Object { -not $_.Ok } | ForEach-Object { $_.Name })
    if ($failed.Count -gt 0) { $failures++ }
    $res = 'OK'
    if ($failed.Count -gt 0) { $res = 'FAIL' }
    $summary += [pscustomobject]@{ Version = $t.Name; Result = $res; Failed = ($failed -join ', ') }
}

# ---------------------------------------------------------------- TS builds (informational)
if ($IncludeTs) {
    Write-Section 'TS builds (informational, not counted)'
    foreach ($t in (Get-Targets $Only)) {
        $dir = Join-Path $PhpDir $t.TsName
        if (-not (Test-Path -LiteralPath (Get-PhpExe $dir))) { Write-Mark '=' "$($t.TsName): not in bin\php"; continue }
        $m = Get-PhpModules $dir
        $missing = @($expectedModules | Where-Object { $m.Modules -notcontains $_ })
        Write-Mark '=' ("{0}: {1}/{2} profile modules" -f $t.TsName, ($expectedModules.Count - $missing.Count), $expectedModules.Count)
    }
}

# ---------------------------------------------------------------- environment
if ($Environment) {
    $checks = New-Object System.Collections.ArrayList
    Write-Section 'Environment'

    $w = Invoke-Native -FilePath 'where.exe' -Arguments @('php')
    $wl = @(($w.StdOut -split "`r?`n") | Where-Object { $_ -ne '' })
    $firstPhp = ''
    if ($wl.Count -gt 0) { $firstPhp = $wl[0] }
    Add-Check $checks 'where php' (Compare-PathEntry $firstPhp (Join-Path $CurrentLink 'php.exe')) ("first: {0} ({1} found: {2})" -f $firstPhp, $wl.Count, ($wl -join '; '))

    $target = Get-JunctionTarget $CurrentLink
    $expTarget = Join-Path $PhpDir $ExpectedCurrent
    Add-Check $checks 'junction' ($null -ne $target -and (Compare-PathEntry $target $expTarget)) ("{0} -> {1}" -f $CurrentLink, $target)

    $sys = Get-RegPath 'System'
    $sysBad = @($sys.Entries | Where-Object {
        $n = Get-NormalizedEntry $_
        ($n -ne '') -and ($n.StartsWith('c:\workbench\bin\php') -or $n -eq 'c:\composer' -or (Test-Path -LiteralPath (Join-Path $_ 'php.exe')))
    })
    $sd = 'no PHP or C:\composer entries'
    if ($sysBad.Count -gt 0) { $sd = 'found: ' + ($sysBad -join '; ') }
    Add-Check $checks 'system PATH' ($sysBad.Count -eq 0) $sd

    $usr = Get-RegPath 'User'
    $need = @($CurrentLink, $ComposerDir, (Join-Path $ComposerHome 'vendor\bin'))
    $miss = @($need | Where-Object { -not (Test-PathContains $usr.Entries $_) })
    $ud = "has {0} ({1})" -f ($need -join ', '), $usr.Kind
    if ($miss.Count -gt 0) { $ud = 'missing: ' + ($miss -join ', ') }
    Add-Check $checks 'user PATH' ($miss.Count -eq 0) $ud

    $ch = Get-EnvValue 'User' 'COMPOSER_HOME'
    $proc = [Environment]::GetEnvironmentVariable('COMPOSER_HOME', 'Process')
    $okCh = ($ch.Exists -and (Compare-PathEntry $ch.Raw $ComposerHome) -and $proc -and (Compare-PathEntry $proc $ComposerHome))
    Add-Check $checks 'COMPOSER_HOME' $okCh ("registry: {0}; this terminal: {1}" -f $ch.Raw, $proc)

    $wc = Invoke-Native -FilePath 'where.exe' -Arguments @('composer')
    $wcl = @(($wc.StdOut -split "`r?`n") | Where-Object { $_ -ne '' })
    $firstC = ''
    if ($wcl.Count -gt 0) { $firstC = $wcl[0] }
    Add-Check $checks 'where composer' ($firstC -ne '' -and (Get-NormalizedEntry $firstC).StartsWith((Get-NormalizedEntry $ComposerDir) + '\')) ("found: " + ($wcl -join '; '))

    Write-Checks $checks
    Write-Info ("C:\laragon exists: {0}; C:\composer exists: {1}" -f (Test-Path -LiteralPath $LaragonDir), (Test-Path -LiteralPath $OldComposerDir))
    $failed = @($checks | Where-Object { -not $_.Ok } | ForEach-Object { $_.Name })
    if ($failed.Count -gt 0) { $failures++ }
    $res = 'OK'
    if ($failed.Count -gt 0) { $res = 'FAIL' }
    $summary += [pscustomobject]@{ Version = 'environment'; Result = $res; Failed = ($failed -join ', ') }
}

# ---------------------------------------------------------------- composer
if ($Composer) {
    $checks = New-Object System.Collections.ArrayList
    Write-Section 'Composer (through PATH)'
    $cv = Invoke-Native -FilePath 'cmd.exe' -Arguments @('/c', 'composer', '--version', '--no-ansi')
    $cvText = (@((($cv.StdOut + $cv.StdErr).Trim() -split "`r?`n") | Select-Object -First 2) -join ' / ')
    Add-Check $checks 'composer --version' ($cv.ExitCode -eq 0) $cvText
    $cHome = Invoke-Native -FilePath 'cmd.exe' -Arguments @('/c', 'composer', 'config', '--global', 'home', '--no-ansi')
    $cHomeVal = $cHome.StdOut.Trim()
    Add-Check $checks 'composer home' ($cHome.ExitCode -eq 0 -and (Compare-PathEntry $cHomeVal $ComposerHome)) $cHomeVal
    $diag = Invoke-Native -FilePath 'cmd.exe' -Arguments @('/c', 'composer', 'diagnose', '--no-ansi')
    Write-Host '  composer diagnose:' -ForegroundColor White
    foreach ($line in (($diag.StdOut + $diag.StdErr) -split "`r?`n")) { if ($line.Trim() -ne '') { Write-Host "    $line" } }
    Add-Check $checks 'composer diagnose' ($diag.ExitCode -eq 0) "exit code $($diag.ExitCode)"
    Write-Checks $checks
    $failed = @($checks | Where-Object { -not $_.Ok } | ForEach-Object { $_.Name })
    if ($failed.Count -gt 0) { $failures++ }
    $res = 'OK'
    if ($failed.Count -gt 0) { $res = 'FAIL' }
    $summary += [pscustomobject]@{ Version = 'composer'; Result = $res; Failed = ($failed -join ', ') }
}

Write-Section 'Summary'
foreach ($s in $summary) {
    if ($s.Result -eq 'OK') { Write-Mark 'v' ("{0,-36} OK" -f $s.Version) }
    else { Write-Mark 'x' ("{0,-36} FAIL ({1})" -f $s.Version, $s.Failed) }
}
if ($failures -gt 0) { Write-Host ''; Write-Host "FAILED: $failures item(s)." -ForegroundColor Red; exit 1 }
Write-Host ''
Write-Host 'All checks passed.' -ForegroundColor Green
exit 0
