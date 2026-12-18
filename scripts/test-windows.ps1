#requires -Version 5.1
<#
.SYNOPSIS
    dskr の Windows 実機テストハーネス。

.DESCRIPTION
    次の順で検証し、PASS / FAIL / SKIP を集計します。

    1. 環境情報 (Windows の版本、PowerShell、rustc/cargo、ファイルシステム)
    2. cargo test --release --locked
    3. scripts\build-windows.ps1 -Zip による配布 zip の作成
    4. zip の同梱物、SHA-256、dskr.exe --version、日英文書の内容
    5. OS Locale と既定表示言語、--lang en/ja、LC_ALL=C、不正な DSKR_LANG
    6. 画面なし出力、JSON / CSV / Markdown / HTML、隠し属性、長いパス、ジャンクション
    7. UNC パス (\localhost\C$ または -UncTestPath で指定した共有) のスモークテスト (任意)
    8. -Manual 指定時のみ、TUI 削除の手動確認

    VHDX 上の非 NTFS を検証する場合は -TestRoot と -ExpectedFileSystem を
    指定します。ローカル NTFS / ReFS / exFAT / FAT32 では通常削除を確認し、
    再帰削除も確認します (exFAT / FAT32 は読み取り専用ファイルを含む再帰削除が
    失敗する既知の制限があります)。その他のファイルシステムでは通常ファイル
    削除の拒否を確認します。-Manual の期待値はファイルシステムで異なります。
    再帰削除は管理者権限ではハード拒否されるため、-Manual は通常ユーザーの
    シェルで実行してください。

    TUI の削除は自動化しません。-Manual を指定すると、一時ディレクトリに
    ファイル・空ディレクトリ・非空ディレクトリ・ジャンクションを作成し、
    利用者が dskr の TUI で削除した後の状態を検証します。

.PARAMETER TestRoot
    テスト用の一時ディレクトリを作成する親ディレクトリ。省略時は %TEMP%。
    VHDX のテストルートを指定すると、そのファイルシステム上で検証します。

.PARAMETER ExpectedFileSystem
    期待するファイルシステム。Auto (既定) では NTFS を PASS、それ以外を
    SKIP として扱います。指定した場合は一致しなければ FAIL にします。

.PARAMETER SkipBuild
    既存の dist の zip を使って検証する (ビルドしない)。

.PARAMETER SkipTests
    cargo test を実行しない。

.PARAMETER SkipUnc
    UNC パスのスモークテストを実行しない。

.PARAMETER UncTestPath
    スモークテストに使う UNC パス (例: \\server\share)。省略時は
    \\localhost\C$ または \\<computer>\C$ を使う。指定したパスに
    アクセスできない場合は SKIP ではなく FAIL にする。

.PARAMETER SkipJunction
    ジャンクションのスモークテストを実行しない。

.PARAMETER SkipLongPath
    長いパス (>260 文字) のスモークテストを実行しない。

.PARAMETER Manual
    TUI 削除の手動確認を行う。ローカル NTFS / ReFS / exFAT / FAT32 では通常削除と
    再帰削除、その他のファイルシステムでは通常削除の拒否と再帰削除を確認する。
    再帰削除は管理者権限では実行できない。

.PARAMETER KeepTemp
    一時ディレクトリを削除せずに残す。手動確認や調査に使う。

.PARAMETER OutDir
    パッケージの出力先 (既定: dist)。

