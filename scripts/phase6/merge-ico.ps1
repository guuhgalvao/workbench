<#
.SYNOPSIS
  Merges two .ico files: the layers up to 32 px from -Small and the layers
  from 48 px up from -Normal (phase 6: workbench-icon-small.svg is drawn for
  16 to 32 px, workbench-icon.svg for the rest).

.DESCRIPTION
  Without -Out, only lists the layers of both files and what the merged
  file would have. With -Out, writes it (PNG-compressed layers are copied
  as they are). Windows PowerShell 5.1, .NET only.

.EXAMPLE
  npx tauri icon docs\design\icon\workbench-icon-small.svg -o $env:TEMP\icon-small
  npx tauri icon docs\design\icon\workbench-icon.svg -o $env:TEMP\icon-normal
  .\scripts\phase6\merge-ico.ps1 -Small $env:TEMP\icon-small\icon.ico -Normal $env:TEMP\icon-normal\icon.ico -Out src-tauri\icons\icon.ico
#>
param(
    [Parameter(Mandatory = $true)][string]$Small,
    [Parameter(Mandatory = $true)][string]$Normal,
    [string]$Out,
    [int]$SmallMax = 32
)

$ErrorActionPreference = 'Stop'

function Read-Ico([string]$Path) {
    $bytes = [IO.File]::ReadAllBytes((Resolve-Path $Path))
    if ([BitConverter]::ToUInt16($bytes, 0) -ne 0 -or [BitConverter]::ToUInt16($bytes, 2) -ne 1) {
        throw "${Path}: not an .ico file"
    }
    $count = [BitConverter]::ToUInt16($bytes, 4)
    $layers = @()
    for ($i = 0; $i -lt $count; $i++) {
        $o = 6 + 16 * $i
        $w = $bytes[$o]; if ($w -eq 0) { $w = 256 }
        $h = $bytes[$o + 1]; if ($h -eq 0) { $h = 256 }
        $size = [BitConverter]::ToUInt32($bytes, $o + 8)
        $offset = [BitConverter]::ToUInt32($bytes, $o + 12)
        $data = New-Object byte[] $size
        [Array]::Copy($bytes, $offset, $data, 0, $size)
        $layers += [pscustomobject]@{
            Width  = [int]$w
            Height = [int]$h
            Entry  = $bytes[$o..($o + 7)]
            Data   = $data
        }
    }
    return $layers
}

$s = Read-Ico $Small
$n = Read-Ico $Normal
Write-Output ("Small:  {0}" -f (($s | ForEach-Object { $_.Width }) -join ', '))
Write-Output ("Normal: {0}" -f (($n | ForEach-Object { $_.Width }) -join ', '))

$merged = @($s | Where-Object { $_.Width -le $SmallMax }) + @($n | Where-Object { $_.Width -gt $SmallMax })
$merged = $merged | Sort-Object Width
Write-Output ("Merged: {0} (up to {1} px from the small icon)" -f (($merged | ForEach-Object { $_.Width }) -join ', '), $SmallMax)

if (-not $Out) {
    Write-Output ''
    Write-Output 'Simulation: nothing was written. Give -Out <file.ico> to write it.'
    return
}

$ms = New-Object IO.MemoryStream
$bw = New-Object IO.BinaryWriter($ms)
$bw.Write([UInt16]0); $bw.Write([UInt16]1); $bw.Write([UInt16]$merged.Count)
$offset = 6 + 16 * $merged.Count
foreach ($l in $merged) {
    $bw.Write([byte[]]$l.Entry)
    $bw.Write([UInt32]$l.Data.Length)
    $bw.Write([UInt32]$offset)
    $offset += $l.Data.Length
}
foreach ($l in $merged) { $bw.Write([byte[]]$l.Data) }
$bw.Flush()
$target = [IO.Path]::GetFullPath((Join-Path (Get-Location) $Out))
[IO.File]::WriteAllBytes($target, $ms.ToArray())
Write-Output "Written: $target ($($ms.Length) bytes)"
