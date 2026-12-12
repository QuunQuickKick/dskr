#requires -Version 5.1
<#
.SYNOPSIS
    dskr の Windows ベンチマークハーネス。

.DESCRIPTION
    空ファイル (または指定サイズ) のフィクスチャを作り、dskr と、見つかれば
    gdu / dua の wall time / 最大ワーキングセット / CPU 時間を測ります。
    ウォームアップの後に指定回数だけ測定し、各回の値を TSV で、中央値を
    標準出力に出力します。

    複数のバイナリを指定すると、同じ回の中で順番に実行します。ベースラインと
    改善版を交互に測ることで、熱やバックグラウンド負荷の偏りを減らせます。
    gdu / dua も同じ回の末尾で測ります。

    出力には OS・CPU・スレッド数・メモリ・ファイルシステム・Defender の状態・
    フィクスチャの形・dskr のバージョンと SHA-256・比較ツールのバージョンを
    記録します。絶対パスは出力せず、フィクスチャは `%TEMP%` / `~` /
    `<custom>` に置き換えます。

    フィクスチャのマーカーはルートの外に置くため、走査対象に混ざりません。
    ファイル数・1 ディレクトリあたりの数・サイズ・隠し / ハードリンクの割合が
    変わった場合は作り直します。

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

.PARAMETER HiddenRatio
    各ディレクトリ先頭からドット始まりにする割合 (0-100)。既定 0。

.PARAMETER HardlinkRatio
    各ディレクトリ先頭から最初のファイルへのハードリンクにする割合 (0-100)。
    既定 0。NTFS などハードリンクをサポートするファイルシステムが必要です。

.PARAMETER Repeats
    測定回数。既定 5。

.PARAMETER Warmup
    測定前のウォームアップ回数。既定 1 (dskr のみ)。

.PARAMETER Tools
    比較する外部ツール。既定は gdu,dua。`-Tools @()` で無効化できます。

.PARAMETER GduCmd
    gdu のコマンド。既定 "gdu -n"。

.PARAMETER DuaCmd
    dua のコマンド。既定 "dua aggregate"。

.PARAMETER DskrFormat
    dskr の出力形式。既定 report。

.PARAMETER DskrArgs
    dskr に追加する引数 (例 "--exclude-hidden")。

.PARAMETER Base
    フィクスチャ置き場。既定 %TEMP%\dskr-bench。

.PARAMETER Out
    TSV の出力先。既定 <Base>\bench.tsv。

.PARAMETER Commit
    メタデータに記録するコミット。省略時は target\ 配下のバイナリだけ
    リポジトリから補います。

.PARAMETER Strict
    指定したツールが見つからない場合、または測定が 0 以外で終了した場合に
    エラー終了します。

.PARAMETER NoSummary
    中央値サマリを表示しません。

.PARAMETER CreateOnly
    フィクスチャを作成して終了する (測定しない)。

.EXAMPLE
    scripts\bench-windows.ps1 -CreateOnly -Sizes 100000,1000000

