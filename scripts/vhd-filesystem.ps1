#requires -Version 5.1
<#
.SYNOPSIS
    NTFS 以外のファイルシステムを検証するための VHDX 管理スクリプト。

.DESCRIPTION
    VHDX を作成し、ドライブとして接続して、指定したファイルシステムで
    フォーマットします。作成・接続・フォーマット・切断には管理者権限が
    必要です。テスト用の一時ボリュームだけを操作し、既存のボリュームは
    フォーマットしません。

    操作:
      Setup    VHDX を作成・接続・初期化・フォーマットする
      Status   状態ファイルと接続状態を表示する
      Teardown VHDX を切断し、状態ファイルと VHDX を削除する

    既定の VHDX と状態ファイルは %ProgramData%\dskr-vhd に置きます。
    リポジトリ内のパスは拒否します。VHDX のパスは diskpart の制約により
    ASCII 文字だけを使用します。

.PARAMETER Action
    Setup / Status / Teardown。既定は Status。

.PARAMETER FileSystem
    NTFS / exFAT / FAT32 / ReFS。ReFS は Windows 11 Pro for Workstations /
    Enterprise / Windows Server など、作成に対応したエディションだけです。
    非対応エディションでは SKIP (終了コード 3) になります。

.PARAMETER SizeGB
    VHDX の最大サイズ (GB)。既定は 8。

.PARAMETER ClusterKB
    クラスタサイズ (KB)。0 はファイルシステムの既定値。

.PARAMETER VhdPath
    VHDX の出力先。省略時は %ProgramData%\dskr-vhd に GUID 付きで作成します。
    既存ファイルは上書きしません。ASCII 文字のパスを指定してください。

.PARAMETER StatePath
    状態ファイルの出力先。省略時は
    %ProgramData%\dskr-vhd\state-<fs>-<cluster>.json。

.PARAMETER LogPath
    ログファイルの出力先。省略時は
    %TEMP%\dskr-harness\vhd-<fs>-<cluster>-<timestamp>.log。

.PARAMETER Force
    確認プロンプトを省略する。

.PARAMETER DryRun
    実際の変更を行わず、実行内容だけを表示する。

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\vhd-filesystem.ps1 `
      -Action Setup -FileSystem exFAT -Force

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\vhd-filesystem.ps1 `
      -Action Teardown -FileSystem exFAT -Force
