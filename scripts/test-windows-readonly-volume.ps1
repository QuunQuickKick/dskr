#requires -Version 5.1
<#
.SYNOPSIS
    読み取り専用ボリュームでのハンドルベース削除拒否を実機検証する。

.DESCRIPTION
    使い捨ての NTFS VHDX を作成し、フィクスチャ (通常ファイル・空ディレクトリ・
    ジャンクション) を配置してからボリュームを読み取り専用に切り替え、
    tests\windows_readonly.rs を実行します。終了時は読み取り専用属性を解除して
    VHDX を切断・削除します。既存のボリュームや共有には触れません。

    実行には管理者権限が必要です。

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\test-windows-readonly-volume.ps1
#>
[CmdletBinding()]
param(
    [switch]$KeepLog
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$script:RepoRoot = Split-Path -Parent $PSScriptRoot
$script:VhdScript = Join-Path $PSScriptRoot 'vhd-filesystem.ps1'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$logDir = Join-Path $env:TEMP 'dskr-harness'
New-Item -ItemType Directory -Path $logDir -Force | Out-Null
$statePath = Join-Path $logDir ('state-readonly-' + $stamp + '.json')
$setupLog = Join-Path $logDir ('vhd-setup-readonly-' + $stamp + '.log')
$teardownLog = Join-Path $logDir ('vhd-teardown-readonly-' + $stamp + '.log')
$testLog = Join-Path $logDir ('readonly-volume-test-' + $stamp + '.log')

function Write-Step {
    param([string]$Message)
    Write-Host ('==> ' + $Message) -ForegroundColor Cyan
}

function Write-Pass {
    param([string]$Message)
    Write-Host ('PASS ' + $Message) -ForegroundColor Green
}

function Test-IsAdmin {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = [Security.Principal.WindowsPrincipal]::new($identity)
    return $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

if (-not (Test-IsAdmin)) {
    Write-Error '管理者権限で実行してください。'
    exit 1
}

$setupCode = -1
$testCode = 1
$letter = ''
$testRoot = ''
$fixtureRoot = ''

try {
    Write-Step 'VHDX セットアップ (NTFS)'
    & powershell -NoProfile -ExecutionPolicy Bypass -File $script:VhdScript `
        -Action Setup -FileSystem NTFS -ClusterKB 0 `
        -StatePath $statePath -LogPath $setupLog -Force
    $setupCode = $LASTEXITCODE
    if ($setupCode -ne 0) {
        throw ('VHDX セットアップに失敗しました (exit ' + $setupCode + ')')
    }

    $state = Get-Content -LiteralPath $statePath -Raw -Encoding UTF8 | ConvertFrom-Json
    $letter = [string]$state.DriveLetter
    $testRoot = [string]$state.TestRoot
    if ([string]::IsNullOrEmpty($letter) -or [string]::IsNullOrEmpty($testRoot)) {
        throw 'VHDX の状態ファイルからドライブ / テストルートを取得できません'
    }

    Write-Step 'フィクスチャ作成'
    $fixtureRoot = Join-Path $testRoot ('readonly-' + [guid]::NewGuid().ToString('N').Substring(0, 8))
    $target = Join-Path $fixtureRoot 'target'
    $link = Join-Path $fixtureRoot 'junction-link'
    New-Item -ItemType Directory -Path (Join-Path $fixtureRoot 'empty-dir') -Force | Out-Null
    New-Item -ItemType Directory -Path $target -Force | Out-Null
    Set-Content -LiteralPath (Join-Path $fixtureRoot 'file.txt') -Value 'dskr' -NoNewline -Encoding ASCII
    Set-Content -LiteralPath (Join-Path $target 'keep.txt') -Value 'keep' -NoNewline -Encoding ASCII
    New-Item -ItemType Junction -Path $link -Target $target -ErrorAction Stop | Out-Null

    Write-Step ('ボリュームを読み取り専用へ切り替え: ' + $letter + ':')
    Set-Partition -DriveLetter $letter -IsReadOnly $true -ErrorAction Stop

    Write-Step '読み取り専用ボリュームテスト'
    $env:DSKR_READONLY_TEST_ROOT = $fixtureRoot
    Push-Location $script:RepoRoot
    try {
        & cargo test --release --locked --test windows_readonly -- --nocapture --test-threads=1 2>&1 |
            Tee-Object -FilePath $testLog
        $testCode = $LASTEXITCODE
    } finally {
        Pop-Location
        Remove-Item Env:DSKR_READONLY_TEST_ROOT -ErrorAction SilentlyContinue
    }
} catch {
    Write-Host ('ERROR: 検証を継続できません: ' + $_.Exception.Message) -ForegroundColor Red
    $testCode = 1
} finally {
    if (-not [string]::IsNullOrEmpty($letter)) {
        try {
            Set-Partition -DriveLetter $letter -IsReadOnly $false -ErrorAction Stop
            Write-Pass ('読み取り専用属性を解除: ' + $letter + ':')
        } catch {
            Write-Warning ('読み取り専用属性を解除できません: ' + $_.Exception.Message)
        }
    }
    if ($setupCode -eq 0) {
        & powershell -NoProfile -ExecutionPolicy Bypass -File $script:VhdScript `
            -Action Teardown -FileSystem NTFS -ClusterKB 0 `
            -StatePath $statePath -LogPath $teardownLog -Force
        if ($LASTEXITCODE -ne 0) {
            Write-Warning ('VHDX の Teardown に失敗しました。手動で確認してください: ' + $teardownLog)
        }
    }
    if (-not $KeepLog) {
        Remove-Item -LiteralPath $statePath -Force -ErrorAction SilentlyContinue
    }
}

if ($testCode -eq 0) {
    Write-Pass '読み取り専用ボリュームで削除が ReadOnlyFilesystem として拒否されました'
    exit 0
}
Write-Host ('FAIL: 読み取り専用ボリュームテスト (log: ' + $testLog + ')') -ForegroundColor Red
exit 1
