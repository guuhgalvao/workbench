<#
.SYNOPSIS
  Phase 16: checks that the reorganization changed no behavior.

.DESCRIPTION
  -Action Capture  writes the current state to <Dir>\before.
  -Action Compare  writes the current state to <Dir>\after and compares it
                   with <Dir>\before (exit code 1 on any difference).
  -Action Follow   checks that every file renamed by -Commit keeps its
                   history in "git log --follow".
  -Action Times    a clean build in a separate target folder, timed.

  What is captured (each part can be left out with -Skip):
  - tests     the number of tests per test binary and the sorted leaf names
              (the module path changes when a file moves; the name does not),
              for the normal and the ignored tests;
  - help      "wb --help" of every subcommand (recursive), "wb --version" and
              the error of an unknown subcommand;
  - names     the Tauri commands (generate_handler! and #[tauri::command]),
              the front calls, events and mock cases;
  - literals  every string literal of each crate and of the front (import
              paths left out), by scripts\phase16\literals.mjs;
  - outputs   read-only commands of the real wb (the real C:\workbench);
  - profile   "wb php apply-profile <v>" simulated for every real version
              (must say "Nothing to do");
  - doc       the warnings of "cargo doc --no-deps -p workbench-core";
  - screens   the pages of the browser mode (needs the Vite dev server on
              localhost:1420 and Node 24), by scripts\phase16\screens.mjs.

  Read-only: nothing in the repository or in C:\workbench is written.
  Windows PowerShell 5.1, ASCII only.

.EXAMPLE
  .\scripts\phase16\check-unchanged.ps1 -Action Capture
  .\scripts\phase16\check-unchanged.ps1 -Action Compare -Skip screens
  .\scripts\phase16\check-unchanged.ps1 -Action Follow -Commit HEAD
#>
[CmdletBinding()]
param(
    [ValidateSet('Capture', 'Compare', 'Follow', 'Times')]
    [string]$Action = 'Compare',
    [string]$Dir = (Join-Path $env:TEMP 'workbench-phase16'),
    [ValidateSet('tests', 'help', 'names', 'literals', 'outputs', 'profile', 'doc', 'screens')]
    [string[]]$Skip = @(),
    [string]$Commit = 'HEAD',
    [string]$Node = 'C:\workbench\bin\node\node-v24.22.3-win-x64\node.exe',
    [string]$Url = 'http://localhost:1420/'
)

$ErrorActionPreference = 'Stop'
$Repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$Utf8 = New-Object System.Text.UTF8Encoding($false)

function Invoke-Native {
    # Runs a program and returns stdout, stderr and the exit code, without
    # PowerShell turning stderr into errors.
    param([string]$Exe, [string[]]$Arguments = @(), [string]$WorkDir = $Repo, [hashtable]$Env = @{})
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $Exe
    $quoted = foreach ($a in $Arguments) {
        if ($a -match '[\s"]') { '"' + ($a -replace '"', '\"') + '"' } else { $a }
    }
    $psi.Arguments = ($quoted -join ' ')
    $psi.WorkingDirectory = $WorkDir
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.StandardOutputEncoding = $Utf8
    $psi.StandardErrorEncoding = $Utf8
    $psi.CreateNoWindow = $true
    foreach ($k in $Env.Keys) { $psi.EnvironmentVariables[$k] = $Env[$k] }
    $p = [System.Diagnostics.Process]::Start($psi)
    $out = $p.StandardOutput.ReadToEndAsync()
    $err = $p.StandardError.ReadToEndAsync()
    $p.WaitForExit()
    [pscustomobject]@{ Out = $out.Result; Err = $err.Result; Code = $p.ExitCode }
}

function Write-Text([string]$Path, [string[]]$Lines) {
    [System.IO.File]::WriteAllText($Path, (($Lines -join "`n") + "`n"), $Utf8)
}

function Get-Lines([string]$Text) {
    if ($null -eq $Text) { return @() }
    return ($Text -replace "`r", '') -split "`n"
}

# --- tests -------------------------------------------------------------------

function Get-TestList([string[]]$Extra) {
    $r = Invoke-Native 'cargo' (@('test', '--workspace', '--', '--list') + $Extra)
    if ($r.Code -ne 0) { throw "cargo test --list failed ($($r.Code)):`n$($r.Err)" }
    # cargo prints "Running <what> (<exe>)" on stderr and the lists on stdout,
    # in the same order. Stdout has one block per binary, ending in
    # "<n> tests, <m> benchmarks".
    $running = @()
    foreach ($l in (Get-Lines $r.Err)) {
        if ($l -match '^\s*Running (.+) \((.+)\)\s*$') {
            $exe = [System.IO.Path]::GetFileNameWithoutExtension($Matches[2]) -replace '-[0-9a-f]+$', ''
            $running += "$($Matches[1] -replace '\\', '/') [$exe]"
        } elseif ($l -match '^\s*Doc-tests (.+)$') {
            $running += "doc-tests [$($Matches[1])]"
        }
    }
    $blocks = @(); $cur = @()
    foreach ($l in (Get-Lines $r.Out)) {
        if ($l -match '^(.+): test$') { $cur += (($Matches[1] -split '::')[-1]) }
        elseif ($l -match '^\d+ tests?, \d+ benchmarks?$') { $blocks += , @($cur); $cur = @() }
    }
    if ($running.Count -ne $blocks.Count) {
        throw "test binaries ($($running.Count)) and lists ($($blocks.Count)) do not match"
    }
    $out = @()
    for ($i = 0; $i -lt $running.Count; $i++) {
        $names = @($blocks[$i] | Sort-Object)
        $out += "## $($running[$i]): $($names.Count)"
        $out += $names
    }
    return $out
}

function Save-Tests([string]$To) {
    Write-Host '  tests'
    $lines = @('# normal') + (Get-TestList @()) + @('# ignored') + (Get-TestList @('--ignored'))
    Write-Text (Join-Path $To 'tests.txt') $lines
}

# --- help --------------------------------------------------------------------

function Get-Wb {
    $r = Invoke-Native 'cargo' @('build', '-p', 'wb', '--quiet')
    if ($r.Code -ne 0) { throw "cargo build -p wb failed:`n$($r.Err)" }
    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $Repo 'target' }
    return (Join-Path $target 'debug\wb.exe')
}