#>
[CmdletBinding()]
param(
    [ValidateSet('Setup', 'Status', 'Teardown')]
    [string]$Action = 'Status',

    [ValidateSet('NTFS', 'exFAT', 'FAT32', 'ReFS')]
    [string]$FileSystem = 'exFAT',

    [ValidateRange(1, 2040)]
    [int]$SizeGB = 8,

    [ValidateRange(0, 32768)]
    [int]$ClusterKB = 0,

    [string]$VhdPath = '',

    [string]$StatePath = '',

    [string]$LogPath = '',

    [switch]$Force,

    [switch]$DryRun
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$PSNativeCommandUseErrorActionPreference = $false

$script:RepoRoot = Split-Path -Parent $PSScriptRoot
$script:ProgramData = $env:ProgramData
if ([string]::IsNullOrEmpty($script:ProgramData)) {
    $script:ProgramData = Join-Path $env:SystemDrive 'ProgramData'
}
$script:DefaultStateDir = Join-Path $script:ProgramData 'dskr-vhd'
$script:Profile = $FileSystem.ToLowerInvariant() + '-' + $ClusterKB
$script:VhdFull = ''
$script:StateDir = ''
# StatePath / LogPath はパラメータの値をそのまま使う。ここで空文字に
# 初期化すると、スクリプトスコープの変数がパラメータと同じ名前のため
# 指定したパスが失われる。
$script:PassCount = 0
$script:SkipCount = 0
$script:FailCount = 0

if (-not [string]::IsNullOrEmpty($StatePath)) {
    $script:StatePath = [System.IO.Path]::GetFullPath($StatePath)
    $script:StateDir = Split-Path -Parent $script:StatePath
} else {
    $script:StateDir = $script:DefaultStateDir
    $script:StatePath = Join-Path $script:StateDir ('state-' + $script:Profile + '.json')
}

$script:LogDir = Join-Path ([System.IO.Path]::GetTempPath()) 'dskr-harness'
if (-not [string]::IsNullOrEmpty($LogPath)) {
    $script:LogPath = [System.IO.Path]::GetFullPath($LogPath)
} else {
    $script:LogPath = Join-Path $script:LogDir ('vhd-' + $script:Profile + '-' + (Get-Date -Format 'yyyyMMdd-HHmmss') + '.log')
}

# ログ・コンソールにローカルのユーザー名・PC 名・絶対パスを残さない。
function Protect-Text {
    param([string]$Text)
    if ([string]::IsNullOrEmpty($Text)) { return '' }
    $value = $Text
    $replacements = @(
        @($script:VhdFull, '<vhd>'),
        @($script:StateDir, '<state>'),
        @($script:RepoRoot, '<repo>'),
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
    $logDir = Split-Path -Parent $script:LogPath
    if (-not [string]::IsNullOrEmpty($logDir)) {
        New-Item -ItemType Directory -Path $logDir -Force | Out-Null
    }
    Set-Content -Path $script:LogPath -Value '' -Encoding UTF8
}

function Write-LogLine {
    param([string]$Message)
    if ($DryRun) { return }
    if ([string]::IsNullOrEmpty($script:LogPath)) { return }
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

function Write-Skip {
    param([string]$Message)
    $script:SkipCount++
    $safe = Protect-Text $Message
    Write-Host "SKIP $safe" -ForegroundColor Yellow
    Write-LogLine "SKIP $safe"
}

function Write-Fail {
    param([string]$Message)
    $script:FailCount++
    $safe = Protect-Text $Message
    Write-Host "FAIL $safe" -ForegroundColor Red
    Write-LogLine "FAIL $safe"
}

function Test-IsAdmin {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = New-Object Security.Principal.WindowsPrincipal($identity)
    return $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Test-Prerequisites {
    $commands = @(
        'Mount-DiskImage', 'Dismount-DiskImage', 'Get-DiskImage',
        'Initialize-Disk', 'New-Partition', 'Get-Partition', 'Format-Volume',
        'Get-Volume', 'Get-Disk', 'Set-Disk'
    )
    $missing = @()
    foreach ($name in $commands) {
        if (-not (Get-Command $name -ErrorAction SilentlyContinue)) {
            $missing += $name
        }
    }
    $diskpart = Join-Path $env:SystemRoot 'System32\diskpart.exe'
    if (-not (Test-Path -LiteralPath $diskpart)) {
        $missing += 'diskpart.exe'
    }
    if ($missing.Count -gt 0) {
        Write-Fail ('必要なコマンドがありません: ' + ($missing -join ', '))
        Write-Info 'Windows PowerShell 5.1 で実行してください (Storage モジュールが必要です)。'
        return $false
    }
    Write-Pass '必要なコマンド (diskpart / Storage)'
    if (Test-IsAdmin) {
        Write-Info '管理者権限: あり'
    } else {
        Write-Info '管理者権限: なし (Setup / Teardown には必要)'
    }
    return $true
}

function Get-VolumeLabel {
    switch ($FileSystem) {
        'NTFS' { return 'DSKR-NTFS' }
        'exFAT' { return 'DSKR-EXFAT' }
        'FAT32' { return 'DSKR-FAT32' }
        'ReFS' { return 'DSKR-REFS' }
        default { return 'DSKR-TEST' }
    }
}

function Get-State {
    if (-not (Test-Path -LiteralPath $script:StatePath)) { return $null }
    try {
        return (Get-Content -Path $script:StatePath -Raw -Encoding UTF8 | ConvertFrom-Json)
    } catch {
        throw ('状態ファイルを読み取れません: ' + $_.Exception.Message)
    }
}

function Save-State {
    param(
        [string]$Vhd,
        [int]$DiskNumber,
        [string]$DriveLetter,
        [string]$VolumePath,
        [string]$TestRoot,
        [int]$ClusterSize
    )
    $state = [ordered]@{
        Version = 1
        FileSystem = $FileSystem
        ClusterKB = $ClusterKB
        ClusterSize = $ClusterSize
        SizeGB = $SizeGB
        VhdPath = $Vhd
        DiskNumber = $DiskNumber
        DriveLetter = $DriveLetter
        VolumePath = $VolumePath
        TestRoot = $TestRoot
        Created = (Get-Date).ToString('o')
    }
    if ($DryRun) { return }
    New-Item -ItemType Directory -Path $script:StateDir -Force | Out-Null
    $json = $state | ConvertTo-Json -Depth 4
    Set-Content -Path $script:StatePath -Value $json -Encoding UTF8
}

function Get-VhdFullPath {
    if (-not [string]::IsNullOrEmpty($VhdPath)) {
        $full = [System.IO.Path]::GetFullPath($VhdPath)
    } else {
        $name = 'dskr-' + $script:Profile + '-' + [guid]::NewGuid().ToString('N') + '.vhdx'
        $full = Join-Path $script:StateDir $name
    }
    $repoPrefix = [System.IO.Path]::GetFullPath($script:RepoRoot).TrimEnd('\') + '\'
    if ($full.StartsWith($repoPrefix, [System.StringComparison]::OrdinalIgnoreCase)) {
        throw 'VHDX をリポジトリ内に作成できません。リポジトリ外のパスを指定してください。'
    }
    if ($full -match '[^\x00-\x7F]') {
        throw 'VHDX のパスには ASCII 文字だけを使用してください (diskpart の制約)。'
    }
    return $full
}

# DiskPart のスクリプトは作業ディレクトリに置き、本文を ASCII で書く。
# VHDX のパスは ASCII に限定しているため、絶対パスをそのまま渡せる。
function Invoke-DiskPart {
    param(
        [Parameter(Mandatory = $true)][string]$WorkingDirectory,
        [Parameter(Mandatory = $true)][string[]]$Lines
    )
    $name = 'diskpart-' + [guid]::NewGuid().ToString('N') + '.txt'
    $path = Join-Path $WorkingDirectory $name
    Set-Content -Path $path -Value $Lines -Encoding ASCII
    $diskpart = Join-Path $env:SystemRoot 'System32\diskpart.exe'
    if (-not (Test-Path -LiteralPath $diskpart)) { $diskpart = 'diskpart.exe' }
    # Windows PowerShell 5.1 では Stop のまま 2>&1 すると、ネイティブ
    # コマンドの stderr が NativeCommandError として例外化される。
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $output = (& $diskpart /s $path 2>&1 | Out-String)
        $code = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previous
        Remove-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue
    }
    if ($null -eq $code) { $code = 1 }
    return [pscustomobject]@{ ExitCode = [int]$code; Output = [string]$output }
}

function New-VhdFile {
    param([string]$Path)
    $parent = Split-Path -Parent $Path
    New-Item -ItemType Directory -Path $parent -Force | Out-Null
    $lines = @(
        ('create vdisk file="' + $Path + '" maximum=' + ($SizeGB * 1024) + ' type=expandable'),
        'exit'
    )
    $result = Invoke-DiskPart -WorkingDirectory $parent -Lines $lines
    if ($result.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $Path)) {
        return [pscustomobject]@{ Ok = $false; Output = $result.Output; ExitCode = $result.ExitCode }
    }
    return [pscustomobject]@{ Ok = $true; Output = $result.Output; ExitCode = 0 }
}

# Mount-DiskImage は VHDX ファイルの ACL をマウントしたボリュームに
# 引き継ぐ。通常ユーザーで TUI テストを実行できるよう、VHDX ファイルに
# Authenticated Users の変更権限を付与する。テスト用の一時ディスクだけが対象。
function Set-VhdFileAcl {
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path)) { return $false }
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        & icacls.exe $Path /grant '*S-1-5-11:(M)' /C | Out-Null
        $code = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previous
    }
    if ($code -ne 0) {
        Write-Info ('VHDX の ACL を更新できませんでした (icacls exit ' + $code + ')')
        return $false
    }
    return $true
}

