#requires -Version 5.1
<#
.SYNOPSIS
    Windows の非 NTFS ファイルシステムを VHDX で検証するローカルハーネス。

.DESCRIPTION
    scripts\vhd-filesystem.ps1 で VHDX を作成・接続し、
    scripts\test-windows.ps1 を VHDX 上のテストルートに対して実行します。
    複数のファイルシステム / クラスタサイズを順に処理します。

    このスクリプトはローカル専用です。CI には組み込んでいません。
    VHDX の作成・接続・切断には管理者権限が必要です。

    -Manual を付けると、通常ユーザーのシェルから実行できます。Setup と
    Teardown だけを UAC で昇格し、ハーネスと TUI は通常ユーザーのまま
    実行します。-Manual を付けない場合は管理者シェルから実行してください。

.PARAMETER FileSystems
    検証するファイルシステム。既定は NTFS / exFAT / FAT32。
    ReFS は作成に対応したエディションでのみ実行され、それ以外は SKIP。

.PARAMETER Manual
    手動 TUI 削除テストを含める。通常ユーザーのシェルから実行し、
    Setup / Teardown は UAC で昇格する。

.PARAMETER ClusterKB
    クラスタサイズ (KB)。0 はファイルシステムの既定値。
    例: 0,32,64

.PARAMETER SkipBuild
    既存の dist の zip を使い、パッケージをビルドしない。

.PARAMETER SkipTests
    ホストの cargo test を実行しない。VHDX プロファイルのハーネスは
    常に -SkipTests で実行し、ホストのテストは 1 回だけ実行する。

.PARAMETER SkipVolumeTests
    VHDX 上で tests\windows_fs.rs を実行しない。既定では各プロファイルで
    実行し、割当サイズ・FileId・削除拒否・再帰削除を確認する。

.PARAMETER KeepAttached
    テスト後も VHDX を切断しない。手動 TUI 確認用。

.PARAMETER Force
    確認プロンプトを省略する。

.PARAMETER DryRun
    実際の変更を行わず、実行内容だけを表示する。