function Get-HelpTree([string]$Wb, [string[]]$Path, [System.Collections.ArrayList]$Acc) {
    $r = Invoke-Native $Wb ($Path + @('--help'))
    [void]$Acc.Add("### wb $($Path -join ' ') --help (exit $($r.Code))")
    [void]$Acc.Add($r.Out.TrimEnd())
    if ($r.Err) { [void]$Acc.Add('--- stderr'); [void]$Acc.Add($r.Err.TrimEnd()) }
    $inCommands = $false
    foreach ($l in (Get-Lines $r.Out)) {
        if ($l -match '^Commands:') { $inCommands = $true; continue }
        if ($inCommands) {
            if ($l -notmatch '^\s') { break }
            if ($l -match '^\s{2}(\S+)') {
                $sub = $Matches[1] -replace ',$', ''
                if ($sub -ne 'help') { Get-HelpTree $Wb ($Path + @($sub)) $Acc }
            }
        }
    }
}

function Save-Help([string]$To, [string]$Wb) {
    Write-Host '  help'
    $acc = New-Object System.Collections.ArrayList
    Get-HelpTree $Wb @() $acc
    foreach ($extra in @(@('--version'), @('no-such-command'), @('php', 'no-such-command'))) {
        $r = Invoke-Native $Wb $extra
        [void]$acc.Add("### wb $($extra -join ' ') (exit $($r.Code))")
        [void]$acc.Add($r.Out.TrimEnd())
        [void]$acc.Add('--- stderr')
        [void]$acc.Add($r.Err.TrimEnd())
    }
    Write-Text (Join-Path $To 'help.txt') @($acc)
}

# --- names and literals -------------------------------------------------------

function Get-Files([string]$Sub, [string[]]$Ext) {
    Get-ChildItem -Path (Join-Path $Repo $Sub) -Recurse -File |
        Where-Object { $Ext -contains $_.Extension -and $_.FullName -notmatch '\\(target|node_modules|gen)\\' } |
        Sort-Object FullName
}

function Get-AllText([string]$Sub, [string[]]$Ext) {
    $sb = New-Object System.Text.StringBuilder
    foreach ($f in (Get-Files $Sub $Ext)) { [void]$sb.Append([System.IO.File]::ReadAllText($f.FullName)).Append("`n") }
    return $sb.ToString()
}