function Mount-VhdFile {
    param([string]$Path)
    try {
        Mount-DiskImage -ImagePath $Path -ErrorAction Stop | Out-Null
        return $true
    } catch {
        Write-Info ('Mount-DiskImage に失敗しました。diskpart で再試行します: ' + $_.Exception.Message)
    }
    $parent = Split-Path -Parent $Path
    $lines = @(
        ('select vdisk file="' + $Path + '"'),
        'attach vdisk',
        'exit'
    )
    $result = Invoke-DiskPart -WorkingDirectory $parent -Lines $lines
    if ($result.ExitCode -ne 0) {
        Write-Info ('diskpart attach の出力: ' + $result.Output)
        return $false
    }
    return $true
}

function Get-VhdDisk {
    param([string]$Path)
    $deadline = (Get-Date).AddSeconds(20)
    do {
        try {
            $image = Get-DiskImage -ImagePath $Path -ErrorAction Stop
            if ($null -ne $image -and $null -ne $image.Attached -and $image.Attached) {
                $disk = $image | Get-Disk -ErrorAction Stop | Select-Object -First 1
                if ($null -ne $disk) { return $disk }
            }
        } catch { }
        Start-Sleep -Milliseconds 500
    } while ((Get-Date) -lt $deadline)
    return $null
}

