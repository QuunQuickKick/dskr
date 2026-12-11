#requires -Version 5.1
<#
.SYNOPSIS
    dskr の Windows ベンチマークハーネス。

.DESCRIPTION
    空ファイルのフィクスチャを作り、dskr の wall time / 最大ワーキングセット /
    CPU 時間を測ります。ウォームアップの後に指定回数だけ測定し、各回の値を
    TSV で、中央値を標準出力に出力します。

    複数のバイナリを指定すると、同じ回の中で順番に実行します。ベースラインと
    改善版を交互に測ることで、熱やバックグラウンド負荷の偏りを減らせます。

    出力には OS・CPU・スレッド数・メモリ・ファイルシステム・Defender の状態・
    フィクスチャの形・dskr のバージョンと SHA-256 を記録します。絶対パスは
    出力せず、フィクスチャは <base> に置き換えます。

.PARAMETER Bin
    測定する dskr.exe。複数指定できます。省略時は target\release\dskr.exe。

.PARAMETER Label
    Bin に対応する識別子。省略時は実行ファイル名 (拡張子なし) です。

.PARAMETER Sizes
    ファイル数の一覧。既定は 10000,100000。

.PARAMETER FilesPerDir
    1 ディレクトリあたりのファイル数。既定 1000。

.PARAMETER FileSize
    各ファイルのサイズ (バイト)。既定 0。

.PARAMETER Repeats
    測定回数。既定 5。

.PARAMETER Warmup
    測定前のウォームアップ回数。既定 1。

.PARAMETER Base
    フィクスチャ置き場。既定 %TEMP%\dskr-bench。

.PARAMETER Out
    TSV の出力先。既定 <Base>\bench.tsv。

.PARAMETER CreateOnly
    フィクスチャを作成して終了する (測定しない)。

.EXAMPLE
    scripts\bench-windows.ps1 -CreateOnly -Sizes 100000,1000000

.EXAMPLE
    scripts\bench-windows.ps1 -Bin .\old\dskr.exe,.\new\dskr.exe `
        -Label baseline,improved -Sizes 100000,1000000
#>
param(
    [string[]]$Bin = @(""),
    [string[]]$Label = @(),
    [int[]]$Sizes = @(10000, 100000),
    [int]$FilesPerDir = 1000,
    [long]$FileSize = 0,
    [int]$Repeats = 5,
    [int]$Warmup = 1,
    [string]$Base = "",
    [string]$Out = "",
    [switch]$CreateOnly
)

$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
if ($Bin.Count -eq 1 -and [string]::IsNullOrWhiteSpace($Bin[0])) {
    $Bin = @(Join-Path $RepoRoot "target\release\dskr.exe")
}
$Bin = $Bin | ForEach-Object { (Resolve-Path $_).Path }
if ($Label.Count -eq 0) {
    $Label = $Bin | ForEach-Object { [IO.Path]::GetFileNameWithoutExtension($_) }
}
if ($Label.Count -ne $Bin.Count) {
    throw "-Label の個数 ($($Label.Count)) が -Bin の個数 ($($Bin.Count)) と一致しません。"
}
foreach ($b in $Bin) {
    if (-not (Test-Path $b)) {
        throw ("実行ファイルが見つかりません: {0}" -f [IO.Path]::GetFileName($b))
    }
}
if ($Repeats -lt 1) { throw "-Repeats は 1 以上にしてください。" }
if ($Warmup -lt 0) { throw "-Warmup は 0 以上にしてください。" }
if ($FilesPerDir -lt 1) { throw "-FilesPerDir は 1 以上にしてください。" }

if ([string]::IsNullOrWhiteSpace($Base)) {
    $Base = Join-Path $env:TEMP "dskr-bench"
}
if ([string]::IsNullOrWhiteSpace($Out)) {
    $Out = Join-Path $Base "bench.tsv"
}
New-Item -ItemType Directory -Force -Path $Base | Out-Null

function Get-Median([double[]]$values) {
    if ($values.Count -eq 0) { return 0 }
    $sorted = @($values | Sort-Object)
    $mid = [int][math]::Floor($sorted.Count / 2)
    if ($sorted.Count % 2 -eq 1) { return $sorted[$mid] }
    return ($sorted[$mid - 1] + $sorted[$mid]) / 2
}

function Ensure-Fixture([int]$count) {
    $root = Join-Path $Base ("data\{0}" -f $count)
    $ready = Join-Path $root ".ready"
    if (Test-Path $ready) { return $root }

    $dirCount = [int][math]::Ceiling($count / $FilesPerDir)
    $bytes = if ($FileSize -gt 0) { [byte[]]::new($FileSize) } else { $null }
    $created = 0
    for ($d = 0; $d -lt $dirCount; $d++) {
        $dir = Join-Path $root ("d{0:D4}" -f $d)
        [IO.Directory]::CreateDirectory($dir) | Out-Null
        $n = [math]::Min($FilesPerDir, $count - $d * $FilesPerDir)
        for ($i = 0; $i -lt $n; $i++) {
            $path = Join-Path $dir ("f{0:D6}" -f $i)
            if ($null -eq $bytes) {
                [IO.File]::Create($path).Dispose()
            } else {
                [IO.File]::WriteAllBytes($path, $bytes)
            }
            $created++
        }
        if ($d % 50 -eq 0) {
            Write-Progress -Activity "フィクスチャ作成" -Status ("{0} / {1}" -f $created, $count) `
                -PercentComplete ([math]::Min(100, 100 * $created / $count))
        }
    }
    Write-Progress -Activity "フィクスチャ作成" -Completed
    Set-Content -Path $ready -Value "ok"
    return $root
}