function Get-Matches([string]$Text, [string]$Pattern, [int]$Group = 1) {
    $opts = [System.Text.RegularExpressions.RegexOptions]::Multiline
    @([regex]::Matches($Text, $Pattern, $opts) | ForEach-Object { $_.Groups[$Group].Value })
}

function Save-Names([string]$To) {
    Write-Host '  names'
    $app = Get-AllText 'src-tauri\src' @('.rs')
    $front = Get-AllText 'src' @('.ts', '.tsx')
    $main = [System.IO.File]::ReadAllText((Join-Path $Repo 'src-tauri\src\main.rs'))
    $handler = ''
    if ($main -match '(?s)generate_handler!\[(.*?)\]') { $handler = $Matches[1] }
    $lines = @('## generate_handler!')
    $lines += @(Get-Matches $handler '([A-Za-z_][A-Za-z0-9_:]*)\s*,?' | ForEach-Object { ($_ -split '::')[-1] } | Sort-Object)
    $lines += '## #[tauri::command]'
    $lines += @(Get-Matches $app '#\[tauri::command[^\]]*\]\s*(?:pub(?:\([a-z]+\))?\s+)?(?:async\s+)?fn\s+(\w+)' | Sort-Object)
    $lines += '## event constants and emits (src-tauri)'
    $lines += @((Get-Matches $app 'const\s+\w+\s*:\s*&str\s*=\s*"([a-z]+(?:-[a-z]+)+)"') +
        (Get-Matches $app '\.emit(?:_to)?\([^"]*"([^"]+)"') | Sort-Object)
    $lines += '## front call("...")'
    $lines += @(Get-Matches $front '\bcall(?:<[^>()]*(?:<[^>]*>)?[^>()]*>)?\(\s*"([^"]+)"' | Sort-Object)
    $lines += '## front on("...")'
    $lines += @(Get-Matches $front '\bon(?:<[^>()]*(?:<[^>]*>)?[^>()]*>)?\(\s*"([^"]+)"' | Sort-Object)
    $lines += '## mock case "..."'
    $lines += @(Get-Matches $front '^\s*case\s+"([^"]+)"\s*:' | Sort-Object)
    Write-Text (Join-Path $To 'names.txt') $lines
}

function Save-Literals([string]$To) {
    Write-Host '  literals'
    $script = Join-Path $PSScriptRoot 'literals.mjs'
    $lines = @()
    foreach ($part in @(@('rust', 'crates\workbench-core'), @('rust', 'crates\wb'), @('rust', 'src-tauri\src'), @('ts', 'src'))) {
        $r = Invoke-Native $Node @($script, $part[0], (Join-Path $Repo $part[1]))
        if ($r.Code -ne 0) { throw "literals.mjs failed: $($r.Err)" }
        $lines += "## $($part[1])"
        $lines += (Get-Lines $r.Out.TrimEnd())
    }
    Write-Text (Join-Path $To 'literals.txt') $lines
}

# --- outputs and profile -----------------------------------------------------

function Save-Outputs([string]$To, [string]$Wb) {
    Write-Host '  outputs'
    $acc = @()
    foreach ($cmd in @(
            @('php', 'list'), @('php', 'current'), @('node', 'list'), @('pnpm', 'list'),
            @('python', 'list'), @('uv', 'list'), @('mysql', 'list'), @('postgres', 'list'),
            @('nginx', 'list'), @('mailpit', 'list'), @('cloudflared', 'list'),
            @('site', 'list', '--json'), @('php', 'profile', 'show', '--json'), @('ssl', 'status'),
            @('hosts', 'show'), @('db', 'config'))) {
        $r = Invoke-Native $Wb $cmd
        $acc += "### wb $($cmd -join ' ') (exit $($r.Code))"
        $acc += $r.Out.TrimEnd()
        if ($r.Err) { $acc += '--- stderr'; $acc += $r.Err.TrimEnd() }
    }
    Write-Text (Join-Path $To 'outputs.txt') $acc
}