function Dismount-VhdFile {
    param([string]$Path)
    for ($i = 0; $i -lt 3; $i++) {
        try {
            Dismount-DiskImage -ImagePath $Path -Confirm:$false -ErrorAction Stop | Out-Null
            return $true
        } catch {
            Start-Sleep -Milliseconds 700
        }
    }
    $parent = Split-Path -Parent $Path
    $lines = @(
        ('select vdisk file="' + $Path + '"'),
        'detach vdisk',
        'exit'
    )
    $result = Invoke-DiskPart -WorkingDirectory $parent -Lines $lines
    return ($result.ExitCode -eq 0)
}

function Remove-FailedSetup {
    param([string]$Path)
    if ([string]::IsNullOrEmpty($Path)) { return }
    try { [void](Dismount-VhdFile -Path $Path) } catch { }
    $stillAttached = $false
    try {
        $image = Get-DiskImage -ImagePath $Path -ErrorAction Stop
        $stillAttached = [bool]$image.Attached
    } catch { }
    if ($stillAttached) {
        Write-Info 'VHDX が接続されたままです。%ProgramData%\dskr-vhd を確認し、手動で切断してください。'
        return
    }
    try { Remove-Item -LiteralPath $Path -Force -ErrorAction Stop } catch { }
}

function Invoke-Setup {
    Write-Step ('VHDX を作成: ' + $FileSystem + ' / ' + $SizeGB + 'GB / cluster=' + $ClusterKB + 'KB')
    if (-not (Test-Prerequisites)) { return 1 }

    if (-not $DryRun -and -not (Test-IsAdmin)) {
        Write-Fail 'VHDX の作成には管理者権限が必要です。管理者として実行してください。'
        return 1
    }

    $existing = Get-State
    if ($null -ne $existing) {
        $attached = $false
        try {
            $image = Get-DiskImage -ImagePath $existing.VhdPath -ErrorAction Stop
            $attached = [bool]$image.Attached
        } catch { }
        if ($attached) {
            $volume = Get-Volume -DriveLetter $existing.DriveLetter -ErrorAction SilentlyContinue
            if ($null -ne $volume) {
                if (-not ($volume.FileSystem -ieq $FileSystem)) {
                    Write-Fail ('既存の VHDX のファイルシステムが違います: ' + $volume.FileSystem + ' (expected ' + $FileSystem + ')')
                    return 1
                }
                Write-Pass ('既存の VHDX を再利用します: ' + $existing.DriveLetter + ': ' + $volume.FileSystem)
                Write-Info ('テストルート: ' + $existing.TestRoot)
                Write-Info 'ACL 変更前の VHDX を再利用する場合、通常ユーザーで書き込めないことがあります。その場合は Teardown 後に再 Setup してください。'
                return 0
            }
        }
        Write-Fail ('状態ファイルがありますが VHDX を利用できません。先に -Action Teardown を実行してください: ' + $existing.VhdPath)
        return 1
    }

    $vhd = Get-VhdFullPath
    $script:VhdFull = $vhd
    if (Test-Path -LiteralPath $vhd) {
        Write-Fail ('指定した VHDX は既に存在します: ' + $vhd)
        return 1
    }

    if ($DryRun) {
        Write-Info ('作成予定: ' + $vhd)
        Write-Info 'diskpart create vdisk -> ACL -> Mount-DiskImage -> Initialize-Disk -> New-Partition -> Format-Volume'
        Write-Info 'ACL: Authenticated Users に変更権限を付与'
        Write-Info ('ファイルシステム: ' + $FileSystem + ' / cluster=' + $ClusterKB + 'KB')
        Write-Pass 'DryRun: 変更していません'
        return 0
    }

    if (-not $Force) {
        $answer = Read-Host ('新しい VHDX を ' + $FileSystem + ' で作成・フォーマットします。続行しますか? [y/N]')
        if ($answer -notmatch '^(y|yes)$') {
            Write-Skip '中止しました'
            return 1
        }
    }

    Write-Step 'VHDX ファイルを作成'
    $created = New-VhdFile -Path $vhd
    if (-not $created.Ok) {
        # VHDX 非対応環境では VHD にフォールバックする。
        if ([System.IO.Path]::GetExtension($vhd) -ieq '.vhdx') {
            $fallback = [System.IO.Path]::ChangeExtension($vhd, '.vhd')
            Write-Info ('VHDX の作成に失敗したため VHD を試します: ' + (Split-Path -Leaf $fallback))
            $created = New-VhdFile -Path $fallback
            if ($created.Ok) {
                $vhd = $fallback
                $script:VhdFull = $vhd
                Write-Info 'VHD 形式で作成しました'
            }
        }
    }
    if (-not $created.Ok) {
        Write-Fail 'VHDX を作成できませんでした'
        Write-Info ('diskpart: ' + $created.Output)
        return 1
    }
    Write-Pass ('VHDX: ' + (Split-Path -Leaf $vhd))

    Write-Step 'VHDX の ACL を設定'
    if (Set-VhdFileAcl -Path $vhd) {
        Write-Pass '通常ユーザーから VHDX を書き込み可能に設定'
    } else {
        Write-Skip 'VHDX の ACL を設定できませんでした (通常ユーザーの書き込みは失敗する可能性があります)'
    }

    Write-Step 'VHDX を接続'
    if (-not (Mount-VhdFile -Path $vhd)) {
        Write-Fail 'VHDX を接続できませんでした'
        Remove-FailedSetup -Path $vhd
        return 1
    }
    $disk = Get-VhdDisk -Path $vhd
    if ($null -eq $disk) {
        Write-Fail '接続した VHDX のディスクを取得できませんでした'
        Remove-FailedSetup -Path $vhd
        return 1
    }
    if ($disk.IsSystem -or $disk.IsBoot) {
        Write-Fail 'VHDX がシステム / ブートディスクとして認識されました。安全のため中止します。'
        Remove-FailedSetup -Path $vhd
        return 1
    }
    Write-Pass ('ディスク番号: ' + $disk.Number)

    try {
        try { Set-Disk -Number $disk.Number -IsOffline $false -ErrorAction Stop } catch { }
        try { Set-Disk -Number $disk.Number -IsReadOnly $false -ErrorAction Stop } catch { }

        Write-Step 'パーティションを作成'
        $disk = Get-Disk -Number $disk.Number -ErrorAction Stop
        if ($disk.PartitionStyle -eq 'RAW') {
            Initialize-Disk -Number $disk.Number -PartitionStyle MBR -Confirm:$false -ErrorAction Stop | Out-Null
        }
        $partition = New-Partition -DiskNumber $disk.Number -UseMaximumSize -AssignDriveLetter -ErrorAction Stop
        if ($null -eq $partition) { throw 'パーティションを作成できませんでした' }
        Write-Pass ('パーティション: ' + $partition.PartitionNumber)

        Write-Step ('フォーマット: ' + $FileSystem)
        $formatParams = @{
            Partition = $partition
            FileSystem = $FileSystem
            NewFileSystemLabel = (Get-VolumeLabel)
            Confirm = $false
            Force = $true
            ErrorAction = 'Stop'
        }
        if ($ClusterKB -gt 0) {
            $formatParams['AllocationUnitSize'] = [uint32]($ClusterKB * 1024)
        }
        try {
            $volume = Format-Volume @formatParams
        } catch {
            $message = $_.Exception.Message
            if ($FileSystem -eq 'ReFS') {
                Write-Skip ('ReFS を作成できません (エディションまたは環境が非対応): ' + $message)
                Remove-FailedSetup -Path $vhd
                return 3
            }
            if ($FileSystem -eq 'exFAT' -or $FileSystem -eq 'FAT32') {
                Write-Skip ('この環境では ' + $FileSystem + ' / cluster=' + $ClusterKB + 'KB をフォーマットできません: ' + $message)
                Remove-FailedSetup -Path $vhd
                return 3
            }
            throw
        }
        if ($null -eq $volume) { throw 'Format-Volume がボリュームを返しませんでした' }
        $letter = [string]$volume.DriveLetter
        if ([string]::IsNullOrEmpty($letter) -or $letter -eq [string][char]0) {
            $partition = Get-Partition -DiskNumber $disk.Number -PartitionNumber $partition.PartitionNumber -ErrorAction Stop
            $letter = [string]$partition.DriveLetter
        }
        if ([string]::IsNullOrEmpty($letter) -or $letter -eq [string][char]0) {
            throw 'ドライブレターを取得できませんでした'
        }
        $volume = Get-Volume -DriveLetter $letter -ErrorAction Stop
        if (-not ($volume.FileSystem -ieq $FileSystem)) {
            throw ('ファイルシステムが想定と違います: ' + $volume.FileSystem + ' (expected ' + $FileSystem + ')')
        }
        if ($ClusterKB -gt 0 -and [int]$volume.AllocationUnitSize -ne ($ClusterKB * 1024)) {
            Write-Info ('クラスタサイズが指定と違います: ' + $volume.AllocationUnitSize + ' bytes (requested ' + ($ClusterKB * 1024) + ')')
        }
        Write-Pass ('ボリューム: ' + $letter + ': ' + $volume.FileSystem + ' / ' + $volume.AllocationUnitSize + ' bytes/cluster')

        $testRoot = $letter + ':\dskr-test'
        New-Item -ItemType Directory -Path $testRoot -Force | Out-Null
        $probe = Join-Path $testRoot 'probe.txt'
        Set-Content -Path $probe -Value 'dskr' -NoNewline -Encoding ASCII
        if (-not (Test-Path -LiteralPath $probe)) { throw 'テストルートに書き込めません' }
        Remove-Item -LiteralPath $probe -Force
        if ($volume.FileSystem -ieq 'NTFS') {
            # 通常ユーザーで TUI テストを実行できるよう、一時 VHDX の
            # テストルートに Authenticated Users のフルコントロールを付与する。
            $previous = $ErrorActionPreference
            $ErrorActionPreference = 'Continue'
            try {
                & icacls.exe $testRoot /grant '*S-1-5-11:(OI)(CI)F' /T /C | Out-Null
            } finally {
                $ErrorActionPreference = $previous
            }
        }
        Write-Pass ('テストルート: ' + $testRoot)

        Save-State -Vhd $vhd -DiskNumber $disk.Number -DriveLetter $letter `
            -VolumePath ([string]$volume.Path) -TestRoot $testRoot `
            -ClusterSize ([int]$volume.AllocationUnitSize)
        Write-Pass ('状態ファイル: ' + (Split-Path -Leaf $script:StatePath))
        return 0
    } catch {
        Write-Fail ('VHDX の初期化 / フォーマットに失敗しました: ' + $_.Exception.Message)
        Remove-FailedSetup -Path $vhd
        return 1
    }
}