function Measure-One([string]$exe, [string]$root) {
    $stdout = Join-Path $Base "stdout.txt"
    $stderr = Join-Path $Base "stderr.txt"
    $argList = @(
        "--no-tui", "--format", "report", "--color", "never",
        ('"{0}"' -f $root)
    )
    $sw = [Diagnostics.Stopwatch]::StartNew()
    $p = Start-Process -FilePath $exe -ArgumentList $argList -NoNewWindow -PassThru `
        -RedirectStandardOutput $stdout -RedirectStandardError $stderr
    $peak = 0L
    while (-not $p.HasExited) {
        try {
            $p.Refresh()
            if ($p.PeakWorkingSet64 -gt $peak) { $peak = $p.PeakWorkingSet64 }
        } catch { }
        Start-Sleep -Milliseconds 5
    }
    $sw.Stop()
    try {
        $p.Refresh()
        if ($p.PeakWorkingSet64 -gt $peak) { $peak = $p.PeakWorkingSet64 }
    } catch { }
    $cpu = 0.0
    try { $cpu = $p.TotalProcessorTime.TotalSeconds } catch { }
    [pscustomobject]@{
        WallMs  = [int]$sw.ElapsedMilliseconds
        PeakMiB = [math]::Round($peak / 1MB, 1)
        CpuSec  = [math]::Round($cpu, 2)
        Exit    = $p.ExitCode
    }
}

$osText = [Environment]::OSVersion.VersionString
$cpuName = "unknown"
try {
    $cpuName = (Get-CimInstance Win32_Processor -ErrorAction Stop |
        Select-Object -First 1).Name.Trim()
} catch { }
$memGiB = 0.0
try {
    $memGiB = [math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB, 1)
} catch { }
$fileSystem = "unknown"
try {
    $drive = (Get-Item $Base).PSDrive.Name
    $fileSystem = (Get-Volume -DriveLetter $drive -ErrorAction Stop).FileSystem
} catch { }
$defender = "unknown"
try {
    $mp = Get-MpComputerStatus -ErrorAction Stop
    $defender = if ($mp.RealTimeProtectionEnabled) { "on" } else { "off" }
} catch { }

# フィクスチャを先に作る (測定は作成後のみ)。
$roots = @{}
foreach ($size in $Sizes) {
    $roots[$size] = Ensure-Fixture $size
}
if ($CreateOnly) {
    Write-Host "フィクスチャ: <base>\data\<count>"
    return
}

$lines = New-Object System.Collections.Generic.List[string]
$lines.Add(("# generated_at={0}" -f (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")))
$lines.Add(("# os={0}" -f $osText))
$lines.Add(("# cpu={0}" -f $cpuName))
$lines.Add(("# threads={0}" -f [Environment]::ProcessorCount))
$lines.Add(("# memory_gib={0}" -f $memGiB))
$lines.Add(("# filesystem={0}" -f $fileSystem))
$lines.Add(("# defender={0}" -f $defender))
$lines.Add(("# cache=warm"))
$lines.Add(("# files_per_dir={0}" -f $FilesPerDir))
$lines.Add(("# file_size={0}" -f $FileSize))
$lines.Add(("# repeats={0}" -f $Repeats))
$lines.Add(("# warmup={0}" -f $Warmup))
for ($b = 0; $b -lt $Bin.Count; $b++) {
    $version = "unknown"
    try { $version = (& $Bin[$b] --version 2>$null) } catch { }
    $hash = (Get-FileHash -Path $Bin[$b] -Algorithm SHA256).Hash.ToLower()
    $lines.Add(("# bin_label={0} version={1} sha256={2}" -f $Label[$b], $version, $hash))
}
$lines.Add("label`tcount`trun`twall_ms`tpeak_mib`tcpu_s`texit")

$summary = @()
foreach ($size in $Sizes) {
    $root = $roots[$size]

    for ($w = 1; $w -le $Warmup; $w++) {
        for ($b = 0; $b -lt $Bin.Count; $b++) {
            [void](Measure-One $Bin[$b] $root)
        }
    }

    $samples = @{}
    for ($b = 0; $b -lt $Bin.Count; $b++) {
        $samples[$Label[$b]] = New-Object System.Collections.Generic.List[object]
    }
    for ($r = 1; $r -le $Repeats; $r++) {
        for ($b = 0; $b -lt $Bin.Count; $b++) {
            $m = Measure-One $Bin[$b] $root
            $samples[$Label[$b]].Add($m)
            $lines.Add(("{0}`t{1}`t{2}`t{3}`t{4}`t{5}`t{6}" -f `
                $Label[$b], $size, $r, $m.WallMs, $m.PeakMiB, $m.CpuSec, $m.Exit))
        }
    }

    for ($b = 0; $b -lt $Bin.Count; $b++) {
        $binLabel = $Label[$b]
        $s = $samples[$binLabel]
        $summary += [pscustomobject]@{
            Label   = $binLabel
            Count   = $size
            WallMs  = Get-Median @($s | ForEach-Object { $_.WallMs })
            PeakMiB = Get-Median @($s | ForEach-Object { $_.PeakMiB })
            CpuSec  = Get-Median @($s | ForEach-Object { $_.CpuSec })
        }
    }
}

[IO.File]::WriteAllLines($Out, $lines, (New-Object Text.UTF8Encoding($false)))
Write-Host ""
Write-Host ("TSV: {0}" -f [IO.Path]::GetFileName($Out))
Write-Host ""
$summary | Format-Table -AutoSize | Out-String | Write-Host