function Save-Profile([string]$To, [string]$Wb) {
    Write-Host '  profile'
    $acc = @(); $bad = 0
    $versions = Get-ChildItem 'C:\workbench\bin\php' -Directory |
        Where-Object { $_.Name -match '^php-(\d+\.\d+\.\d+)' } |
        ForEach-Object { if ($_.Name -match '^php-(\d+\.\d+\.\d+)') { $Matches[1] } } | Sort-Object -Unique
    foreach ($v in $versions) {
        $r = Invoke-Native $Wb @('php', 'apply-profile', $v)
        $ok = ($r.Code -eq 0) -and ($r.Out -match 'Nothing to do')
        if (-not $ok) { $bad++ }
        $acc += "### wb php apply-profile $v (exit $($r.Code)) nothing-to-do=$ok"
        $acc += $r.Out.TrimEnd()
    }
    Write-Text (Join-Path $To 'profile.txt') $acc
    if ($bad -gt 0) { Write-Warning "apply-profile is not 'Nothing to do' for $bad version(s)" }
}

function Save-Doc([string]$To) {
    Write-Host '  doc'
    $r = Invoke-Native 'cargo' @('doc', '--no-deps', '-p', 'workbench-core', '--quiet')
    $warn = @(Get-Lines $r.Err | Where-Object { $_ -match '^warning' } | Sort-Object)
    Write-Text (Join-Path $To 'doc.txt') (@("exit $($r.Code)", "warnings $($warn.Count)") + $warn)
}

function Save-Screens([string]$To) {
    Write-Host '  screens'
    $shots = Join-Path $To 'screens'
    New-Item -ItemType Directory -Force $shots | Out-Null
    Get-ChildItem $shots -Filter *.png | Remove-Item -Force
    $r = Invoke-Native $Node @((Join-Path $PSScriptRoot 'screens.mjs'), $Url, $shots)
    if ($r.Code -ne 0) { throw "screens.mjs failed ($($r.Code)):`n$($r.Out)`n$($r.Err)" }
}

function Save-All([string]$To, [switch]$Fresh) {
    # Compare starts from an empty "after"; Capture rewrites only the parts
    # it captures, so one part can be captured again with -Skip.
    if ($Fresh -and (Test-Path $To)) {
        Get-ChildItem $To -Recurse -File | Remove-Item -Force
    }
    New-Item -ItemType Directory -Force $To | Out-Null
    $head = (Invoke-Native 'git' @('rev-parse', '--short', 'HEAD')).Out.Trim()
    Write-Host "Capturing at $head into $To"
    Write-Text (Join-Path $To 'commit.txt') @($head)
    $wb = $null
    if (-not ($Skip -contains 'tests')) { Save-Tests $To }
    if (-not ($Skip -contains 'help') -or -not ($Skip -contains 'outputs') -or -not ($Skip -contains 'profile')) { $wb = Get-Wb }
    if (-not ($Skip -contains 'help')) { Save-Help $To $wb }
    if (-not ($Skip -contains 'names')) { Save-Names $To }
    if (-not ($Skip -contains 'literals')) { Save-Literals $To }
    if (-not ($Skip -contains 'outputs')) { Save-Outputs $To $wb }
    if (-not ($Skip -contains 'profile')) { Save-Profile $To $wb }
    if (-not ($Skip -contains 'doc')) { Save-Doc $To }
    if (-not ($Skip -contains 'screens')) { Save-Screens $To }
}

# --- compare -----------------------------------------------------------------

function Compare-Png([string]$A, [string]$B) {
    if ((Get-FileHash $A).Hash -eq (Get-FileHash $B).Hash) { return 0 }
    Add-Type -AssemblyName System.Drawing
    $x = New-Object System.Drawing.Bitmap $A
    $y = New-Object System.Drawing.Bitmap $B
    try {
        if ($x.Width -ne $y.Width -or $x.Height -ne $y.Height) { return -1 }
        $rect = New-Object System.Drawing.Rectangle 0, 0, $x.Width, $x.Height
        $fmt = [System.Drawing.Imaging.PixelFormat]::Format32bppArgb
        $dx = $x.LockBits($rect, 'ReadOnly', $fmt); $dy = $y.LockBits($rect, 'ReadOnly', $fmt)
        $n = $dx.Stride * $x.Height
        $bx = New-Object byte[] $n; $by = New-Object byte[] $n
        [System.Runtime.InteropServices.Marshal]::Copy($dx.Scan0, $bx, 0, $n)
        [System.Runtime.InteropServices.Marshal]::Copy($dy.Scan0, $by, 0, $n)
        $x.UnlockBits($dx); $y.UnlockBits($dy)
        $diff = 0
        for ($i = 0; $i -lt $n; $i += 4) {
            if ($bx[$i] -ne $by[$i] -or $bx[$i + 1] -ne $by[$i + 1] -or $bx[$i + 2] -ne $by[$i + 2] -or $bx[$i + 3] -ne $by[$i + 3]) { $diff++ }
        }
        return $diff
    } finally { $x.Dispose(); $y.Dispose() }
}