.EXAMPLE
    scripts\bench-windows.ps1 -Bin .\old\dskr.exe,.\new\dskr.exe `
        -Label baseline,improved -Sizes 100000,1000000

.EXAMPLE
    scripts\bench-windows.ps1 -Sizes 100000 -Tools gdu -Strict
#>
param(
    [string[]]$Bin = @(""),
    [string[]]$Label = @(),
    [int[]]$Sizes = @(10000, 100000),
    [int]$FilesPerDir = 1000,
    [long]$FileSize = 0,
    [int]$HiddenRatio = 0,
    [int]$HardlinkRatio = 0,
    [int]$Repeats = 5,
    [int]$Warmup = 1,
    [string[]]$Tools = @("gdu", "dua"),
    [string]$GduCmd = "gdu -n",
    [string]$DuaCmd = "dua aggregate",
    [string]$DskrFormat = "report",
    [string]$DskrArgs = "",
    [string]$Base = "",
    [string]$Out = "",
    [string]$Commit = "",
    [switch]$Strict,
    [switch]$NoSummary,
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
if ($FileSize -lt 0) { throw "-FileSize は 0 以上にしてください。" }
if ($HiddenRatio -lt 0 -or $HiddenRatio -gt 100) { throw "-HiddenRatio は 0〜100 にしてください。" }
if ($HardlinkRatio -lt 0 -or $HardlinkRatio -gt 100) { throw "-HardlinkRatio は 0〜100 にしてください。" }
foreach ($size in $Sizes) {
    if ($size -lt 1) { throw "-Sizes は 1 以上にしてください。" }
}
$formats = @("report", "tree", "flat", "markdown", "html", "json", "csv")
if ($formats -notcontains $DskrFormat) {
    throw ("-DskrFormat が不正です: {0} ({1} から指定してください)" -f $DskrFormat, ($formats -join " / "))
}
$toolNames = @("gdu", "dua")
$Tools = @($Tools | Where-Object { -not [string]::IsNullOrWhiteSpace($_) })
foreach ($tool in $Tools) {
    if ($toolNames -notcontains $tool) {
        throw ("-Tools が不正です: {0} (gdu / dua から指定してください)" -f $tool)
    }
}
$allLabels = @($Label) + @($Tools)
$duplicates = @($allLabels | Group-Object | Where-Object { $_.Count -gt 1 } | ForEach-Object { $_.Name })
if ($duplicates.Count -gt 0) {
    throw ("-Label と -Tools の識別子が重複しています: {0}" -f ($duplicates -join ", "))
}

if ([string]::IsNullOrWhiteSpace($Base)) {
    $Base = Join-Path $env:TEMP "dskr-bench"
}
if ([string]::IsNullOrWhiteSpace($Out)) {
    $Out = Join-Path $Base "bench.tsv"
}
New-Item -ItemType Directory -Force -Path $Base | Out-Null
$dataRoot = Join-Path $Base "data"
New-Item -ItemType Directory -Force -Path $dataRoot | Out-Null

function Split-CommandLine([string]$text) {
    $items = New-Object System.Collections.Generic.List[string]
    foreach ($m in [regex]::Matches($text, '"([^"]*)"|(\S+)')) {
        if ($m.Groups[1].Success) {
            $items.Add($m.Groups[1].Value)
        } else {
            $items.Add($m.Groups[2].Value)
        }
    }
    return $items.ToArray()
}

function ConvertTo-CommandArgument([string]$value) {
    if ($value -eq "") { return '""' }
    if ($value -match '[\s"]') {
        return '"' + ($value -replace '"', '\"') + '"'
    }
    return $value
}

function Resolve-ToolCommand([string]$command) {
    $tokens = @(Split-CommandLine $command)
    if ($tokens.Count -eq 0) { return $null }
    $resolved = Get-Command $tokens[0] -ErrorAction SilentlyContinue
    if (-not $resolved) { return $null }
    $exe = if ($resolved.Source) { $resolved.Source } else { $resolved.Path }
    if ([string]::IsNullOrWhiteSpace($exe)) { return $null }
    $arguments = @()
    if ($tokens.Count -gt 1) {
        $arguments = $tokens[1..($tokens.Count - 1)]
    }
    return [pscustomobject]@{ Exe = $exe; Args = $arguments }
}

function Get-ToolVersion([string]$exe) {
    try {
        $line = (& $exe --version 2>$null | Select-Object -First 1)
        if (-not [string]::IsNullOrWhiteSpace($line)) {
            return (($line -replace '\s+', ' ').Trim())
        }
    } catch { }
    return "unknown"
}

function Get-DisplayPath([string]$path) {
    $display = $path
    foreach ($prefix in @($env:TEMP, $env:TMP)) {
        if (-not [string]::IsNullOrWhiteSpace($prefix) -and
            $display.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) {
            return '%TEMP%' + $display.Substring($prefix.Length)
        }
    }
    if (-not [string]::IsNullOrWhiteSpace($env:USERPROFILE) -and
        $display.StartsWith($env:USERPROFILE, [StringComparison]::OrdinalIgnoreCase)) {
        return '~' + $display.Substring($env:USERPROFILE.Length)
    }
    return '<custom>'
}

function Get-Median([double[]]$values) {
    if ($values.Count -eq 0) { return 0 }
    $sorted = @($values | Sort-Object)
    $mid = [int][math]::Floor($sorted.Count / 2)
    if ($sorted.Count % 2 -eq 1) { return $sorted[$mid] }
    return ($sorted[$mid - 1] + $sorted[$mid]) / 2
}

$toolConfigs = @{}
foreach ($tool in $Tools) {
    $command = switch ($tool) {
        "gdu" { $GduCmd }
        "dua" { $DuaCmd }
    }
    $resolved = Resolve-ToolCommand $command
    # CreateOnly は比較ツールを使わないため、欠落をエラーにしない。
    if ($Strict -and -not $CreateOnly -and -not $resolved) {
        throw ("エラー: tool={0} が見つかりません (-Strict)" -f $tool)
    }
    $toolConfigs[$tool] = [pscustomobject]@{
        Name     = $tool
        Command  = $command
        Resolved = $resolved
    }
}
$availableTools = @($Tools | Where-Object { $toolConfigs[$_].Resolved })

if ($HardlinkRatio -gt 0 -and -not ("DskrBenchNative" -as [type])) {
    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class DskrBenchNative {
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    public static extern bool CreateHardLink(string lpFileName, string lpExistingFileName, IntPtr lpSecurityAttributes);
}
"@
}

function Ensure-Fixture([int]$count) {
    $root = Join-Path $dataRoot $count
    $marker = Join-Path $dataRoot ("{0}.marker" -f $count)
    $want = "count={0} files_per_dir={1} file_size={2} hidden_ratio={3} hardlink_ratio={4}" -f `
        $count, $FilesPerDir, $FileSize, $HiddenRatio, $HardlinkRatio
    if ((Test-Path $marker) -and ((Get-Content $marker -Raw).Trim() -eq $want)) {
        return $root
    }

    # 旧ハーネスの .ready は走査対象に混ざっていた。既定の形だけ引き継ぐ。
    $legacy = Join-Path $root ".ready"
    if (-not (Test-Path $marker) -and (Test-Path $legacy) -and
        $FilesPerDir -eq 1000 -and $FileSize -eq 0 -and
        $HiddenRatio -eq 0 -and $HardlinkRatio -eq 0) {
        Remove-Item $legacy -Force
        [IO.File]::WriteAllText($marker, $want)
        return $root
    }

    Write-Host ("フィクスチャを生成: <base>\data\{0} ({0} files)" -f $count)
    Remove-Item $marker -Force -ErrorAction SilentlyContinue
    if (Test-Path $root) {
        Remove-Item $root -Recurse -Force
    }
    [IO.Directory]::CreateDirectory($root) | Out-Null

    $dirCount = [int][math]::Ceiling($count / $FilesPerDir)
    $bytes = if ($FileSize -gt 0) { [byte[]]::new($FileSize) } else { $null }
    $created = 0
    for ($d = 0; $d -lt $dirCount; $d++) {
        $dir = Join-Path $root ("d{0:D4}" -f $d)
        [IO.Directory]::CreateDirectory($dir) | Out-Null
        $n = [math]::Min($FilesPerDir, $count - $d * $FilesPerDir)
        $target = ""
        for ($i = 0; $i -lt $n; $i++) {
            $name = "f{0:D6}" -f $i
            $bucket = [math]::Floor($i * 100 / $FilesPerDir)
            if ($HiddenRatio -gt 0 -and $bucket -lt $HiddenRatio) {
                $name = "." + $name
            }
            $path = Join-Path $dir $name
            $isLink = ($HardlinkRatio -gt 0 -and $i -gt 0 -and $bucket -lt $HardlinkRatio)
            if ($isLink) {
                if (-not [DskrBenchNative]::CreateHardLink($path, $target, [IntPtr]::Zero)) {
                    throw ("ハードリンクを作成できません: {0}" -f [IO.Path]::GetFileName($path))
                }
            } elseif ($null -eq $bytes) {
                [IO.File]::Create($path).Dispose()
            } else {
                [IO.File]::WriteAllBytes($path, $bytes)
            }
            if ($target -eq "") { $target = $path }
            $created++
        }
        if ($d % 50 -eq 0) {
            Write-Progress -Activity "フィクスチャ作成" -Status ("{0} / {1}" -f $created, $count) `
                -PercentComplete ([math]::Min(100, 100 * $created / $count))
        }
    }
    Write-Progress -Activity "フィクスチャ作成" -Completed
    [IO.File]::WriteAllText($marker, $want)
    return $root
}

function Measure-One([string]$exe, [string[]]$arguments) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $exe
    $psi.Arguments = (($arguments | ForEach-Object { ConvertTo-CommandArgument $_ }) -join ' ')
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true

    $p = New-Object System.Diagnostics.Process
    $p.StartInfo = $psi
    $sw = [Diagnostics.Stopwatch]::StartNew()
    [void]$p.Start()
    # 出力は読み捨てる。読み取らないとパイプが詰まって停止する。
    [void]$p.BeginOutputReadLine()
    $errTask = $p.StandardError.ReadToEndAsync()
    $peak = 0L
    while (-not $p.HasExited) {
        try {
            $p.Refresh()
            if ($p.PeakWorkingSet64 -gt $peak) { $peak = $p.PeakWorkingSet64 }
        } catch { }
        Start-Sleep -Milliseconds 5
    }
    $p.WaitForExit()
    $sw.Stop()
    try {
        if ($p.PeakWorkingSet64 -gt $peak) { $peak = $p.PeakWorkingSet64 }
    } catch { }
    $stderrText = ""
    try { $stderrText = $errTask.Result } catch { }
    $cpu = 0.0
    try { $cpu = $p.TotalProcessorTime.TotalSeconds } catch { }
    [pscustomobject]@{
        WallMs  = [int]$sw.ElapsedMilliseconds
        PeakMiB = [math]::Round($peak / 1MB, 1)
        CpuSec  = [math]::Round($cpu, 2)
        Exit    = [int]$p.ExitCode
        Error   = $stderrText
    }
}

function Get-DskrArguments([string]$root) {
    $arguments = @("--no-tui", "--format", $DskrFormat, "--color", "never")
    if (-not [string]::IsNullOrWhiteSpace($DskrArgs)) {
        $arguments += @(Split-CommandLine $DskrArgs)
    }
    $arguments += $root
    return $arguments
}

$dskrVersion = @()
$dskrHash = @()
for ($b = 0; $b -lt $Bin.Count; $b++) {
    $version = "unknown"
    try { $version = (& $Bin[$b] --version 2>$null) } catch { }
    $dskrVersion += $version
    $dskrHash += (Get-FileHash -Path $Bin[$b] -Algorithm SHA256).Hash.ToLower()
}

if ([string]::IsNullOrWhiteSpace($Commit)) {
    $inTarget = $true
    $targetRoot = Join-Path $RepoRoot "target"
    foreach ($b in $Bin) {
        if (-not $b.StartsWith($targetRoot, [StringComparison]::OrdinalIgnoreCase)) {
            $inTarget = $false
            break
        }
    }
    if ($inTarget) {
        $Commit = "unknown"
        try {
            $Commit = (& git -C $RepoRoot describe --tags --always --dirty 2>$null)
        } catch { }
    } else {
        $Commit = "unknown (set -Commit)"
    }
}

# フィクスチャを先に作る (測定は作成後のみ)。
$roots = @{}
foreach ($size in $Sizes) {
    $roots[$size] = Ensure-Fixture $size
}
if ($CreateOnly) {
    Write-Host "フィクスチャ: <base>\data\<count>"
    return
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

$lines = New-Object System.Collections.Generic.List[string]
$lines.Add(("# generated_at={0}" -f (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")))
$lines.Add(("# os={0}" -f $osText))
$lines.Add(("# cpu={0}" -f $cpuName))
$lines.Add(("# threads={0}" -f [Environment]::ProcessorCount))
$lines.Add(("# memory_gib={0}" -f $memGiB))
$lines.Add(("# filesystem={0}" -f $fileSystem))
$lines.Add(("# defender={0}" -f $defender))
$lines.Add(("# cache=warm"))
$emptyRatio = if ($FileSize -eq 0) { 100 } else { 0 }
$lines.Add(("# layout=flat-dirs depth=2 files_per_dir={0} file_size={1} empty_ratio={2}% hidden_ratio={3}% hardlinks={4}%" -f `
    $FilesPerDir, $FileSize, $emptyRatio, $HiddenRatio, $HardlinkRatio))