function Invoke-Status {
    Write-Step ('VHDX の状態: ' + $FileSystem + ' / cluster=' + $ClusterKB + 'KB')
    if (-not (Test-Prerequisites)) { return 1 }
    $state = Get-State
    if ($null -eq $state) {
        Write-Info ('状態ファイルがありません: ' + $script:StatePath)
        return 0
    }
    Write-Info ('VHDX: ' + $state.VhdPath)
    Write-Info ('テストルート: ' + $state.TestRoot)
    $attached = $false
    try {
        $image = Get-DiskImage -ImagePath $state.VhdPath -ErrorAction Stop
        $attached = [bool]$image.Attached
    } catch { }
    Write-Info ('接続: ' + $attached)
    if ($attached) {
        $volume = Get-Volume -DriveLetter $state.DriveLetter -ErrorAction SilentlyContinue
        if ($null -ne $volume) {
            Write-Info ('ボリューム: ' + $state.DriveLetter + ': ' + $volume.FileSystem + ' / ' + $volume.AllocationUnitSize + ' bytes/cluster')
            Write-Pass 'VHDX は利用可能です'
        } else {
            Write-Fail 'VHDX は接続されていますがボリュームを取得できません'
            return 1
        }
    } else {
        Write-Skip 'VHDX は接続されていません'
    }
    return 0
}