function Compare-Dirs([string]$Before, [string]$After) {
    $fail = 0
    foreach ($name in @('tests.txt', 'help.txt', 'names.txt', 'literals.txt', 'outputs.txt', 'profile.txt', 'doc.txt')) {
        $a = Join-Path $Before $name; $b = Join-Path $After $name
        if (-not (Test-Path $b)) { continue }
        if (-not (Test-Path $a)) { Write-Warning "$name missing in before"; $fail++; continue }
        $la = Get-Lines ([System.IO.File]::ReadAllText($a)); $lb = Get-Lines ([System.IO.File]::ReadAllText($b))
        $d = @(Compare-Object $la $lb -SyncWindow 2000)
        if ($d.Count -eq 0) { Write-Host "  same      $name" }
        else {
            $fail++
            Write-Host "  DIFFERENT $name ($($d.Count) lines)" -ForegroundColor Red
            $d | Select-Object -First 40 | ForEach-Object { Write-Host "    $($_.SideIndicator) $($_.InputObject)" }
        }
    }
    $sa = Join-Path $Before 'screens'; $sb = Join-Path $After 'screens'
    if (Test-Path $sb) {
        foreach ($f in (Get-ChildItem $sb -Filter *.png | Sort-Object Name)) {
            $a = Join-Path $sa $f.Name
            if (-not (Test-Path $a)) { Write-Warning "screen $($f.Name) missing in before"; $fail++; continue }
            $px = Compare-Png $a $f.FullName
            if ($px -eq 0) { Write-Host "  same      screens\$($f.Name)" }
            else { $fail++; Write-Host "  DIFFERENT screens\$($f.Name) ($px pixels; -1 = size)" -ForegroundColor Red }
        }
    }
    return $fail
}

# --- follow ------------------------------------------------------------------

function Test-Follow {
    $r = Invoke-Native 'git' @('diff-tree', '-r', '-M', '--name-status', '--no-commit-id', "$Commit^", $Commit)
    if ($r.Code -ne 0) { throw "git diff-tree failed: $($r.Err)" }
    $renames = @(Get-Lines $r.Out | Where-Object { $_ -match '^R\d*\t' })
    $bad = 0
    foreach ($l in $renames) {
        $p = $l -split "`t"
        $log = Invoke-Native 'git' @('log', '--follow', '--format=%h', $Commit, '--', $p[2])
        $n = @(Get-Lines $log.Out | Where-Object { $_ }).Count
        if ($n -lt 2) { $bad++; Write-Host "  NO HISTORY $($p[1]) -> $($p[2])" -ForegroundColor Red }
        else { Write-Host "  $n commits  $($p[1]) -> $($p[2])" }
    }
    Write-Host "$($renames.Count) renames, $bad without history"
    if ($bad -gt 0) { exit 1 }
}

# --- times -------------------------------------------------------------------

function Measure-Times {
    $target = Join-Path $Dir 'target-times'
    if (Test-Path $target) { throw "$target exists: remove it first for a clean build" }
    $envs = @{ CARGO_TARGET_DIR = $target }
    foreach ($step in @(
            @('build', '--workspace', '--quiet'),
            @('test', '--workspace', '--no-run', '--quiet'),
            @('test', '--workspace', '--quiet', '--no-fail-fast'))) {
        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        $r = Invoke-Native 'cargo' $step $Repo $envs
        $sw.Stop()
        Write-Host ("  cargo {0,-40} exit {1}  {2,6:N0} s" -f ($step -join ' '), $r.Code, $sw.Elapsed.TotalSeconds)
    }
}

switch ($Action) {
    'Capture' { Save-All (Join-Path $Dir 'before') }
    'Compare' {
        Save-All (Join-Path $Dir 'after') -Fresh
        $fail = Compare-Dirs (Join-Path $Dir 'before') (Join-Path $Dir 'after')
        if ($fail -gt 0) { Write-Host "$fail difference(s)" -ForegroundColor Red; exit 1 }
        Write-Host 'Nothing changed.'
    }
    'Follow' { Test-Follow }
    'Times' { Measure-Times }
}