$lines.Add(("# base={0}" -f (Get-DisplayPath $Base)))
$lines.Add(("# sizes={0}" -f ($Sizes -join ",")))
$lines.Add(("# repeats={0} warmup={1}" -f $Repeats, $Warmup))
$lines.Add(("# dskr_format={0}" -f $DskrFormat))
$lines.Add(("# dskr_args={0}" -f $(if ([string]::IsNullOrWhiteSpace($DskrArgs)) { "none" } else { $DskrArgs })))
$lines.Add(("# commit={0}" -f $Commit))
for ($b = 0; $b -lt $Bin.Count; $b++) {
    $lines.Add(("# bin_label={0} version={1} sha256={2}" -f `
        $Label[$b], $dskrVersion[$b], $dskrHash[$b]))
}
$lines.Add(("# tools={0}" -f $(if ($Tools.Count -eq 0) { "none" } else { $Tools -join "," })))
foreach ($tool in $availableTools) {
    $lines.Add(("# tool={0} version={1}" -f `
        $tool, (Get-ToolVersion $toolConfigs[$tool].Resolved.Exe)))
}
$lines.Add("label`tcount`trun`twall_ms`tpeak_mib`tcpu_s`texit")

$summary = @()
$failures = 0

foreach ($size in $Sizes) {
    $root = $roots[$size]

    # ウォームアップは dskr のみ (bench.sh と同じ)。
    for ($w = 1; $w -le $Warmup; $w++) {
        for ($b = 0; $b -lt $Bin.Count; $b++) {
            [void](Measure-One $Bin[$b] @(Get-DskrArguments $root))
        }
    }

    $samples = @{}
    foreach ($binLabel in $Label) {
        $samples[$binLabel] = New-Object System.Collections.Generic.List[object]
    }
    foreach ($tool in $availableTools) {
        $samples[$tool] = New-Object System.Collections.Generic.List[object]
    }

    for ($r = 1; $r -le $Repeats; $r++) {
        for ($b = 0; $b -lt $Bin.Count; $b++) {
            $m = Measure-One $Bin[$b] @(Get-DskrArguments $root)
            $samples[$Label[$b]].Add($m)
            $lines.Add(("{0}`t{1}`t{2}`t{3}`t{4}`t{5}`t{6}" -f `
                $Label[$b], $size, $r, $m.WallMs, $m.PeakMiB, $m.CpuSec, $m.Exit))
            if ($m.Exit -ne 0) {
                $failures++
                Write-Host ("警告: {0} が exit={1} で終了しました" -f $Label[$b], $m.Exit)
                if (-not [string]::IsNullOrWhiteSpace($m.Error)) {
                    ($m.Error -split "`r?`n" | Select-Object -First 3) | ForEach-Object { Write-Host $_ }
                }
            }
        }
        foreach ($tool in $availableTools) {
            $config = $toolConfigs[$tool]
            $toolArgs = @($config.Resolved.Args) + @($root)
            $m = Measure-One $config.Resolved.Exe $toolArgs
            $samples[$tool].Add($m)
            $lines.Add(("{0}`t{1}`t{2}`t{3}`t{4}`t{5}`t{6}" -f `
                $tool, $size, $r, $m.WallMs, $m.PeakMiB, $m.CpuSec, $m.Exit))
            if ($m.Exit -ne 0) {
                $failures++
                Write-Host ("警告: {0} が exit={1} で終了しました" -f $tool, $m.Exit)
                if (-not [string]::IsNullOrWhiteSpace($m.Error)) {
                    ($m.Error -split "`r?`n" | Select-Object -First 3) | ForEach-Object { Write-Host $_ }
                }
            }
        }
    }

    foreach ($binLabel in $Label) {
        $s = $samples[$binLabel]
        $summary += [pscustomobject]@{
            Label   = $binLabel
            Count   = $size
            WallMs  = Get-Median @($s | ForEach-Object { $_.WallMs })
            PeakMiB = Get-Median @($s | ForEach-Object { $_.PeakMiB })
            CpuSec  = Get-Median @($s | ForEach-Object { $_.CpuSec })
            Failed  = @($s | Where-Object { $_.Exit -ne 0 }).Count
        }
    }
    foreach ($tool in $availableTools) {
        $s = $samples[$tool]
        $summary += [pscustomobject]@{
            Label   = $tool
            Count   = $size
            WallMs  = Get-Median @($s | ForEach-Object { $_.WallMs })
            PeakMiB = Get-Median @($s | ForEach-Object { $_.PeakMiB })
            CpuSec  = Get-Median @($s | ForEach-Object { $_.CpuSec })
            Failed  = @($s | Where-Object { $_.Exit -ne 0 }).Count
        }
    }
}

[IO.File]::WriteAllLines($Out, $lines, (New-Object Text.UTF8Encoding($false)))
Write-Host ""
Write-Host ("TSV: {0}" -f [IO.Path]::GetFileName($Out))
if (-not $NoSummary) {
    Write-Host ""
    $summary | Format-Table -AutoSize | Out-String | Write-Host
}
if ($Strict -and $failures -gt 0) {
    throw ("エラー: {0} 件の測定が失敗しました (-Strict)" -f $failures)
}