function Invoke-Teardown {
    Write-Step ('VHDX を切断: ' + $FileSystem + ' / cluster=' + $ClusterKB + 'KB')
    $state = Get-State
    if ($null -eq $state) {
        Write-Info ('状態ファイルがありません: ' + $script:StatePath)
        return 0
    }
    if (-not (Test-Prerequisites)) { return 1 }
    if (-not $DryRun -and -not (Test-IsAdmin)) {
        Write-Fail 'VHDX の切断には管理者権限が必要です。管理者として実行してください。'
        return 1
    }
    if ($DryRun) {
        Write-Info ('切断予定: ' + $state.VhdPath)
        Write-Info ('削除予定: ' + $script:StatePath)
        Write-Pass 'DryRun: 変更していません'
        return 0
    }
    if (-not $Force) {
        $answer = Read-Host ('VHDX を切断して削除します。続行しますか? [y/N]')
        if ($answer -notmatch '^(y|yes)$') {
            Write-Skip '中止しました'
            return 1
        }
    }

    Set-Location $script:RepoRoot
    if (Test-Path -LiteralPath $state.VhdPath) {
        if (-not (Dismount-VhdFile -Path $state.VhdPath)) {
            Write-Fail ('VHDX を切断できませんでした。開いているファイルがないか確認してください: ' + $state.VhdPath)
            return 1
        }
        Write-Pass 'VHDX を切断'
        try {
            Remove-Item -LiteralPath $state.VhdPath -Force -ErrorAction Stop
            Write-Pass 'VHDX を削除'
        } catch {
            Write-Fail ('VHDX を削除できませんでした: ' + $_.Exception.Message)
            return 1
        }
    } else {
        Write-Info 'VHDX ファイルは既にありません'
    }
    Remove-Item -LiteralPath $script:StatePath -Force -ErrorAction SilentlyContinue
    Write-Pass '状態ファイルを削除'
    return 0
}

Initialize-Log
Write-LogLine ('dskr VHDX harness / action=' + $Action + ' / fs=' + $FileSystem + ' / cluster=' + $ClusterKB + 'KB')

$exitCode = 1
try {
    switch ($Action) {
        'Setup' { $exitCode = Invoke-Setup }
        'Status' { $exitCode = Invoke-Status }
        'Teardown' { $exitCode = Invoke-Teardown }
        default { $exitCode = 1 }
    }
} catch {
    Write-Fail ('予期しないエラー: ' + $_.Exception.Message)
    if (-not [string]::IsNullOrEmpty($_.ScriptStackTrace)) {
        Write-Info $_.ScriptStackTrace
    }
    $exitCode = 1
} finally {
    Write-Step '結果'
    $summary = ("PASS: {0}  SKIP: {1}  FAIL: {2}" -f $script:PassCount, $script:SkipCount, $script:FailCount)
    Write-Host $summary
    Write-LogLine $summary
    if (-not [string]::IsNullOrEmpty($script:LogPath) -and -not $DryRun) {
        Write-Host ('ログ: %TEMP%\dskr-harness\' + (Split-Path -Leaf $script:LogPath))
    }
}

exit $exitCode