.PARAMETER OutDir
    パッケージの出力先 (既定: dist)。

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\test-windows-filesystems.ps1 `
      -FileSystems NTFS,exFAT,FAT32 -ClusterKB 0 -Force

.EXAMPLE
    # 通常ユーザーのシェル。Setup / Teardown は UAC で昇格する。
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\test-windows-filesystems.ps1 `
      -FileSystems exFAT,FAT32 -Manual -Force

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\test-windows-filesystems.ps1 `
      -FileSystems exFAT -ClusterKB 0,64 -KeepAttached -Force
#>
[CmdletBinding()]
param(
    [string[]]$FileSystems = @('NTFS', 'exFAT', 'FAT32'),

    [string[]]$ClusterKB = @('0'),

    [switch]$SkipBuild,

    [switch]$SkipTests,

    [switch]$SkipVolumeTests,

    [switch]$Manual,

    [switch]$KeepAttached,

    [switch]$Force,

    [switch]$DryRun,

    [string]$OutDir = 'dist',

    [string]$LogPath = ''
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$PSNativeCommandUseErrorActionPreference = $false

$script:RepoRoot = Split-Path -Parent $PSScriptRoot
$script:VhdScript = Join-Path $script:RepoRoot 'scripts\vhd-filesystem.ps1'
$script:HarnessScript = Join-Path $script:RepoRoot 'scripts\test-windows.ps1'
$script:BuildScript = Join-Path $script:RepoRoot 'scripts\build-windows.ps1'
$script:ProgramData = $env:ProgramData
if ([string]::IsNullOrEmpty($script:ProgramData)) {
    $script:ProgramData = Join-Path $env:SystemDrive 'ProgramData'
}
$script:StateDir = Join-Path $script:ProgramData 'dskr-vhd'
$script:LogPath = $LogPath
$script:PassCount = 0
$script:FailCount = 0
$script:SkipCount = 0

function Protect-Text {
    param([string]$Text)
    if ([string]::IsNullOrEmpty($Text)) { return '' }
    $value = $Text
    $replacements = @(
        @($script:RepoRoot, '<repo>'),
        @($script:StateDir, '<state>'),
        @($env:USERPROFILE, '<profile>'),
        @($env:HOME, '<home>'),
        @($env:TEMP, '<temp>'),
        @($env:COMPUTERNAME, '<computer>'),
        @($env:USERNAME, '<user>')
    )
    foreach ($pair in $replacements) {
        $needle = [string]$pair[0]
        if (-not [string]::IsNullOrEmpty($needle)) {
            $value = $value.Replace($needle, [string]$pair[1])
        }
    }
    return $value
}

function Initialize-Log {
    if ($DryRun) { return }
    if ([string]::IsNullOrEmpty($script:LogPath)) {
        $logDir = Join-Path ([System.IO.Path]::GetTempPath()) 'dskr-harness'
        New-Item -ItemType Directory -Path $logDir -Force | Out-Null
        $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
        $script:LogPath = Join-Path $logDir ('windows-filesystems-' + $stamp + '.log')
    }
    $parent = Split-Path -Parent $script:LogPath
    if (-not [string]::IsNullOrEmpty($parent)) {
        New-Item -ItemType Directory -Path $parent -Force | Out-Null
    }
    Set-Content -Path $script:LogPath -Value '' -Encoding UTF8
}

function Write-LogLine {
    param([string]$Message)
    if ($DryRun -or [string]::IsNullOrEmpty($script:LogPath)) { return }
    try {
        Add-Content -Path $script:LogPath -Value (Protect-Text $Message) -Encoding UTF8
    } catch { }
}

function Write-Step {
    param([string]$Message)
    $safe = Protect-Text $Message
    Write-Host ''
    Write-Host "==> $safe" -ForegroundColor Cyan
    Write-LogLine "==> $safe"
}

function Write-Info {
    param([string]$Message)
    $safe = Protect-Text $Message
    Write-Host "    $safe"
    Write-LogLine "    $safe"
}

function Write-Pass {
    param([string]$Message)
    $script:PassCount++
    $safe = Protect-Text $Message
    Write-Host "PASS $safe" -ForegroundColor Green
    Write-LogLine "PASS $safe"
}

function Write-Fail {
    param([string]$Message)
    $script:FailCount++
    $safe = Protect-Text $Message
    Write-Host "FAIL $safe" -ForegroundColor Red
    Write-LogLine "FAIL $safe"
}

function Write-Skip {
    param([string]$Message)
    $script:SkipCount++
    $safe = Protect-Text $Message
    Write-Host "SKIP $safe" -ForegroundColor Yellow
    Write-LogLine "SKIP $safe"
}

function Test-IsAdmin {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = New-Object Security.Principal.WindowsPrincipal($identity)
    return $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Get-PowerShellExe {
    $candidate = Join-Path $PSHOME 'powershell.exe'
    if (Test-Path -LiteralPath $candidate) { return $candidate }
    return 'powershell.exe'
}

function Invoke-ChildPowerShell {
    param([string[]]$Arguments)
    $exe = Get-PowerShellExe
    $full = @('-NoProfile', '-ExecutionPolicy', 'Bypass') + $Arguments
    Write-LogLine ('run: ' + $exe + ' ' + ($full -join ' '))
    & $exe @full | Out-Host
    $code = $LASTEXITCODE
    if ($null -eq $code) { $code = 1 }
    return [int]$code
}

# ネイティブコマンドの stdout / stderr を分離して取得する。
# Windows PowerShell 5.1 の 2>&1 による NativeCommandError を避ける。
function Invoke-NativeCapture {
    param(
        [Parameter(Mandatory = $true)][string]$FilePath,
        [string[]]$Arguments = @()
    )
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $FilePath
    $psi.Arguments = (($Arguments | ForEach-Object { Quote-Arg ([string]$_) }) -join ' ')
    $psi.WorkingDirectory = $script:RepoRoot
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    try {
        $psi.StandardOutputEncoding = [System.Text.Encoding]::UTF8
        $psi.StandardErrorEncoding = [System.Text.Encoding]::UTF8
    } catch {
        # .NET Framework の古い環境では設定できない場合がある。
    }
    $process = New-Object System.Diagnostics.Process
    $process.StartInfo = $psi
    try {
        [void]$process.Start()
        $outTask = $process.StandardOutput.ReadToEndAsync()
        $errTask = $process.StandardError.ReadToEndAsync()
        $process.WaitForExit()
        return [pscustomobject]@{
            ExitCode = $process.ExitCode
            StdOut = [string]$outTask.Result
            StdErr = [string]$errTask.Result
        }
    } finally {
        $process.Dispose()
    }
}

function Quote-Arg {
    param([string]$Value)
    if ($Value -match '[\s"]') {
        return '"' + ($Value -replace '"', '\"') + '"'
    }
    return $Value
}

function Show-Tail {
    param([string]$Path, [int]$Lines = 30)
    if ([string]::IsNullOrEmpty($Path) -or -not (Test-Path -LiteralPath $Path)) { return }
    try {
        Get-Content -LiteralPath $Path -Tail $Lines -Encoding UTF8 | ForEach-Object { Write-Info $_ }
    } catch { }
}

# 通常ユーザーのシェルから Setup / Teardown だけを UAC で昇格して実行する。
# 手動 TUI 用。標準出力をパイプせず、現在のコンソールを共有して起動する。
function Invoke-ChildPowerShellInteractive {
    param([string[]]$Arguments)
    $exe = Get-PowerShellExe
    $full = @('-NoProfile', '-ExecutionPolicy', 'Bypass') + $Arguments
    $quoted = ($full | ForEach-Object { Quote-Arg ([string]$_) }) -join ' '
    Write-LogLine ('interactive: ' + $exe + ' ' + $quoted)
    try {
        $proc = Start-Process -FilePath $exe -ArgumentList $quoted -NoNewWindow -Wait -PassThru -ErrorAction Stop
        $code = $proc.ExitCode
        if ($null -eq $code) { $code = 1 }
        return [int]$code
    } catch {
        Write-Fail ('対話プロセスを起動できません: ' + $_.Exception.Message)
        return 1
    }
}

function Invoke-ElevatedPowerShell {
    param([string[]]$Arguments, [string]$Label = '')
    $exe = Get-PowerShellExe
    $full = @('-NoProfile', '-ExecutionPolicy', 'Bypass') + $Arguments
    $quoted = ($full | ForEach-Object { Quote-Arg ([string]$_) }) -join ' '
    Write-Info ('UAC を承認してください: ' + $Label)
    Write-LogLine ('elevated: ' + $exe + ' ' + $quoted)
    try {
        $proc = Start-Process -FilePath $exe -ArgumentList $quoted -Verb RunAs -Wait -PassThru -ErrorAction Stop
        $code = $proc.ExitCode
        if ($null -eq $code) { $code = 1 }
        return [int]$code
    } catch {
        Write-Fail ('管理者権限の実行に失敗しました: ' + $_.Exception.Message)
        return 1
    }
}

function New-VhdActionLogPath {
    param([string]$Action, [string]$Fs, [int]$Cluster)
    $dir = Join-Path ([System.IO.Path]::GetTempPath()) 'dskr-harness'
    New-Item -ItemType Directory -Path $dir -Force | Out-Null
    $suffix = [guid]::NewGuid().ToString('N').Substring(0, 8)
    return (Join-Path $dir ('vhd-' + $Action + '-' + $Fs.ToLowerInvariant() + '-' + $Cluster + '-' + (Get-Date -Format 'yyyyMMdd-HHmmss') + '-' + $suffix + '.log'))
}

function Invoke-VolumeTests {
    param([string]$Fs, [int]$Cluster, [string]$TestRoot)
    if ($SkipVolumeTests) {
        Write-Skip ('VHD 上の Rust テスト (SkipVolumeTests): ' + $Fs)
        return $true
    }
    $logDir = Join-Path ([System.IO.Path]::GetTempPath()) 'dskr-harness'
    New-Item -ItemType Directory -Path $logDir -Force | Out-Null
    $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
    $suffix = [guid]::NewGuid().ToString('N').Substring(0, 8)
    $volLog = Join-Path $logDir ('volume-' + $Fs.ToLowerInvariant() + '-' + $Cluster + '-' + $stamp + '-' + $suffix + '.log')
    Set-Content -Path $volLog -Value '' -Encoding UTF8

    $oldRoot = $env:DSKR_TEST_ROOT
    $oldFs = $env:DSKR_TEST_FS
    $code = 1
    try {
        $env:DSKR_TEST_ROOT = $TestRoot
        $env:DSKR_TEST_FS = $Fs
        $cargo = (Get-Command cargo -ErrorAction Stop).Source
        $result = Invoke-NativeCapture -FilePath $cargo -Arguments @(
            'test', '--release', '--locked', '--test', 'windows_fs', '--', '--nocapture'
        )
        $text = [string]$result.StdOut + [string]$result.StdErr
        if (-not [string]::IsNullOrEmpty($text)) {
            Add-Content -Path $volLog -Value $text -Encoding UTF8
            foreach ($line in ($text -split "`r?`n")) {
                Write-Host $line
            }
        }
        $code = $result.ExitCode
    } finally {
        if ($null -eq $oldRoot) {
            Remove-Item Env:\DSKR_TEST_ROOT -ErrorAction SilentlyContinue
        } else {
            $env:DSKR_TEST_ROOT = $oldRoot
        }
        if ($null -eq $oldFs) {
            Remove-Item Env:\DSKR_TEST_FS -ErrorAction SilentlyContinue
        } else {
            $env:DSKR_TEST_FS = $oldFs
        }
    }
    if ($code -eq 0) {
        Write-Pass ('VHD 上の Rust テスト: ' + $Fs)
        return $true
    }
    Write-Fail ('VHD 上の Rust テストに失敗しました: ' + $Fs + ' (log: ' + (Split-Path -Leaf $volLog) + ')')
    Show-Tail -Path $volLog -Lines 20
    return $false
}

function Get-ProfileStatePath {
    param([string]$Fs, [int]$Cluster)
    return (Join-Path $script:StateDir ('state-' + $Fs.ToLowerInvariant() + '-' + $Cluster + '.json'))
}

function Get-State {
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path)) { return $null }
    try {
        return (Get-Content -Path $Path -Raw -Encoding UTF8 | ConvertFrom-Json)
    } catch {
        return $null
    }
}

# -File 起動では "NTFS,exFAT" のような 1 引数で渡されることがある。
$FileSystems = @(
    $FileSystems |
        ForEach-Object { ([string]$_ -split ',') } |
        ForEach-Object { $_.Trim() } |
        Where-Object { -not [string]::IsNullOrEmpty($_) }
)
$clusterValues = New-Object System.Collections.Generic.List[int]
foreach ($value in $ClusterKB) {
    foreach ($part in ([string]$value -split ',')) {
        $text = $part.Trim()
        if ([string]::IsNullOrEmpty($text)) { continue }
        try {
            $number = [int]$text
        } catch {
            Write-Host ('クラスタサイズが不正です: ' + $text) -ForegroundColor Red
            exit 1
        }
        if ($number -lt 0 -or $number -gt 32768) {
            Write-Host ('クラスタサイズが範囲外です: ' + $text) -ForegroundColor Red
            exit 1
        }
        $clusterValues.Add($number)
    }
}
$ClusterKB = @($clusterValues.ToArray())

Initialize-Log
Write-LogLine ('dskr Windows filesystem harness / ' + (Get-Date -Format 'o'))
Write-LogLine ('FileSystems: ' + ($FileSystems -join ', '))
Write-LogLine ('ClusterKB: ' + ($ClusterKB -join ', '))

$isAdmin = Test-IsAdmin
if ($Manual) {
    if ($isAdmin -and -not $DryRun) {
        Write-Fail '-Manual は通常ユーザーのシェルから実行してください。管理者シェルでは再帰削除の TUI テストが実行できません。'
        exit 1
    }
} elseif (-not $DryRun -and -not $isAdmin) {
    Write-Fail 'VHDX の作成・切断には管理者権限が必要です。管理者として実行するか、-Manual を付けて通常ユーザーで実行してください。'
    exit 1
}

if (-not (Test-Path -LiteralPath $script:VhdScript)) {
    Write-Fail ('scripts\vhd-filesystem.ps1 が見つかりません: ' + $script:VhdScript)
    exit 1
}
if (-not (Test-Path -LiteralPath $script:HarnessScript)) {
    Write-Fail ('scripts\test-windows.ps1 が見つかりません: ' + $script:HarnessScript)
    exit 1
}

if (-not $SkipBuild) {
    Write-Step 'Windows パッケージをビルド'
    if ($DryRun) {
        Write-Info ('実行予定: scripts\build-windows.ps1 -Zip -OutDir ' + $OutDir)
    } elseif (-not (Test-Path -LiteralPath $script:BuildScript)) {
        Write-Fail ('scripts\build-windows.ps1 が見つかりません: ' + $script:BuildScript)
        exit 1
    } else {
        $buildArgs = @('-File', $script:BuildScript, '-Zip', '-OutDir', $OutDir)
        if (-not $SkipTests) { $buildArgs += '-Test' }
        $code = Invoke-ChildPowerShell -Arguments $buildArgs
        if ($code -ne 0) {
            Write-Fail ('パッケージのビルドに失敗しました (exit ' + $code + ')')
            exit 1
        }
        Write-Pass 'Windows パッケージをビルド'
    }
} else {
    Write-Skip 'パッケージビルド (SkipBuild)'
    if (-not $SkipTests -and -not $DryRun) {
        Write-Step 'cargo test --release --locked (SkipBuild のため個別に実行)'
        $cargo = (Get-Command cargo -ErrorAction Stop).Source
        $result = Invoke-NativeCapture -FilePath $cargo -Arguments @('test', '--release', '--locked')
        if (-not [string]::IsNullOrEmpty($result.StdOut)) { Write-Host $result.StdOut.TrimEnd() }
        if (-not [string]::IsNullOrEmpty($result.StdErr)) { Write-Host $result.StdErr.TrimEnd() }
        if ($result.ExitCode -ne 0) {
            Write-Fail ('cargo test に失敗しました (exit ' + $result.ExitCode + ')')
            exit 1
        }
        Write-Pass 'cargo test --release --locked'
    }
}

foreach ($fs in $FileSystems) {
    foreach ($cluster in $ClusterKB) {
        $profile = $fs + ' / cluster=' + $cluster + 'KB'
        $statePath = Get-ProfileStatePath -Fs $fs -Cluster $cluster
        $state = $null
        $setupOk = $false

        Write-Step ('プロファイル: ' + $profile)
        try {
            $setupLog = New-VhdActionLogPath -Action 'setup' -Fs $fs -Cluster $cluster
            $setupArgs = @(
                '-File', $script:VhdScript,
                '-Action', 'Setup',
                '-FileSystem', $fs,
                '-ClusterKB', [string]$cluster,
                '-StatePath', $statePath,
                '-LogPath', $setupLog
            )
            if ($Force -or $Manual) { $setupArgs += '-Force' }
            if ($DryRun) { $setupArgs += '-DryRun' }
            if ($Manual -and -not $DryRun) {
                $setupCode = Invoke-ElevatedPowerShell -Arguments $setupArgs -Label ('Setup ' + $profile)
            } else {
                $setupCode = Invoke-ChildPowerShell -Arguments $setupArgs
            }
            if ($setupCode -eq 3) {
                Write-Skip ('Setup 非対応: ' + $profile)
                continue
            }
            if ($setupCode -ne 0) {
                Write-Fail ('Setup に失敗しました: ' + $profile + ' (exit ' + $setupCode + ')')
                Show-Tail -Path $setupLog -Lines 20
                continue
            }
            $setupOk = $true
            if ($DryRun) {
                Write-Info 'DryRun: テストは実行しません'
                Write-Pass ('DryRun: ' + $profile)
                continue
            }
            $state = Get-State -Path $statePath
            if ($null -eq $state) {
                Write-Fail ('状態ファイルを読み取れません: ' + (Split-Path -Leaf $statePath))
                continue
            }
            Write-Info ('テストルート: ' + $state.TestRoot)

            # 決定的な VHD 上のテストを先に実行する。
            [void](Invoke-VolumeTests -Fs $fs -Cluster $cluster -TestRoot ([string]$state.TestRoot))

            $harnessArgs = @(
                '-File', $script:HarnessScript,
                '-SkipBuild',
                '-TestRoot', [string]$state.TestRoot,
                '-ExpectedFileSystem', $fs,
                '-SkipUnc'
            )
            # ホストの cargo test はビルド時または SkipBuild 時に 1 回だけ実行する。
            $harnessArgs += '-SkipTests'
            if ($Manual) { $harnessArgs += '-Manual' }
            if ($Manual) {
                $harnessCode = Invoke-ChildPowerShellInteractive -Arguments $harnessArgs
            } else {
                $harnessCode = Invoke-ChildPowerShell -Arguments $harnessArgs
            }
            if ($harnessCode -eq 0) {
                Write-Pass ('ハーネス: ' + $profile)
            } else {
                Write-Fail ('ハーネスに失敗しました: ' + $profile + ' (exit ' + $harnessCode + ')')
            }
        } finally {
            if ($setupOk -and -not $KeepAttached -and -not $DryRun) {
                Write-Step ('後片付け: ' + $profile)
                $teardownLog = New-VhdActionLogPath -Action 'teardown' -Fs $fs -Cluster $cluster
                $teardownArgs = @(
                    '-File', $script:VhdScript,
                    '-Action', 'Teardown',
                    '-FileSystem', $fs,
                    '-ClusterKB', [string]$cluster,
                    '-StatePath', $statePath,
                    '-LogPath', $teardownLog
                )
                if ($Force -or $Manual) { $teardownArgs += '-Force' }
                if ($Manual) {
                    $teardownCode = Invoke-ElevatedPowerShell -Arguments $teardownArgs -Label ('Teardown ' + $profile)
                } else {
                    $teardownCode = Invoke-ChildPowerShell -Arguments $teardownArgs
                }
                if ($teardownCode -ne 0) {
                    Write-Fail ('Teardown に失敗しました: ' + $profile + ' (exit ' + $teardownCode + ')')
                    Show-Tail -Path $teardownLog -Lines 20
                } else {
                    Write-Pass ('後片付け: ' + $profile)
                }
            } elseif ($setupOk -and $KeepAttached -and -not $DryRun -and $null -ne $state) {
                Write-Info ('VHDX を接続したままにします: ' + $profile)
                Write-Info ('手動 TUI: powershell -File scripts\test-windows.ps1 -TestRoot "' + $state.TestRoot + '" -ExpectedFileSystem ' + $fs + ' -SkipBuild -Manual')
                Write-Info ('後片付け: powershell -File scripts\vhd-filesystem.ps1 -Action Teardown -FileSystem ' + $fs + ' -ClusterKB ' + $cluster + ' -Force')
            }
        }
    }
}

Write-Step '結果'
$summary = ("PASS: {0}  FAIL: {1}  SKIP: {2}" -f $script:PassCount, $script:FailCount, $script:SkipCount)
Write-Host $summary
Write-LogLine $summary
if (-not [string]::IsNullOrEmpty($script:LogPath) -and -not $DryRun) {
    Write-Host ('ログ: %TEMP%\dskr-harness\' + (Split-Path -Leaf $script:LogPath))
}

if ($script:FailCount -gt 0) { exit 1 }
exit 0
