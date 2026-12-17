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

.PARAMETER FileSystem
    検証するファイルシステム。NTFS (既定) / exFAT / FAT32 を指定できます。
    ReFS は Format-Volume が対応しないエディションでは作成できないため対象外です。

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\test-windows-readonly-volume.ps1

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\test-windows-readonly-volume.ps1 -FileSystem exFAT
#>
[CmdletBinding()]
param(
    [ValidateSet('NTFS', 'exFAT', 'FAT32')]
    [string]$FileSystem = 'NTFS',

    [switch]$KeepLog
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$script:RepoRoot = Split-Path -Parent $PSScriptRoot
$script:VhdScript = Join-Path $PSScriptRoot 'vhd-filesystem.ps1'
$script:LogDir = Join-Path $env:TEMP 'dskr-harness'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
New-Item -ItemType Directory -Path $script:LogDir -Force | Out-Null
$profile = $FileSystem.ToLowerInvariant()
$statePath = Join-Path $script:LogDir ('state-readonly-' + $profile + '-' + $stamp + '.json')
$setupLog = Join-Path $script:LogDir ('vhd-setup-readonly-' + $profile + '-' + $stamp + '.log')
$teardownLog = Join-Path $script:LogDir ('vhd-teardown-readonly-' + $profile + '-' + $stamp + '.log')
$testLog = Join-Path $script:LogDir ('readonly-volume-test-' + $profile + '-' + $stamp + '.log')
$runLog = Join-Path $script:LogDir ('readonly-volume-run-' + $profile + '-' + $stamp + '.log')

function Write-RunLog {
    param([string]$Message)
    $line = '[' + (Get-Date -Format 'HH:mm:ss') + '] ' + $Message
    Add-Content -LiteralPath $runLog -Value $line -Encoding UTF8
}

function Write-Step {
    param([string]$Message)
    Write-Host ('==> ' + $Message) -ForegroundColor Cyan
    Write-RunLog ('STEP ' + $Message)
}

function Write-Pass {
    param([string]$Message)
    Write-Host ('PASS ' + $Message) -ForegroundColor Green
    Write-RunLog ('PASS ' + $Message)
}

function Write-Fail {
    param([string]$Message)
    Write-Host ('FAIL ' + $Message) -ForegroundColor Red
    Write-RunLog ('FAIL ' + $Message)
}

function Test-IsAdmin {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = [Security.Principal.WindowsPrincipal]::new($identity)
    return $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Set-VolumeReadOnly {
    param(
        [string]$DriveLetter,
        [bool]$ReadOnly
    )
    try {
        Set-Partition -DriveLetter $DriveLetter -IsReadOnly $ReadOnly -ErrorAction Stop
        Write-RunLog ('Set-Partition -IsReadOnly ' + $ReadOnly + ' succeeded')
        return
    } catch {
        Write-RunLog ('Set-Partition failed: ' + $_.Exception.Message + '; trying diskpart')
    }
    $dpFile = Join-Path $script:LogDir ('diskpart-readonly-' + $stamp + '.txt')
    $attr = if ($ReadOnly) { 'set' } else { 'clear' }
    $script = @(
        ('select volume ' + $DriveLetter),
        ('attributes volume ' + $attr + ' readonly')
    )
    Set-Content -LiteralPath $dpFile -Value $script -Encoding ASCII
    $output = & diskpart /s $dpFile 2>&1
    $code = $LASTEXITCODE
    Remove-Item -LiteralPath $dpFile -Force -ErrorAction SilentlyContinue
    Write-RunLog ('diskpart ' + $attr + ' readonly exit=' + $code + ' output=' + (($output | Out-String).Trim()))
    if ($code -ne 0) {
        throw ('diskpart attributes volume ' + $attr + ' readonly failed (exit ' + $code + ')')
    }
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
$exitCode = 1

try {
    Write-Step ('VHDX セットアップ (' + $FileSystem + ')')
    & powershell -NoProfile -ExecutionPolicy Bypass -File $script:VhdScript `
        -Action Setup -FileSystem $FileSystem -ClusterKB 0 `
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
    & $env:ComSpec /c mklink /J $link $target | Out-Null
    $linkExit = $LASTEXITCODE
    if ($linkExit -ne 0) {
        if ($FileSystem -eq 'NTFS') {
            throw ('ジャンクションを作成できません (exit ' + $linkExit + ')')
        }
        Write-RunLog ('SKIP ジャンクションを作成できない (' + $FileSystem + ', exit=' + $linkExit + ')')
        Write-Pass 'フィクスチャ作成 (ジャンクションは対象外)'
    } else {
        Write-Pass 'フィクスチャ作成'
    }

    Write-Step ('ボリュームを読み取り専用へ切り替え: ' + $letter + ':')
    Set-VolumeReadOnly -DriveLetter $letter -ReadOnly $true
    Write-Pass '読み取り専用へ切り替え'

    Write-Step '読み取り専用ボリュームテスト'
    $env:DSKR_READONLY_TEST_ROOT = $fixtureRoot
    Push-Location $script:RepoRoot
    try {
        $previousErrorAction = $ErrorActionPreference
        $ErrorActionPreference = 'Continue'
        try {
            # Windows PowerShell 5.1 は native コマンドの stderr を ErrorRecord と
            # して赤く表示するため、cmd のリダイレクトでログへ書き出してから
            # 通常の文字列として表示する。
            $cargoCommand = 'cargo test --release --locked --test windows_readonly -- --nocapture --test-threads=1 > "' + $testLog + '" 2>&1'
            & $env:ComSpec /c $cargoCommand | Out-Null
            $testCode = $LASTEXITCODE
            if (Test-Path -LiteralPath $testLog) {
                Get-Content -LiteralPath $testLog -Encoding UTF8
            }
        } finally {
            $ErrorActionPreference = $previousErrorAction
        }
    } finally {
        Pop-Location
        Remove-Item Env:DSKR_READONLY_TEST_ROOT -ErrorAction SilentlyContinue
    }
    Write-RunLog ('cargo test exit=' + $testCode)
} catch {
    $lineNumber = $_.InvocationInfo.ScriptLineNumber
    $message = 'ERROR line ' + $lineNumber + ': ' + $_.Exception.Message
    Write-RunLog $message
    Write-Host $message -ForegroundColor Red
    $testCode = 1
} finally {
    if (-not [string]::IsNullOrEmpty($letter)) {
        try {
            Set-VolumeReadOnly -DriveLetter $letter -ReadOnly $false
            Write-Pass ('読み取り専用属性を解除: ' + $letter + ':')
        } catch {
            $message = 'WARN 読み取り専用属性を解除できません: ' + $_.Exception.Message
            Write-RunLog $message
            Write-Warning $message
        }
    }
    if ($setupCode -eq 0) {
        & powershell -NoProfile -ExecutionPolicy Bypass -File $script:VhdScript `
            -Action Teardown -FileSystem $FileSystem -ClusterKB 0 `
            -StatePath $statePath -LogPath $teardownLog -Force
        if ($LASTEXITCODE -ne 0) {
            $message = 'WARN VHDX の Teardown に失敗しました。手動で確認してください: ' + $teardownLog
            Write-RunLog $message
            Write-Warning $message
        }
    }
    if (-not $KeepLog) {
        Remove-Item -LiteralPath $statePath -Force -ErrorAction SilentlyContinue
    }
    if ($testCode -eq 0) {
        Write-Pass ($FileSystem + ' の読み取り専用ボリュームで削除が ReadOnlyFilesystem として拒否されました')
        $exitCode = 0
    } else {
        Write-Fail ('読み取り専用ボリュームテスト (run log: ' + $runLog + ', test log: ' + $testLog + ')')
        $exitCode = 1
    }
}

exit $exitCode