.PARAMETER LogPath
    ログファイルの出力先。省略時は %TEMP%\dskr-harness\windows-harness-<timestamp>.log
    を作成する (リポジトリ外)。

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\test-windows.ps1

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\test-windows.ps1 -Manual -KeepTemp

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\test-windows.ps1 `
      -TestRoot X:\dskr-test -ExpectedFileSystem exFAT -SkipBuild -SkipUnc
#>
[CmdletBinding()]
param(
    [switch]$SkipBuild,
    [switch]$SkipTests,
    [switch]$SkipUnc,
    [switch]$SkipJunction,
    [switch]$SkipLongPath,
    [switch]$Manual,
    [switch]$KeepTemp,
    [string]$TestRoot = '',
    [string]$UncTestPath = '',
    [ValidateSet('Auto', 'NTFS', 'exFAT', 'FAT32', 'ReFS', 'Other')]
    [string]$ExpectedFileSystem = 'Auto',
    [string]$OutDir = 'dist',
    [string]$LogPath = ''
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$ProgressPreference = 'SilentlyContinue'
$PSNativeCommandUseErrorActionPreference = $false

$script:RepoRoot = Split-Path -Parent $PSScriptRoot
$script:BuildScript = Join-Path $script:RepoRoot 'scripts\build-windows.ps1'
$script:Version = ''
$script:TempRoot = $null
$script:PackageRoot = $null
$script:ZipPath = $null
$script:PkgRoot = $null
$script:PassCount = 0
$script:FailCount = 0
$script:SkipCount = 0
$script:LogPath = $LogPath
$script:LogIsDefault = $false
$script:WindowsBuild = 0
$script:IsNtfs = $false
$script:IsRefs = $false
$script:IsHandleDeleteFs = $false
$script:IsElevated = $false
$script:ActualFileSystem = ''
$script:VolumeRoot = ''
$script:ClusterSize = 0
$script:TestRootProvided = $false
$script:HiddenAttrSet = $false
$script:SystemAttrSet = $false
$script:UnicodeName = 'unicode-日本語.txt'
$script:UnicodeSet = $false

# ログ・コンソールにローカルのユーザー名・PC 名・絶対パスを残さない。
function Protect-Text {
    param([string]$Text)
    if ([string]::IsNullOrEmpty($Text)) { return '' }
    $value = $Text
    $replacements = @(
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

function Write-LogLine {
    param([string]$Message)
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

function Show-Tail {
    param([string]$Text, [int]$Lines = 25)
    if ([string]::IsNullOrEmpty($Text)) { return }
    $parts = @($Text -split "`r?`n")
    $parts | Select-Object -Last $Lines | ForEach-Object {
        if (-not [string]::IsNullOrEmpty($_)) { Write-Info $_ }
    }
}

function Quote-Arg {
    param([string]$Value)
    if ($Value -match '[\s"]') {
        return '"' + ($Value -replace '"', '\"') + '"'
    }
    return $Value
}

# ネイティブコマンドを実行し、stdout / stderr / exit code を返す。
# -ClearLocaleEnv は DSKR_LANG / LC_ALL / LC_MESSAGES / LANG / LANGUAGE を
# 子プロセスから除き、OS Locale の動作を確認するために使う。
function Invoke-Process {
    param(
        [Parameter(Mandatory = $true)][string]$FilePath,
        [string[]]$Arguments = @(),
        [hashtable]$Environment = @{},
        [switch]$ClearLocaleEnv,
        [string]$WorkingDirectory = '',
        [int]$TimeoutSeconds = 0
    )
    if ([string]::IsNullOrEmpty($WorkingDirectory)) {
        $WorkingDirectory = $script:RepoRoot
    }

    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $FilePath
    $psi.Arguments = (($Arguments | ForEach-Object { Quote-Arg ([string]$_) }) -join ' ')
    $psi.WorkingDirectory = $WorkingDirectory
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true
    try {
        $psi.StandardOutputEncoding = [System.Text.Encoding]::UTF8
        $psi.StandardErrorEncoding = [System.Text.Encoding]::UTF8
    } catch {
        # .NET Framework の古い環境では設定できない場合がある。
    }

    if ($ClearLocaleEnv) {
        foreach ($key in @('DSKR_LANG', 'LC_ALL', 'LC_MESSAGES', 'LANG', 'LANGUAGE')) {
            try { [void]$psi.EnvironmentVariables.Remove($key) } catch { }
        }
    }
    foreach ($key in $Environment.Keys) {
        $psi.EnvironmentVariables[[string]$key] = [string]$Environment[$key]
    }

    $process = New-Object System.Diagnostics.Process
    $process.StartInfo = $psi
    $timedOut = $false
    try {
        [void]$process.Start()
        $outTask = $process.StandardOutput.ReadToEndAsync()
        $errTask = $process.StandardError.ReadToEndAsync()
        if ($TimeoutSeconds -gt 0) {
            if (-not $process.WaitForExit($TimeoutSeconds * 1000)) {
                $timedOut = $true
                try { $process.Kill() } catch { }
                $process.WaitForExit()
            }
        } else {
            $process.WaitForExit()
        }
        return [pscustomobject]@{
            ExitCode = $process.ExitCode
            StdOut = [string]$outTask.Result
            StdErr = [string]$errTask.Result
            TimedOut = $timedOut
        }
    } finally {
        $process.Dispose()
    }
}

# ユーザーの既定ロケール名 (GetUserDefaultLocaleName) を取得する。
# dskr の Windows provider と同じ API を使い、期待言語を決める。
function Get-UserDefaultLocaleName {
    if (-not ('Win32.Locale' -as [type])) {
        Add-Type -Namespace Win32 -Name Locale -MemberDefinition @'
[DllImport("kernel32.dll", CharSet = CharSet.Unicode)]
public static extern int GetUserDefaultLocaleName(System.Text.StringBuilder lpLocaleName, int cchLocaleName);
'@
    }
    $buffer = New-Object System.Text.StringBuilder 85
    $length = [Win32.Locale]::GetUserDefaultLocaleName($buffer, $buffer.Capacity)
    if ($length -le 0) { return $null }
    return $buffer.ToString()
}

function Get-HelpLocale {
    param([string]$Text)
    if ($Text -match '表示言語') { return 'ja' }
    if ($Text -match 'Display language') { return 'en' }
    return 'unknown'
}

function Get-TreeNodeNames {
    param($Node)
    $names = @([string]$Node.name)
    $children = $Node.PSObject.Properties['children']
    if ($null -ne $children -and $null -ne $children.Value) {
        foreach ($child in @($children.Value)) {
            $names += Get-TreeNodeNames $child
        }
    }
    return $names
}

function Find-TreeNode {
    param($Node, [string]$Name)
    if ([string]$Node.name -eq $Name) { return $Node }
    $children = $Node.PSObject.Properties['children']
    if ($null -ne $children -and $null -ne $children.Value) {
        foreach ($child in @($children.Value)) {
            $found = Find-TreeNode $child $Name
            if ($null -ne $found) { return $found }
        }
    }
    return $null
}

function Test-IsElevated {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = New-Object Security.Principal.WindowsPrincipal($identity)
    return $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Initialize-Harness {
    if (-not (Test-Path (Join-Path $script:RepoRoot 'Cargo.toml'))) {
        throw ('Cargo.toml が見つかりません: ' + $script:RepoRoot)
    }
    Set-Location $script:RepoRoot

    $cargoToml = Get-Content -Path (Join-Path $script:RepoRoot 'Cargo.toml') -Raw -Encoding UTF8
    if ($cargoToml -notmatch '(?m)^version\s*=\s*"([^"]+)"') {
        throw 'Cargo.toml から version を読み取れません'
    }
    $script:Version = $Matches[1]

    if ([string]::IsNullOrEmpty($script:LogPath)) {
        $script:LogIsDefault = $true
        $logDir = Join-Path ([System.IO.Path]::GetTempPath()) 'dskr-harness'
        New-Item -ItemType Directory -Path $logDir -Force | Out-Null
        $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
        $script:LogPath = Join-Path $logDir ('windows-harness-' + $stamp + '.log')
    }
    $logDir = Split-Path -Parent $script:LogPath
    if (-not [string]::IsNullOrEmpty($logDir)) {
        New-Item -ItemType Directory -Path $logDir -Force | Out-Null
    }
    try {
        Set-Content -Path $script:LogPath -Value '' -Encoding UTF8
    } catch {
        Write-Warning ('ログを作成できませんでした: ' + (Protect-Text $_.Exception.Message))
        $script:LogPath = ''
    }
    Write-LogLine ('dskr Windows harness v' + $script:Version)
    Write-LogLine ('Started: ' + (Get-Date -Format 'yyyy-MM-ddTHH:mm:ss'))

    # パッケージは常に C: の %TEMP% に展開する。テストデータだけを
    # -TestRoot (VHDX 上の非 NTFS など) に置く。
    $script:PackageRoot = Join-Path ([System.IO.Path]::GetTempPath()) ('dskr-package-' + [guid]::NewGuid().ToString('N'))

    $script:TestRootProvided = -not [string]::IsNullOrEmpty($TestRoot)
    if ($script:TestRootProvided) {
        if ($TestRoot.StartsWith('\\') -or $TestRoot.StartsWith('//')) {
            throw 'TestRoot には UNC パスを指定できません。ローカルドライブを指定してください。'
        }
        $testRootFull = [System.IO.Path]::GetFullPath($TestRoot)
        if (Test-Path -LiteralPath $testRootFull -PathType Leaf) {
            throw ('TestRoot がファイルです: ' + $testRootFull)
        }
        New-Item -ItemType Directory -Path $testRootFull -Force | Out-Null
        $script:TempRoot = Join-Path $testRootFull ('dskr-harness-' + [guid]::NewGuid().ToString('N'))
    } else {
        $script:TempRoot = Join-Path ([System.IO.Path]::GetTempPath()) ('dskr-harness-' + [guid]::NewGuid().ToString('N'))
    }
    New-Item -ItemType Directory -Path $script:TempRoot -Force | Out-Null
}

function Test-Environment {
    Write-Step '環境情報'
    Write-Info ('Version    : ' + $script:Version)
    Write-Info ('PowerShell : ' + $PSVersionTable.PSVersion.ToString())
    Write-Info ('OS         : ' + [System.Environment]::OSVersion.VersionString)
    Write-Info ('CPU arch   : ' + [string]$env:PROCESSOR_ARCHITECTURE)
    $script:IsElevated = Test-IsElevated
    Write-Info ('Elevated   : ' + $script:IsElevated)

    try {
        $os = Get-CimInstance -ClassName Win32_OperatingSystem -ErrorAction Stop
        Write-Info ('Windows    : ' + $os.Caption + ' / ' + $os.Version + ' (build ' + $os.BuildNumber + ')')
        $script:WindowsBuild = [int]$os.BuildNumber
    } catch {
        Write-Info 'Windows の詳細情報を取得できませんでした'
        $script:WindowsBuild = 0
    }

    $rustc = Invoke-Process -FilePath 'rustc' -Arguments @('-V')
    if ($rustc.ExitCode -ne 0) {
        throw 'rustc が見つかりません。Rust (MSVC ツールチェーン) を導入してください。'
    }
    Write-Info ($rustc.StdOut.Trim())

    $cargo = Invoke-Process -FilePath 'cargo' -Arguments @('-V')
    if ($cargo.ExitCode -ne 0) {
        throw 'cargo が見つかりません。Rust (MSVC ツールチェーン) を導入してください。'
    }
    Write-Info ($cargo.StdOut.Trim())

    if ($script:WindowsBuild -ge 22000) {
        Write-Pass 'Windows 11 (build >= 22000)'
    } else {
        Write-Skip 'Windows 11 ではありません (ハンドルベース削除の実機確認は対象外)'
    }

    try {
        $drive = (Get-Item $script:TempRoot).PSDrive.Name
        if ([string]::IsNullOrEmpty($drive)) {
            throw 'テストルートのドライブレターを取得できません'
        }
        $volume = Get-Volume -DriveLetter $drive -ErrorAction Stop
        $script:ActualFileSystem = [string]$volume.FileSystem
        $script:IsNtfs = $script:ActualFileSystem -ieq 'NTFS'
        $script:IsRefs = $script:ActualFileSystem -ieq 'ReFS'
        $script:IsHandleDeleteFs = ($script:IsNtfs -or $script:IsRefs -or
            ($script:ActualFileSystem -ieq 'exFAT') -or
            ($script:ActualFileSystem -ieq 'FAT32'))
        $script:VolumeRoot = $drive + ':\'
        $script:ClusterSize = [int]$volume.AllocationUnitSize
        if ($script:ClusterSize -le 0) {
            try {
                $cimVolume = Get-CimInstance -ClassName Win32_Volume -Filter ("DriveLetter='" + $drive + ":'") -ErrorAction Stop
                $script:ClusterSize = [int]$cimVolume.BlockSize
            } catch { }
        }
        Write-Info ('Test volume: ' + $drive + ': ' + $script:ActualFileSystem + ' / ' + $script:ClusterSize + ' bytes/cluster')

        if ($ExpectedFileSystem -eq 'Auto') {
            if ($script:IsNtfs) {
                Write-Pass '一時ディレクトリは NTFS'
            } else {
                Write-Skip ('一時ディレクトリが NTFS ではありません: ' + $script:ActualFileSystem)
            }
        } else {
            $fsMatches = if ($ExpectedFileSystem -eq 'Other') {
                -not $script:IsNtfs
            } else {
                $script:ActualFileSystem -ieq $ExpectedFileSystem
            }
            if ($fsMatches) {
                Write-Pass ('テストボリュームのファイルシステム: ' + $script:ActualFileSystem)
            } else {
                Write-Fail ('テストボリュームのファイルシステムが想定と違います: ' + $script:ActualFileSystem + ' (expected ' + $ExpectedFileSystem + ')')
            }
        }
    } catch {
        if ($ExpectedFileSystem -eq 'Auto') {
            Write-Skip '一時ディレクトリのファイルシステムを判定できません'
        } else {
            Write-Fail ('一時ディレクトリのファイルシステムを判定できません: ' + $_.Exception.Message)
        }
    }
}

function Invoke-CargoTests {
    if ($SkipTests) {
        Write-Skip 'cargo test (SkipTests)'
        return $true
    }
    Write-Step 'cargo test --release --locked'
    $result = Invoke-Process -FilePath 'cargo' -Arguments @('test', '--release', '--locked')
    if ($result.ExitCode -eq 0) {
        Write-Pass 'cargo test --release --locked'
        return $true
    }
    Write-Fail ('cargo test が失敗しました (exit ' + $result.ExitCode + ')')
    Show-Tail ($result.StdOut + "`n" + $result.StdErr) 30
    return $false
}

function Invoke-BuildPackage {
    if ($SkipBuild) {
        Write-Skip 'パッケージビルド (SkipBuild)'
    } else {
        Write-Step 'Windows パッケージをビルド'
        $powershell = Join-Path $PSHOME 'powershell.exe'
        if (-not (Test-Path $powershell)) {
            $powershell = 'powershell'
        }
        $result = Invoke-Process -FilePath $powershell -Arguments @(
            '-NoProfile', '-ExecutionPolicy', 'Bypass',
            '-File', $script:BuildScript,
            '-Zip', '-OutDir', $OutDir
        )
        if ($result.ExitCode -ne 0) {
            Write-Fail ('scripts\build-windows.ps1 が失敗しました (exit ' + $result.ExitCode + ')')
            Show-Tail ($result.StdOut + "`n" + $result.StdErr) 40
            return
        }
        Write-Pass 'scripts\build-windows.ps1 -Zip'
    }

    $outFull = $OutDir
    if (-not [System.IO.Path]::IsPathRooted($outFull)) {
        $outFull = Join-Path $script:RepoRoot $outFull
    }
    $expectedName = 'dskr-' + $script:Version + '-windows-x86_64.zip'
    $zip = Join-Path $outFull $expectedName
    if (-not (Test-Path $zip)) {
        $candidates = @(Get-ChildItem -Path $outFull -Filter $expectedName -File -ErrorAction SilentlyContinue)
        if ($candidates.Count -gt 0) {
            $zip = $candidates[0].FullName
        }
    }
    if (-not (Test-Path $zip)) {
        Write-Fail ('配布 zip が見つかりません: ' + $zip)
        return
    }
    $script:ZipPath = $zip
    Write-Pass ('zip: ' + (Split-Path -Leaf $zip))
}

function Expand-Package {
    if ($null -eq $script:ZipPath) {
        Write-Skip 'zip の検証 (zip がないため)'
        return
    }
    Write-Step 'zip の内容を検証'
    # パッケージは C: の %TEMP% に展開する。非 NTFS の VHDX 上に
    # dskr.exe を展開すると、環境によってアクセスが拒否されるため。
    $dest = $script:PackageRoot
    New-Item -ItemType Directory -Path $dest -Force | Out-Null
    $probe = Join-Path $dest 'probe.txt'
    try {
        Set-Content -Path $probe -Value 'probe' -NoNewline -Encoding ASCII
        Remove-Item -LiteralPath $probe -Force
    } catch {
        Write-Fail ('パッケージ展開先に書き込めません: ' + $_.Exception.Message)
        return
    }
    try {
        Expand-Archive -Path $script:ZipPath -DestinationPath $dest -Force -ErrorAction Stop
    } catch {
        Write-Fail ('zip を展開できません: ' + $_.Exception.Message)
        Write-Info ('type: ' + $_.Exception.GetType().FullName)
        if ($null -ne $_.Exception.InnerException) {
            Write-Info ('inner: ' + $_.Exception.InnerException.Message)
        }
        return
    }

    $candidate = Join-Path $dest ('dskr-' + $script:Version + '-windows-x86_64')
    if (Test-Path $candidate) {
        $script:PkgRoot = $candidate
    } else {
        $dirs = @(Get-ChildItem -Path $dest -Directory)
        if ($dirs.Count -ne 1) {
            Write-Fail 'zip のトップフォルダを特定できません'
            return
        }
        $script:PkgRoot = $dirs[0].FullName
    }

    $root = $script:PkgRoot
    $expected = @(
        'dskr.exe', 'README.md', 'README.ja.md', 'USAGE.md', 'USAGE.ja.md',
        'ACCURACY.md', 'ACCURACY.ja.md', 'LICENSE', 'LICENSE-RUST-MIT',
        'LICENSE-RUST-APACHE', 'THIRD-PARTY-LICENSES.md', 'SHA256SUMS.txt'
    )
    $actual = @(Get-ChildItem -Path $root -Recurse -File | ForEach-Object {
        $_.FullName.Substring($root.Length + 1).Replace('\', '/')
    } | Sort-Object)
    $expectedSorted = @($expected | Sort-Object)
    if (($actual -join '|') -eq ($expectedSorted -join '|')) {
        Write-Pass 'zip の同梱ファイル一覧'
    } else {
        Write-Fail 'zip の同梱ファイル一覧が想定と違います'
        Write-Info ('expected: ' + ($expectedSorted -join ', '))
        Write-Info ('actual  : ' + ($actual -join ', '))
    }

    $subdirs = @(Get-ChildItem -Path $root -Directory)
    if ($subdirs.Count -eq 0) {
        Write-Pass 'zip に余分なフォルダなし'
    } else {
        Write-Fail 'zip に想定外のフォルダがあります'
    }

    $sumsPath = Join-Path $root 'SHA256SUMS.txt'
    if (Test-Path $sumsPath) {
        $sums = (Get-Content -Path $sumsPath -Raw).Trim()
        if ($sums -match '^([0-9A-Fa-f]{64})\s+\*?dskr\.exe$') {
            $expectedHash = $Matches[1].ToLowerInvariant()
            $actualHash = (Get-FileHash -Path (Join-Path $root 'dskr.exe') -Algorithm SHA256).Hash.ToLowerInvariant()
            if ($expectedHash -eq $actualHash) {
                Write-Pass 'SHA256SUMS.txt の dskr.exe'
            } else {
                Write-Fail 'SHA256SUMS.txt と dskr.exe のハッシュが一致しません'
            }
        } else {
            Write-Fail 'SHA256SUMS.txt の形式が不正です'
        }
    } else {
        Write-Fail 'SHA256SUMS.txt がありません'
    }

    $zipHashFile = $script:ZipPath + '.sha256'
    if (Test-Path $zipHashFile) {
        $zipHashText = (Get-Content -Path $zipHashFile -Raw).Trim()
        if ($zipHashText -match '^([0-9A-Fa-f]{64})\s+\*?(.+)$') {
            $expectedZipHash = $Matches[1].ToLowerInvariant()
            $actualZipHash = (Get-FileHash -Path $script:ZipPath -Algorithm SHA256).Hash.ToLowerInvariant()
            if ($expectedZipHash -eq $actualZipHash) {
                Write-Pass 'zip の SHA-256'
            } else {
                Write-Fail 'zip の SHA-256 が一致しません'
            }
        } else {
            Write-Fail 'zip の .sha256 の形式が不正です'
        }
    } else {
        Write-Fail 'zip の .sha256 がありません'
    }

    $exe = Join-Path $root 'dskr.exe'
    $versionResult = Invoke-Process -FilePath $exe -Arguments @('--version')
    $expectedVersion = 'dskr ' + $script:Version
    if ($versionResult.ExitCode -eq 0 -and $versionResult.StdOut.Trim() -eq $expectedVersion) {
        Write-Pass 'zip 内の dskr.exe --version'
    } else {
        Write-Fail ('zip 内の dskr.exe --version が想定と違います: ' + $versionResult.StdOut.Trim())
    }

    $docChecks = @(
        @{ File = 'README.md'; Needle = 'A fast file-size'; Label = 'README.md (English)' },
        @{ File = 'README.ja.md'; Needle = '高速なファイルサイズ'; Label = 'README.ja.md (Japanese)' },
        @{ File = 'USAGE.md'; Needle = 'Usage Guide'; Label = 'USAGE.md (English)' },
        @{ File = 'USAGE.ja.md'; Needle = '使い方ガイド'; Label = 'USAGE.ja.md (Japanese)' },
        @{ File = 'ACCURACY.md'; Needle = 'Measurement Specification'; Label = 'ACCURACY.md (English)' },
        @{ File = 'ACCURACY.ja.md'; Needle = '集計仕様'; Label = 'ACCURACY.ja.md (Japanese)' }
    )
    foreach ($check in $docChecks) {
        $path = Join-Path $root $check.File
        if ((Test-Path $path) -and ((Get-Content -Path $path -Raw -Encoding UTF8).Contains($check.Needle))) {
            Write-Pass $check.Label
        } else {
            Write-Fail ($check.Label + ' の内容が想定と違います')
        }
    }
}

function Test-Locale {
    if ($null -eq $script:PkgRoot) {
        Write-Skip 'OS Locale の検証 (パッケージがないため)'
        return
    }
    Write-Step 'OS Locale と表示言語'
    $osName = $null
    try {
        $osName = Get-UserDefaultLocaleName
    } catch {
        $osName = $null
    }
    if ($osName) {
        Write-Info ('OS user default locale: ' + $osName)
    } else {
        Write-Info 'OS user default locale: 取得できません'
    }

    $expected = 'en'
    if ($osName) {
        $primary = ($osName -split '[-_]')[0].ToLowerInvariant()
        if ($primary -eq 'ja') { $expected = 'ja' }
    }
    Write-Info ('Expected default: ' + $expected)

    $exe = Join-Path $script:PkgRoot 'dskr.exe'
    $result = Invoke-Process -FilePath $exe -Arguments @('--help') -ClearLocaleEnv
    $lang = Get-HelpLocale $result.StdOut
    if ($result.ExitCode -eq 0 -and $lang -eq $expected) {
        Write-Pass ('既定の help: ' + $lang)
    } else {
        Write-Fail ('既定の help: ' + $lang + ' (expected ' + $expected + ', exit ' + $result.ExitCode + ')')
        Show-Tail ($result.StdOut + "`n" + $result.StdErr)
    }

    $langChecks = @(
        @{ Arg = 'ja'; Needle = '表示言語' },
        @{ Arg = 'en'; Needle = 'Display language' }
    )
    foreach ($check in $langChecks) {
        $result = Invoke-Process -FilePath $exe -Arguments @('--lang', $check.Arg, '--help')
        if ($result.ExitCode -eq 0 -and $result.StdOut.Contains($check.Needle)) {
            Write-Pass ('--lang ' + $check.Arg)
        } else {
            Write-Fail ('--lang ' + $check.Arg + ' が想定と違います')
        }
    }

    $result = Invoke-Process -FilePath $exe -Arguments @('--help') -ClearLocaleEnv -Environment @{ LC_ALL = 'C'; LANG = 'ja_JP.UTF-8' }
    if ($result.ExitCode -eq 0 -and (Get-HelpLocale $result.StdOut) -eq 'en') {
        Write-Pass 'LC_ALL=C -> en'
    } else {
        Write-Fail 'LC_ALL=C が en になりません'
    }

    $result = Invoke-Process -FilePath $exe -Arguments @('--help') -ClearLocaleEnv -Environment @{ DSKR_LANG = 'fr'; LANG = 'ja_JP.UTF-8' }
    $invalidOk = $result.ExitCode -eq 0 -and (Get-HelpLocale $result.StdOut) -eq 'ja'
    $invalidOk = $invalidOk -and $result.StdErr.Contains('DSKR_LANG') -and $result.StdErr.Contains('fr')
    if ($invalidOk) {
        Write-Pass '不正な DSKR_LANG -> ja + 警告'
    } else {
        Write-Fail '不正な DSKR_LANG の warning / fallback が想定と違います'
        Show-Tail ($result.StdOut + "`n" + $result.StdErr)
    }

    $tree = Join-Path $script:TempRoot 'locale-tree'
    New-Item -ItemType Directory -Path $tree -Force | Out-Null
    Set-Content -Path (Join-Path $tree 'a.txt') -Value 'x' -NoNewline
    $result = Invoke-Process -FilePath $exe -Arguments @($tree, '--no-tui', '--color', 'never', '--threads', '1') -ClearLocaleEnv
    $needle = 'Total'
    if ($expected -eq 'ja') { $needle = '合計' }
    if ($result.ExitCode -eq 0 -and $result.StdOut.Contains($needle)) {
        Write-Pass ('既定のレポート: ' + $expected)
    } else {
        Write-Fail ('既定のレポートが ' + $expected + ' ではありません')
        Show-Tail ($result.StdOut + "`n" + $result.StdErr)
    }
}

function New-TestTree {
    $sandbox = Join-Path $script:TempRoot 'tree'
    New-Item -ItemType Directory -Path (Join-Path $sandbox 'sub') -Force | Out-Null
    Set-Content -Path (Join-Path $sandbox 'a.txt') -Value 'abc' -NoNewline
    Set-Content -Path (Join-Path $sandbox 'sub\b.txt') -Value ('x' * 100) -NoNewline
    try {
        [System.IO.File]::WriteAllText((Join-Path $sandbox $script:UnicodeName), 'u')
        $script:UnicodeSet = $true
    } catch {
        $script:UnicodeSet = $false
        Write-Skip ('Unicode ファイル名を作成できません: ' + $_.Exception.Message)
    }
    $hidden = Join-Path $sandbox 'hidden-attr.txt'
    Set-Content -Path $hidden -Value 'h' -NoNewline
    try {
        [System.IO.File]::SetAttributes($hidden, [System.IO.FileAttributes]::Hidden)
        $script:HiddenAttrSet = $true
    } catch {
        $script:HiddenAttrSet = $false
        Write-Skip '隠し属性を設定できません'
    }
    $system = Join-Path $sandbox 'system-attr.txt'
    Set-Content -Path $system -Value 's' -NoNewline
    try {
        [System.IO.File]::SetAttributes($system, [System.IO.FileAttributes]::System)
        $script:SystemAttrSet = $true
    } catch {
        $script:SystemAttrSet = $false
        Write-Skip 'システム属性を設定できません'
    }
    return $sandbox
}

function Get-ExpectedAllocated {
    param([uint64]$Logical, [uint64]$Cluster, [string]$FileSystem = '')
    if ($Logical -eq 0 -or $Cluster -eq 0) { return [uint64]0 }
    # ReFS は 1 クラスタ以下では 8 バイト境界、クラスタを超える場合は
    # クラスタ境界に丸める (Windows 11 build 26300 / 4096 bytes/cluster)。
    if ($FileSystem -ieq 'ReFS' -and $Logical -le $Cluster) {
        $units = [uint64]($Logical / 8)
        if (($Logical % 8) -ne 0) {
            $units = $units + 1
        }
        return [uint64]($units * 8)
    }
    # PowerShell の数値キャストは四捨五入するため、除算で切り上げない。
    $blocks = [uint64]($Logical / $Cluster)
    if (($Logical % $Cluster) -ne 0) {
        $blocks = $blocks + 1
    }
    return [uint64]($blocks * $Cluster)
}

# exFAT / FAT32 はスパース / 圧縮がなくクラスタ丸め、ReFS は小ファイルのみ
# 8 バイト境界として、割当サイズをファイルシステムの割当単位から独立に検証できる。
# GetCompressedFileSizeW の戻り値が論理サイズになっている場合はここで失敗する。
function Test-NonNtfsAllocation {
    param(
        [Parameter(Mandatory = $true)][string]$Exe,
        [Parameter(Mandatory = $true)][string]$Sandbox
    )
    Write-Step '非 NTFS の割当サイズ'
    if ($script:ClusterSize -le 0) {
        Write-Skip 'クラスタサイズを取得できないため割当サイズを検証しません'
        return
    }
    $cluster = [uint64]$script:ClusterSize
    $allocDir = Join-Path $Sandbox 'alloc'
    New-Item -ItemType Directory -Path $allocDir -Force | Out-Null
    $cases = @(
        @{ Name = 'empty.bin'; Size = [uint64]0 },
        @{ Name = 'tiny.bin'; Size = [uint64]1 },
        @{ Name = 'cluster.bin'; Size = $cluster },
        @{ Name = 'over.bin'; Size = [uint64]($cluster + 1) }
    )
    foreach ($case in $cases) {
        $path = Join-Path $allocDir $case.Name
        if ([uint64]$case.Size -eq 0) {
            [System.IO.File]::WriteAllBytes($path, (New-Object byte[] 0))
        } else {
            [System.IO.File]::WriteAllBytes($path, (New-Object byte[] ([int]$case.Size)))
        }
    }

    $json = Join-Path $script:TempRoot 'alloc.json'
    $result = Invoke-Process -FilePath $Exe -Arguments @($Sandbox, '--format', 'json', '--output', $json, '--threads', '1')
    if ($result.ExitCode -ne 0 -or -not (Test-Path $json)) {
        Write-Fail '割当サイズ検証の JSON 出力が失敗しました'
        Show-Tail ($result.StdOut + "`n" + $result.StdErr)
        return
    }
    $doc = $null
    try {
        $doc = Get-Content -Path $json -Raw -Encoding UTF8 | ConvertFrom-Json
    } catch {
        Write-Fail ('割当サイズ検証の JSON を解析できません: ' + $_.Exception.Message)
        return
    }
    if (-not [bool]$doc.allocated_collected) {
        Write-Fail 'allocated_collected が false です'
    }

    $ok = $true
    foreach ($case in $cases) {
        $node = Find-TreeNode $doc.tree $case.Name
        if ($null -eq $node) {
            Write-Fail ('割当サイズ検証: ' + $case.Name + ' が JSON にありません')
            $ok = $false
            continue
        }
        $expected = Get-ExpectedAllocated -Logical ([uint64]$case.Size) -Cluster $cluster -FileSystem $script:ActualFileSystem
        $actual = [uint64]$node.allocated
        $logical = [uint64]$node.logical
        if ($logical -ne [uint64]$case.Size) {
            Write-Fail ('logical が不一致: ' + $case.Name + ' expected=' + $case.Size + ' actual=' + $logical)
            $ok = $false
        }
        if ($actual -ne $expected) {
            Write-Fail ('allocated が不一致: ' + $case.Name + ' expected=' + $expected + ' actual=' + $actual + ' (cluster=' + $cluster + ')')
            $ok = $false
        }
    }
    if ($ok) {
        if ($script:ActualFileSystem -ieq 'ReFS') {
            Write-Pass ('割当サイズ = ReFS の小ファイル 8 バイト / クラスタ丸め (' + $cluster + ' bytes/cluster)')
        } else {
            Write-Pass ('割当サイズ = クラスタ丸め (' + $cluster + ' bytes/cluster)')
        }
    }
}

function Test-Functional {
    if ($null -eq $script:PkgRoot) {
        Write-Skip '機能テスト (パッケージがないため)'
        return
    }
    Write-Step '画面なし出力と JSON / CSV'
    $exe = Join-Path $script:PkgRoot 'dskr.exe'
    $sandbox = New-TestTree

    $result = Invoke-Process -FilePath $exe -Arguments @($sandbox, '--no-tui', '--color', 'never', '--threads', '1')
    if ($result.ExitCode -eq 0) {
        Write-Pass '概要レポート'
    } else {
        Write-Fail '概要レポートが失敗しました'
        Show-Tail ($result.StdOut + "`n" + $result.StdErr)
    }

    $json = Join-Path $script:TempRoot 'out.json'
    $result = Invoke-Process -FilePath $exe -Arguments @($sandbox, '--format', 'json', '--output', $json, '--threads', '1')
    if ($result.ExitCode -eq 0 -and (Test-Path $json)) {
        $doc = $null
        try {
            $doc = Get-Content -Path $json -Raw -Encoding UTF8 | ConvertFrom-Json
        } catch {
            Write-Fail ('JSON を解析できません: ' + $_.Exception.Message)
        }
        if ($null -ne $doc) {
            if ($doc.schema_version -eq 5) {
                Write-Pass 'JSON schema_version=5'
            } else {
                Write-Fail 'JSON schema_version が 5 ではありません'
            }
            if ($null -ne $doc.PSObject.Properties['errors']) {
                Write-Pass 'JSON errors[]'
            } else {
                Write-Fail 'JSON errors[] がありません'
            }
            if ($null -ne $doc.PSObject.Properties['volume']) {
                Write-Pass 'JSON volume'
            } else {
                Write-Fail 'JSON volume がありません'
            }
            $types = @('dir', 'file', 'other', 'blocked')
            if ($types -contains $doc.tree.type) {
                Write-Pass 'JSON tree.type'
            } else {
                Write-Fail 'JSON tree.type が想定外です'
            }

            $names = @(Get-TreeNodeNames $doc.tree)
            if (-not $script:UnicodeSet) {
                Write-Skip 'Unicode ファイル名 (作成できないため)'
            } elseif ($names -contains $script:UnicodeName) {
                Write-Pass 'Unicode ファイル名'
            } else {
                Write-Fail 'Unicode ファイル名が JSON に含まれていません'
            }
            if (-not $script:HiddenAttrSet -and -not $script:SystemAttrSet) {
                Write-Skip '隠し / システム属性の既定包含 (属性を設定できないため)'
            } else {
                $hiddenOk = (-not $script:HiddenAttrSet) -or ($names -contains 'hidden-attr.txt')
                $systemOk = (-not $script:SystemAttrSet) -or ($names -contains 'system-attr.txt')
                if ($hiddenOk -and $systemOk) {
                    Write-Pass '隠し / システム属性は既定で含まれる'
                } else {
                    Write-Fail '隠し / システム属性が既定の JSON に含まれていません'
                }
            }
        }
    } else {
        Write-Fail 'JSON 出力が失敗しました'
        Show-Tail ($result.StdOut + "`n" + $result.StdErr)
    }

    if (-not $script:IsNtfs) {
        Test-NonNtfsAllocation -Exe $exe -Sandbox $sandbox
    }

    if (-not $script:HiddenAttrSet -and -not $script:SystemAttrSet) {
        Write-Skip '--exclude-hidden の検証 (属性を設定できないため)'
    } else {
        $jsonExcluded = Join-Path $script:TempRoot 'out-excluded.json'
        $result = Invoke-Process -FilePath $exe -Arguments @($sandbox, '--format', 'json', '--output', $jsonExcluded, '--exclude-hidden', '--threads', '1')
        if ($result.ExitCode -eq 0 -and (Test-Path $jsonExcluded)) {
            try {
                $docExcluded = Get-Content -Path $jsonExcluded -Raw -Encoding UTF8 | ConvertFrom-Json
                $namesExcluded = @(Get-TreeNodeNames $docExcluded.tree)
                $hiddenGone = (-not $script:HiddenAttrSet) -or (-not ($namesExcluded -contains 'hidden-attr.txt'))
                $systemGone = (-not $script:SystemAttrSet) -or (-not ($namesExcluded -contains 'system-attr.txt'))
                if ($hiddenGone -and $systemGone) {
                    Write-Pass '--exclude-hidden で隠し / システム属性を除外'
                } else {
                    Write-Fail '--exclude-hidden でも隠し / システム属性が JSON に含まれています'
                }
            } catch {
                Write-Fail ('--exclude-hidden の JSON を解析できません: ' + $_.Exception.Message)
            }
        } else {
            Write-Fail '--exclude-hidden の JSON 出力が失敗しました'
        }
    }

    $csv = Join-Path $script:TempRoot 'out.csv'
    $result = Invoke-Process -FilePath $exe -Arguments @($sandbox, '--format', 'csv', '--output', $csv, '--threads', '1')
    if ($result.ExitCode -eq 0 -and (Test-Path $csv)) {
        $header = [string](Get-Content -Path $csv -TotalCount 1 -Encoding UTF8)
        $header = $header.TrimStart([char]0xFEFF)
        $expectedHeader = 'path,is_dir,allocated,logical,file_count,dir_count,error_count,truncated,cancelled,scan_truncated,scan_errors,allocated_collected,scan_blocked,schema_version,shared_once,shared_blocks_exact,shared_blocks_baseline'
        if ($header -eq $expectedHeader) {
            Write-Pass 'CSV ヘッダ'
        } else {
            Write-Fail 'CSV ヘッダが想定と違います'
            Write-Info $header
        }
    } else {
        Write-Fail 'CSV 出力が失敗しました'
    }

    foreach ($format in @('markdown', 'html')) {
        $path = Join-Path $script:TempRoot ('out.' + $format)
        $result = Invoke-Process -FilePath $exe -Arguments @($sandbox, '--format', $format, '--output', $path, '--threads', '1')
        if ($result.ExitCode -eq 0 -and (Test-Path $path) -and ((Get-Item $path).Length -gt 0)) {
            Write-Pass ('format ' + $format)
        } else {
            Write-Fail ('format ' + $format + ' が失敗しました')
        }
    }

    # 長いパス (>260 文字)。作成できた場合だけ検証する。
    if (-not $SkipLongPath) {
        Write-Step '長いパス (>260 文字)'
        $longBase = Join-Path $sandbox 'long'
        $longPath = $longBase
        for ($i = 0; $i -lt 12; $i++) {
            $longPath = $longPath + '\' + ('segment-' + ('x' * 16) + '-' + $i)
        }
        $extended = '\\?\' + $longPath
        try {
            [void][System.IO.Directory]::CreateDirectory($extended)
            [System.IO.File]::WriteAllText($extended + '\leaf.txt', 'x')
            $result = Invoke-Process -FilePath $exe -Arguments @($sandbox, '--format', 'json', '--output', (Join-Path $script:TempRoot 'long.json'), '--threads', '1')
            if ($result.ExitCode -eq 0) {
                $longDoc = Get-Content -Path (Join-Path $script:TempRoot 'long.json') -Raw -Encoding UTF8 | ConvertFrom-Json
                $longNames = @(Get-TreeNodeNames $longDoc.tree)
                if ($longNames -contains 'leaf.txt') {
                    Write-Pass '長いパスを走査'
                } else {
                    Write-Fail '長いパス配下のファイルが JSON にありません'
                }
            } else {
                Write-Fail '長いパスの走査が失敗しました'
                Show-Tail ($result.StdOut + "`n" + $result.StdErr)
            }
        } catch {
            Write-Skip ('長いパスを作成できません: ' + $_.Exception.Message)
        }
    } else {
        Write-Skip '長いパス (SkipLongPath)'
    }

    # ジャンクション。作成できた場合だけ検証する。
    if (-not $SkipJunction) {
        Write-Step 'ジャンクション'
        $target = Join-Path $sandbox 'junction-target'
        $junction = Join-Path $sandbox 'junction'
        New-Item -ItemType Directory -Path $target -Force | Out-Null
        Set-Content -Path (Join-Path $target 'data.txt') -Value 'x' -NoNewline
        $linkResult = Invoke-Process -FilePath $env:ComSpec -Arguments @('/c', 'mklink', '/J', $junction, $target)
        if ($linkResult.ExitCode -eq 0 -and (Test-Path $junction)) {
            $result = Invoke-Process -FilePath $exe -Arguments @($sandbox, '--format', 'json', '--output', (Join-Path $script:TempRoot 'junction.json'), '--threads', '1')
            if ($result.ExitCode -eq 0) {
                $junctionDoc = Get-Content -Path (Join-Path $script:TempRoot 'junction.json') -Raw -Encoding UTF8 | ConvertFrom-Json
                $node = Find-TreeNode $junctionDoc.tree 'junction'
                if ($null -ne $node -and $node.type -eq 'other') {
                    Write-Pass 'ジャンクションを other として扱う'
                } else {
                    Write-Fail 'ジャンクションの JSON type が other ではありません'
                }
            } else {
                Write-Fail 'ジャンクションを含む走査が失敗しました'
            }
        } else {
            Write-Skip ('ジャンクションを作成できません: ' + $linkResult.StdErr.Trim())
        }
    } else {
        Write-Skip 'ジャンクション (SkipJunction)'
    }

    # UNC。アクセスできる場合だけ検証する。-UncTestPath 指定時はその共有だけを使う。
    if (-not $SkipUnc) {
        Write-Step 'UNC パス'
        $explicitUnc = -not [string]::IsNullOrEmpty($UncTestPath)
        if ($explicitUnc -and -not $UncTestPath.StartsWith('\\')) {
            Write-Fail '-UncTestPath には UNC パス (\\server\share...) を指定してください'
        } else {
            $uncCandidates = @()
            if ($explicitUnc) {
                $uncCandidates = @($UncTestPath)
            } else {
                $uncCandidates = @('\\localhost\C$')
                if (-not [string]::IsNullOrEmpty($env:COMPUTERNAME)) {
                    $uncCandidates += ('\\' + $env:COMPUTERNAME + '\C$')
                }
            }
            $unc = $null
            foreach ($candidate in $uncCandidates) {
                if (Test-Path -LiteralPath $candidate -ErrorAction SilentlyContinue) {
                    $unc = $candidate
                    break
                }
            }
            if ($null -ne $unc) {
                Write-Info ('使用する UNC: ' + $unc)
                $result = Invoke-Process -FilePath $exe -Arguments @($unc, '--no-tui', '--max-depth', '1', '--top', '2', '--color', 'never', '--threads', '1') -TimeoutSeconds 60
                if ($result.TimedOut) {
                    Write-Skip 'UNC の走査が 60 秒でタイムアウト'
                } elseif ($result.ExitCode -eq 0) {
                    Write-Pass 'UNC の走査'
                } else {
                    Write-Fail ('UNC の走査が失敗しました (exit ' + $result.ExitCode + ')')
                    Show-Tail ($result.StdOut + "`n" + $result.StdErr)
                }
            } elseif ($explicitUnc) {
                Write-Fail '指定された UNC パスにアクセスできません (-UncTestPath)'
            } else {
                Write-Skip 'UNC (\localhost\C$ など) にアクセスできません (管理者権限が必要な場合があります)'
            }
        }
    } else {
        Write-Skip 'UNC (SkipUnc)'
    }

    $result = Invoke-Process -FilePath $exe -Arguments @($sandbox, '--no-tui', '--allow-delete')
    if ($result.ExitCode -ne 0) {
        Write-Pass '--allow-delete は画面なし出力で拒否'
    } else {
        Write-Fail '--allow-delete が画面なし出力で拒否されませんでした'
    }
}

function Test-ManualDeletion {
    if (-not $Manual) {
        return
    }
    Write-Step '手動 TUI 削除テスト'
    if ($null -eq $script:PkgRoot) {
        Write-Skip '手動削除テスト (パッケージがないため)'
        return
    }
    if ($script:IsElevated) {
        Write-Skip '手動 TUI 削除テストは管理者権限では実行できません (再帰削除がハード拒否されます)'
        return
    }
    if ($script:IsHandleDeleteFs -and -not ($script:WindowsBuild -ge 22000)) {
        Write-Skip 'NTFS / ReFS の通常削除テストは Windows 11 のみ対象です'
        return
    }

    $exe = Join-Path $script:PkgRoot 'dskr.exe'
    $manual = Join-Path $script:TempRoot 'manual'
    $emptyDir = Join-Path $manual 'empty-dir'
    $nonEmpty = Join-Path $manual 'nonempty-dir'
    $file = Join-Path $manual 'file.txt'
    $hiddenFile = Join-Path $manual '.hidden-file.txt'
    $hiddenDir = Join-Path $manual '.hidden-dir'
    $systemFile = Join-Path $manual 'system-attr.txt'
    $target = Join-Path $manual 'target'
    $junction = Join-Path $manual 'junction'
    $recursiveDir = Join-Path $manual 'recursive-dir'
    $recursiveNormal = Join-Path $manual 'recursive-normal'
    $recursiveJunction = Join-Path $recursiveDir 'junction'
    $recursiveReadonly = Join-Path $recursiveDir 'readonly.txt'
    New-Item -ItemType Directory -Path $manual -Force | Out-Null
    New-Item -ItemType Directory -Path $emptyDir -Force | Out-Null
    New-Item -ItemType Directory -Path $nonEmpty -Force | Out-Null
    New-Item -ItemType Directory -Path $hiddenDir -Force | Out-Null
    New-Item -ItemType Directory -Path $recursiveDir -Force | Out-Null
    New-Item -ItemType Directory -Path $recursiveNormal -Force | Out-Null
    Set-Content -Path (Join-Path $nonEmpty 'child.txt') -Value 'x' -NoNewline
    Set-Content -Path (Join-Path $recursiveNormal 'normal.txt') -Value 'x' -NoNewline
    Set-Content -Path $file -Value 'x' -NoNewline
    Set-Content -Path $hiddenFile -Value 'x' -NoNewline
    Set-Content -Path $systemFile -Value 'x' -NoNewline
    Set-Content -Path $recursiveReadonly -Value 'x' -NoNewline
    Set-Content -Path (Join-Path $recursiveDir 'child.txt') -Value 'x' -NoNewline
    New-Item -ItemType Directory -Path $target -Force | Out-Null
    Set-Content -Path (Join-Path $target 'data.txt') -Value 'x' -NoNewline
    $hiddenSet = $false
    $systemSet = $false
    try {
        [System.IO.File]::SetAttributes($hiddenFile, [System.IO.FileAttributes]::Hidden)
        $hiddenSet = $true
    } catch {
        Write-Skip '手動テスト用の隠し属性を設定できませんでした'
    }
    try {
        [System.IO.File]::SetAttributes($systemFile, [System.IO.FileAttributes]::System)
        $systemSet = $true
    } catch {
        Write-Skip '手動テスト用のシステム属性を設定できませんでした'
    }
    $linkResult = Invoke-Process -FilePath $env:ComSpec -Arguments @('/c', 'mklink', '/J', $junction, $target)
    $junctionCreated = ($linkResult.ExitCode -eq 0 -and (Test-Path $junction))
    if (-not $junctionCreated) {
        Write-Skip '手動テスト用のジャンクションを作成できませんでした'
    }
    $recursiveLinkResult = Invoke-Process -FilePath $env:ComSpec -Arguments @('/c', 'mklink', '/J', $recursiveJunction, $target)
    $recursiveJunctionCreated = ($recursiveLinkResult.ExitCode -eq 0 -and (Test-Path $recursiveJunction))
    if (-not $recursiveJunctionCreated) {
        Write-Skip '再帰削除テスト用のジャンクションを作成できませんでした'
    }
    $recursiveReadonlySet = $false
    try {
        [System.IO.File]::SetAttributes($recursiveReadonly, [System.IO.FileAttributes]::ReadOnly)
        $recursiveReadonlySet = $true
    } catch {
        Write-Skip '再帰削除テスト用の読み取り専用属性を設定できませんでした'
    }

    Write-Host ''
    Write-Host '次の手順で TUI の削除を確認します。' -ForegroundColor Cyan
    if ($script:IsHandleDeleteFs) {
        Write-Host '  - file.txt: d -> y'
        Write-Host '  - empty-dir: d -> yes と入力 -> Enter'
        Write-Host '  - nonempty-dir: d -> 削除されないことを確認 -> Esc'
        if ($hiddenSet) {
            Write-Host '  - .hidden-file.txt: d -> 「Hidden or system item.」を確認 -> y'
            Write-Host '  - .hidden-dir: d -> yes と入力 -> Enter'
        }
        if ($systemSet) {
            Write-Host '  - system-attr.txt: d -> 「Hidden or system item.」を確認 -> y'
        }
        if ($junctionCreated) {
            Write-Host '  - junction: d -> y'
        }
    } else {
        Write-Host '  - file.txt: d -> y -> 削除が拒否されることを確認 -> Esc'
        Write-Host '  - empty-dir: d -> yes と入力 -> Enter -> 結果を確認 (FileId により拒否される場合があります)'
        Write-Host '  - nonempty-dir: d -> 削除されないことを確認 -> Esc'
        if ($hiddenSet) {
            Write-Host '  - .hidden-file.txt: d -> y -> 削除が拒否されることを確認 -> Esc'
        }
        if ($systemSet) {
            Write-Host '  - system-attr.txt: d -> y -> 削除が拒否されることを確認 -> Esc'
        }
        Write-Host '  - NTFS 以外ではリンク / ジャンクションは作成しません'
    }
    Write-Host '  - q で終了'
    Write-Host ''
    Write-Host '  参考 (別のシェルで実行する場合): & "<package>\dskr.exe" "<manual>" --allow-delete --lang en'
    Write-Host ''
    [void](Read-Host '準備ができたら Enter を押すと dskr の TUI を起動します')

    $tuiExit = -1
    try {
        & $exe $manual '--allow-delete' '--lang' 'en'
        $tuiExit = $LASTEXITCODE
    } catch {
        Write-Fail ('TUI を起動できません: ' + $_.Exception.Message)
    }
    if ($tuiExit -eq 0) {
        Write-Pass 'TUI を正常終了'
    } else {
        Write-Fail ('TUI が正常終了しませんでした (exit ' + $tuiExit + ')')
    }

    if ($script:IsHandleDeleteFs) {
        if (-not (Test-Path $file)) { Write-Pass 'TUI: ファイルを削除' } else { Write-Fail 'TUI: file.txt が残っています' }
        if (-not (Test-Path $emptyDir)) { Write-Pass 'TUI: 空フォルダを削除' } else { Write-Fail 'TUI: empty-dir が残っています' }
        if ((Test-Path $nonEmpty) -and (Test-Path (Join-Path $nonEmpty 'child.txt'))) {
            Write-Pass 'TUI: 非空フォルダを拒否'
        } else {
            Write-Fail 'TUI: 非空フォルダが削除されました'
        }
        if ($hiddenSet) {
            if (-not (Test-Path $hiddenFile)) { Write-Pass 'TUI: 隠しファイルを削除' } else { Write-Fail 'TUI: .hidden-file.txt が残っています' }
            if (-not (Test-Path $hiddenDir)) { Write-Pass 'TUI: 隠しフォルダを削除' } else { Write-Fail 'TUI: .hidden-dir が残っています' }
        }
        if ($systemSet) {
            if (-not (Test-Path $systemFile)) { Write-Pass 'TUI: システム属性ファイルを削除' } else { Write-Fail 'TUI: system-attr.txt が残っています' }
        }
        if ($junctionCreated) {
            if (-not (Test-Path $junction)) { Write-Pass 'TUI: ジャンクションを削除' } else { Write-Fail 'TUI: junction が残っています' }
            if (Test-Path (Join-Path $target 'data.txt')) {
                Write-Pass 'TUI: リンク先を保持'
            } else {
                Write-Fail 'TUI: リンク先のデータが削除されました'
            }
        }
    } else {
        if (Test-Path $file) {
            Write-Pass 'TUI: 非 NTFS では通常ファイル削除を拒否'
        } else {
            Write-Fail 'TUI: 非 NTFS で file.txt が削除されました'
        }
        $emptyState = if (Test-Path $emptyDir) { '残存' } else { '削除' }
        Write-Info ('empty-dir: ' + $emptyState + ' (非 NTFS のため自動判定しません)')
        if ((Test-Path $nonEmpty) -and (Test-Path (Join-Path $nonEmpty 'child.txt'))) {
            Write-Pass 'TUI: 非空フォルダを拒否'
        } else {
            Write-Fail 'TUI: 非空フォルダが削除されました'
        }
        if ($hiddenSet) {
            if (Test-Path $hiddenFile) { Write-Pass 'TUI: 非 NTFS では隠しファイル削除を拒否' } else { Write-Fail 'TUI: 非 NTFS で .hidden-file.txt が削除されました' }
        }
        if ($systemSet) {
            if (Test-Path $systemFile) { Write-Pass 'TUI: 非 NTFS ではシステム属性ファイル削除を拒否' } else { Write-Fail 'TUI: 非 NTFS で system-attr.txt が削除されました' }
        }
        if ($junctionCreated) {
            if (-not (Test-Path $junction)) { Write-Pass 'TUI: ジャンクションを削除' } else { Write-Fail 'TUI: junction が残っています' }
            if (Test-Path (Join-Path $target 'data.txt')) {
                Write-Pass 'TUI: リンク先を保持'
            } else {
                Write-Fail 'TUI: リンク先のデータが削除されました'
            }
        }
    }

    Write-Host ''
    Write-Host '次に再帰削除を確認します。' -ForegroundColor Cyan
    Write-Host '  - recursive-normal: d -> delete と入力 -> Enter (通常の再帰削除)'
    Write-Host '  - recursive-dir: d -> delete と入力 -> Enter (読み取り専用の制限を確認)'
    Write-Host '  - 確認画面の Windows B 警告、部分削除、中止不可を確認'
    if (-not $script:IsHandleDeleteFs) {
        Write-Host '  - NTFS / ReFS 以外では reparse point はありませんが、Windows 共通の警告を確認'
        Write-Host '  - 読み取り専用ファイルが残り、部分削除のエラーになる場合があります (既知の制限)'
    }
    Write-Host '  - 削除後の再スキャンを確認'
    Write-Host '  - recursive-dir が消えたことを確認してから q で終了'
    Write-Host ''
    Write-Host '  参考 (別のシェルで実行する場合): & "<package>\dskr.exe" "<manual>" --allow-delete --allow-recursive-delete --lang en'
    Write-Host ''
    [void](Read-Host '準備ができたら Enter を押すと再帰削除用の TUI を起動します')

    $tuiExit = -1
    try {
        & $exe $manual '--allow-delete' '--allow-recursive-delete' '--lang' 'en'
        $tuiExit = $LASTEXITCODE
    } catch {
        Write-Fail ('再帰削除用 TUI を起動できません: ' + $_.Exception.Message)
    }
    if ($tuiExit -eq 0) {
        Write-Pass 'TUI: 再帰削除を正常終了'
    } else {
        Write-Fail ('TUI: 再帰削除が正常終了しませんでした (exit ' + $tuiExit + ')')
    }

    if (-not (Test-Path $recursiveNormal)) {
        Write-Pass 'TUI: 通常の非空フォルダを再帰削除'
    } else {
        Write-Fail 'TUI: recursive-normal が残っています (TUI が表示・操作されていない可能性)'
    }

    if (-not (Test-Path $recursiveDir)) {
        Write-Pass 'TUI: 非空フォルダを再帰削除'
    } else {
        $remaining = @()
        try {
            $remaining = @(Get-ChildItem -LiteralPath $recursiveDir -Force -ErrorAction Stop)
        } catch {
            Write-Info ('  recursive-dir の内容を取得できません: ' + $_.Exception.Message)
        }
        $hasReadonly = $false
        foreach ($item in $remaining) {
            if ($item.Name -eq 'readonly.txt' -and
                (($item.Attributes -band [System.IO.FileAttributes]::ReadOnly) -ne 0)) {
                $hasReadonly = $true
            }
        }
        if (-not ($script:IsNtfs -or $script:IsRefs) -and $hasReadonly) {
            # exFAT / FAT32 などの remove_dir_all は読み取り専用ファイルで失敗する。
            # 途中まで削除されている場合があるため、残存内容を表示する。
            Write-Skip 'TUI: 非 NTFS / ReFS では読み取り専用ファイルが原因で再帰削除が失敗 (既知の制限)'
            foreach ($item in $remaining) {
                Write-Info ('  残存: ' + $item.Name + ' [' + $item.Attributes + ']')
            }
        } else {
            Write-Fail 'TUI: recursive-dir が残っています'
            if ($remaining.Count -eq 0) {
                Write-Info '  recursive-dir は空です (ディレクトリ自体が残っています)'
            }
            foreach ($item in $remaining) {
                Write-Info ('  残存: ' + $item.Name + ' [' + $item.Attributes + ']')
            }
        }
    }
    if ($recursiveReadonlySet -and -not (Test-Path $recursiveReadonly)) {
        Write-Pass 'TUI: 読み取り専用ファイルを再帰削除'
    } elseif ($recursiveReadonlySet -and (Test-Path $recursiveReadonly)) {
        if ($script:IsNtfs -or $script:IsRefs) {
            Write-Info '  読み取り専用ファイル readonly.txt が残っています'
        } else {
            Write-Info '  読み取り専用ファイルは既知の制限として残存'
        }
    }
    if ($recursiveJunctionCreated) {
        if (Test-Path (Join-Path $target 'data.txt')) {
            Write-Pass 'TUI: 再帰削除でリンク先を保持'
        } else {
            Write-Fail 'TUI: 再帰削除でリンク先のデータが削除されました'
        }
    }
}

function Remove-PackageDirectory {
    if ($null -eq $script:PackageRoot) { return }
    if (-not (Test-Path -LiteralPath $script:PackageRoot)) { return }
    try {
        Remove-Item -LiteralPath $script:PackageRoot -Recurse -Force -ErrorAction Stop
    } catch { }
}

function Remove-TempDirectory {
    if ($null -eq $script:TempRoot) { return }
    if (-not (Test-Path -LiteralPath $script:TempRoot)) { return }

    # ジャンクションはリンクだけを外してから一時ディレクトリを消す。
    $junction = Join-Path $script:TempRoot 'tree\junction'
    $manualJunction = Join-Path $script:TempRoot 'manual\junction'
    $manualRecursiveJunction = Join-Path $script:TempRoot 'manual\recursive-dir\junction'
    foreach ($link in @($junction, $manualJunction, $manualRecursiveJunction)) {
        if (Test-Path -LiteralPath $link) {
            try {
                [void](Invoke-Process -FilePath $env:ComSpec -Arguments @('/c', 'rmdir', $link))
            } catch { }
        }
    }
    $manualRecursiveReadonly = Join-Path $script:TempRoot 'manual\recursive-dir\readonly.txt'
    if (Test-Path -LiteralPath $manualRecursiveReadonly) {
        try {
            [System.IO.File]::SetAttributes($manualRecursiveReadonly, [System.IO.FileAttributes]::Normal)
        } catch { }
    }

    try {
        $extended = '\\?\' + $script:TempRoot
        [System.IO.Directory]::Delete($extended, $true)
    } catch {
        try {
            Remove-Item -LiteralPath $script:TempRoot -Recurse -Force -ErrorAction SilentlyContinue
        } catch { }
    }
}

$exitCode = 0
try {
    Initialize-Harness
    Test-Environment
    [void](Invoke-CargoTests)
    Invoke-BuildPackage
    if ($null -ne $script:ZipPath) {
        Expand-Package
        Test-Locale
        Test-Functional
        Test-ManualDeletion
    } else {
        Write-Skip 'パッケージ以降のテスト (zip がないため)'
    }
} catch {
    Write-Fail ('予期しないエラー: ' + $_.Exception.Message)
    if (-not [string]::IsNullOrEmpty($_.ScriptStackTrace)) {
        Write-Info $_.ScriptStackTrace
    }
} finally {
    Write-Step '結果'
    $summary = ("PASS: {0}  FAIL: {1}  SKIP: {2}" -f $script:PassCount, $script:FailCount, $script:SkipCount)
    Write-Host $summary
    Write-LogLine $summary
    if ($script:FailCount -gt 0) { $exitCode = 1 }
    if (-not [string]::IsNullOrEmpty($script:LogPath)) {
        $leaf = Split-Path -Leaf $script:LogPath
        if ($script:LogIsDefault) {
            Write-Host ('ログ: %TEMP%\dskr-harness\' + $leaf)
        } else {
            Write-Host ('ログ: ' + $leaf + ' (指定した出力先)')
        }
    }
    Remove-PackageDirectory
    if (-not $KeepTemp) {
        Remove-TempDirectory
    } elseif ($null -ne $script:TempRoot) {
        if ($script:TestRootProvided) {
            Write-Host ('一時ディレクトリ: ' + (Split-Path -Leaf $script:TempRoot) + ' (TestRoot 配下)')
        } else {
            Write-Host ('一時ディレクトリ: ' + (Split-Path -Leaf $script:TempRoot) + ' (%TEMP% 配下)')
        }
    }
}
exit $exitCode
