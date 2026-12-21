# dskr 開発ガイド

dskr のビルド、テスト、パッケージ作成、リリース手順をまとめます。利用者向けの
使い方は [README.ja.md](README.ja.md) と [USAGE.ja.md](USAGE.ja.md)、サイズの
数え方と JSON / CSV の契約は [ACCURACY.ja.md](ACCURACY.ja.md)、性能の参考値は
[BENCHMARKS.ja.md](BENCHMARKS.ja.md) を参照してください。

> English: [DEVELOPMENT.md](DEVELOPMENT.md)

- 対象バージョン: 0.7.10
- ビルド環境: Windows 10/11 (64bit)、macOS、Linux
- MSRV: 1.85

## 1. ビルドとテスト

```sh
cargo build --release
# ./target/release/dskr
```

配布用のバイナリを作るときは、ビルド環境のローカルパスが混入しないよう
`--remap-path-prefix` を付けます。Windows / Linux / macOS のパッケージ
ビルドスクリプトは自動で設定します。

```sh
RUSTFLAGS="--remap-path-prefix=$HOME=/build --remap-path-prefix=$PWD=/src" cargo build --release
```

テストと静的チェック:

```sh
cargo test            # 単体 + 統合テスト
cargo clippy --all-targets -- -D warnings
cargo fmt --all -- --check
cargo check --target x86_64-pc-windows-gnu   # Windows クロスコンパイル確認
cargo check --target aarch64-apple-darwin    # macOS クロスコンパイル確認
```

MSRV は 1.85 です。CI では Rust 1.85 で
`cargo check --locked --all-targets` も実行します。

### 計測用 probe

走査エンジンの内訳を測るための `probe` feature があります。通常ビルドには
含まれず、`DSKR_PROBE=1` を付けたときだけ走査の最後に 1 行のサマリを
stderr へ出します。

```sh
cargo build --release --features probe
DSKR_PROBE=1 ./target/release/dskr --no-tui --format report <root>
```

出力には wall、ノード数、Tree ロックの回数・平均・最大待ち、batch 最大長、
pending 最大値、メタデータ取得回数、`aggregate()` の時間、Worker 別の
処理件数が含まれます。

## 2. ソース構成

```
src/
├── main.rs          # エントリ、CLI と TUI/ヘッドレスの振り分け
├── lib.rs           # 統合テスト用の公開モジュール
├── cli.rs           # clap による引数定義
├── delete.rs        # 削除前の検証。delete/capability.rs に能力モデル
├── path.rs          # パス種別判定 (UNC)、glob、表示短縮
├── format.rs        # サイズ単位 (IEC/SI・自動/固定)・件数の表記
├── sort.rs          # ソート種類/方向の共通ロジック
├── timefmt.rs       # 更新日時のローカル時刻表示
├── l10n.rs          # 英語 / 日本語のメッセージカタログ
├── locale.rs        # 表示言語の解決
├── protected.rs     # 削除時の保護パス判定
├── recursive_delete.rs # 再帰削除の事前判定と remove_dir_all
├── startup.rs       # 起動時のエラー・警告
├── oserror.rs       # OS エラーの reason code
├── scan/
│   ├── engine.rs    # 並列走査、負荷制御 (一時停止/レート制限/優先度)
│   ├── node.rs      # アリーナ型ツリーと集計
│   ├── platform.rs  # 割当サイズ、ハードリンク判定、優先度適用 (OS別)
│   ├── network_probe.rs # Windows の読み取り専用ネットワークプローブ (Phase 3)
│   └── dir_reader.rs # Linux の getdents64 / Windows のネイティブディレクトリ読み取り
├── app.rs           # TUI 状態
├── ui.rs            # TUI 描画(列ヘッダー/フッター/ヘルプ)
├── output/          # report / tree / flat / Markdown / HTML
└── report.rs        # JSON/CSV エクスポート
```

## 3. Windows 実機でのビルド

Windows 10/11 (64bit) にプロジェクトフォルダをコピーし、次を用意します。

1. **Rust (MSVC ツールチェーン)** — <https://rustup.rs> または `winget install Rustlang.Rustup`
2. **Visual Studio Build Tools 2022** の「C++ によるデスクトップ開発」

そのうえで、フォルダ直下の `build-windows.cmd` をダブルクリックするか、PowerShell から実行します。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\build-windows.ps1 -Test -Zip
```

| オプション | 意味 |
|---|---|
| `-Test` | ビルド前に `cargo test --release` を実行 |
| `-Zip` | `dskr.exe` + README + USAGE + ACCURACY + LICENSE + Rust ライセンス + ハッシュを同梱した zip を `dist\` に作成 |
| `-Clean` | 事前に `cargo clean` |
| `-NoSmoke` | 生成した exe の起動確認を省略 |
| `-Offline` | `vendor/` を使ったオフラインビルド |
| `-OutDir <path>` | 出力先 (既定: `dist`) |
| `-Configuration Debug` | デバッグビルド |

出力:

```
dist\dskr.exe
dist\dskr-<version>-windows-x86_64.exe
dist\dskr-<version>-windows-x86_64.zip          (-Zip 指定時)
dist\dskr-<version>-windows-x86_64.zip.sha256   (-Zip 指定時)
```

zip の中身 (バージョン付きフォルダに同梱):

```text
dskr-<version>-windows-x86_64\
├── dskr.exe
├── README.md
├── README.ja.md
├── USAGE.md
├── USAGE.ja.md
├── ACCURACY.md
├── ACCURACY.ja.md
├── LICENSE
├── LICENSE-RUST-MIT
├── LICENSE-RUST-APACHE
├── THIRD-PARTY-LICENSES.md
└── SHA256SUMS.txt
```

`THIRD-PARTY-LICENSES.md` には依存クレートのライセンスと著作権表示を記載しています
(`scripts/gen-licenses.sh` で生成。依存を更新したら再実行してコミットしてください)。
Linux の静的 musl パッケージには musl libc と Rust 標準ライブラリのライセンス通知
(`LICENSE-MUSL`、`LICENSE-RUST-MIT`、`LICENSE-RUST-APACHE`) を同梱します。
macOS と Windows のパッケージには Rust 標準ライブラリのライセンス通知を同梱します。

`SHA256SUMS.txt` は `dskr.exe` のハッシュを `sha256sum` 互換の形式で記録します。
`-Configuration Debug` では zip 名に `-debug` が付き、中の実行ファイルは `dskr-debug.exe` になります。

> パッケージには英語版 (`README.md`、`USAGE.md`、`ACCURACY.md`) と
> 日本語版 (`README.ja.md`、`USAGE.ja.md`、`ACCURACY.ja.md`) の文書を同梱します。
> 開発者向け文書は同梱しません。

## 4. Linux でのパッケージビルド

Linux 向けは静的 musl バイナリを 1 回ビルドし、tar.gz / .deb / .rpm を作成します。
ダウンロード配布用で、ディストリビューションの公式リポジトリ向けではありません。

```sh
rustup target add x86_64-unknown-linux-musl
sudo apt-get install -y musl-tools rpm cpio
bash scripts/build-linux.sh --all
```

| オプション | 意味 |
|---|---|
| `--tar` | tar.gz と `.sha256` を作成（指定なしの既定） |
| `--deb` | `.deb` と `.sha256` を作成 |
| `--rpm` | `.rpm` と `.sha256` を作成 |
| `--all` | tar.gz / .deb / .rpm をすべて作成 |
| `--test` | ビルド前にホストで `cargo test --release` |
| `--clean` | 事前に `cargo clean` |
| `--no-smoke` | 起動確認を省略 |
| `--out-dir <path>` | 出力先（既定: `dist`） |
| `--target <triple>` | ターゲット（既定: `x86_64-unknown-linux-musl`） |

出力:

```text
dist/dskr-<version>-linux-x86_64.tar.gz
dist/dskr-<version>-linux-x86_64.tar.gz.sha256
dist/dskr_<version>-1_amd64.deb
dist/dskr_<version>-1_amd64.deb.sha256
dist/dskr-<version>-1.x86_64.rpm
dist/dskr-<version>-1.x86_64.rpm.sha256
```

tar.gz の中身:

```text
dskr-<version>-linux-x86_64/
├── dskr
├── README.md
├── README.ja.md
├── USAGE.md
├── USAGE.ja.md
├── ACCURACY.md
├── ACCURACY.ja.md
├── LICENSE
├── LICENSE-MUSL
├── LICENSE-RUST-MIT
├── LICENSE-RUST-APACHE
├── THIRD-PARTY-LICENSES.md
└── SHA256SUMS.txt
```

.deb は `/usr/bin/dskr` と `/usr/share/doc/dskr/`、.rpm は `/usr/bin/dskr`、
`/usr/share/doc/dskr/`、`/usr/share/licenses/dskr/` に配置します。

```sh
sudo apt install ./dskr_0.7.10-1_amd64.deb
sudo dnf install ./dskr-0.7.10-1.x86_64.rpm
```

静的 musl のため glibc のバージョンに依存しません。musl libc と Rust 標準
ライブラリのライセンス通知を同梱しています。パッケージは未署名なので、
添付の SHA-256 を確認してから導入してください。

Linux パッケージの検証:

```sh
bash scripts/verify-linux-packages.sh dist
```

## 5. macOS でのパッケージビルド

macOS では Apple Silicon と Intel を 1 つにまとめた universal2 の tar.gz を
作成します。Xcode Command Line Tools が必要です。ダウンロード配布用で、
App Store / 公証 (notarization) は行いません。

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
bash scripts/build-macos.sh --universal
```

| オプション | 意味 |
|---|---|
| `--universal` | aarch64 + x86_64 の universal2（既定） |
| `--arch aarch64\|x86_64` | 単一アーキテクチャ |
| `--test` | ビルド前に macOS 上で `cargo test --release` |
| `--clean` | 事前に `cargo clean` |
| `--no-smoke` | 起動確認を省略 |
| `--out-dir <path>` | 出力先（既定: `dist`） |

出力:

```text
dist/dskr-<version>-macos-universal2.tar.gz
dist/dskr-<version>-macos-universal2.tar.gz.sha256
```

tar.gz の中身:

```text
dskr-<version>-macos-universal2/
├── dskr
├── README.md
├── README.ja.md
├── USAGE.md
├── USAGE.ja.md
├── ACCURACY.md
├── ACCURACY.ja.md
├── LICENSE
├── LICENSE-RUST-MIT
├── LICENSE-RUST-APACHE
├── THIRD-PARTY-LICENSES.md
└── SHA256SUMS.txt
```

`MACOSX_DEPLOYMENT_TARGET` の既定は `11.0` です。`lipo` で universal2 を作成し、
ad-hoc 署名を付け直します。これは Apple Silicon で実行するためのもので、
Gatekeeper の公証ではありません。

ブラウザからダウンロードした場合、quarantine 属性で起動を止められることがあります。

```sh
xattr -d com.apple.quarantine ./dskr
./dskr --version
```

macOS パッケージの検証:

```sh
bash scripts/verify-macos-packages.sh dist
```

## 6. GitHub Releases での配布

`vX.Y.Z` のようなタグを push すると、GitHub Actions が Linux の tar.gz / .deb / .rpm、
macOS の universal2 tar.gz、Windows の zip を作成し、**すべて成功した場合だけ**
GitHub Releases に公開します (ワークフロー: `.github/workflows/release.yml`)。

```sh
git push origin main
git tag vX.Y.Z        # Cargo.toml の version と一致させること
git push origin vX.Y.Z
```

出力される成果物:

```text
dskr-<version>-linux-x86_64.tar.gz
dskr-<version>-linux-x86_64.tar.gz.sha256
dskr_<version>-1_amd64.deb
dskr_<version>-1_amd64.deb.sha256
dskr-<version>-1.x86_64.rpm
dskr-<version>-1.x86_64.rpm.sha256
dskr-<version>-macos-universal2.tar.gz
dskr-<version>-macos-universal2.tar.gz.sha256
dskr-<version>-windows-x86_64.zip
dskr-<version>-windows-x86_64.zip.sha256
```

タグ名と `Cargo.toml` の `version` が一致しない場合は失敗します。
再実行時は既存 Release に成果物を追加し直します。

Linux のビルドスクリプトはビルド後に `dskr --version` と
`dskr . --no-tui --max-depth 1 --top 5` で起動確認を行います。
macOS のビルドスクリプトは universal2 の `lipo -archs` と起動確認を行います。
Windows のスクリプトは `dskr . --no-tui --max-depth 1 --top 5` で起動確認を行い、
SHA-256 とサイズを表示します。

### リリースノート

`.github/RELEASE_NOTES_TEMPLATE.md` の構成に従います。見出しは
「対象環境 → 改善 → 安全性・対応範囲 → 検証」の順とし、先頭の「対象環境」は
省略しません。

- `CHANGELOG.md` とコミット履歴から内容を作る
- 本文は日本語とし、末尾に英語サマリ (安全情報を含む) を置く
- Windows のハンドルベース削除に触れる場合は、Windows 11 / ローカル NTFS 限定で
  あること、Windows 全般ではないこと、対象外の環境を明記する
- 未検証事項は「未検証」と書き、PASS 扱いにしない
- タグ push 後に Release ワークフローが作成したリリースへ反映する

```sh
gh release edit vX.Y.Z \
  --title "dskr vX.Y.Z" \
  --notes-file release-notes.md
```

## 7. 実機での検証

検証結果は環境ごとに [docs/verification/](docs/verification/README.ja.md) へ
記録します。書式・サニタイズ方針・追記手順は全環境で共通です。ログと生出力は
リポジトリに置きません。

### 共有ブロックのベンチマーク (Btrfs)

`scripts/bench-shared-blocks.sh` で Btrfs の共有ブロックテストと交互計測を
まとめて実行できます。2 GiB の single-device Btrfs loop image を mount するか、
`DSKR_BENCH_DIR` / `--existing-mount` を使います。新規 loop image には
`btrfs-progs`、`mount`、sudo が必要で、テストと計測は `SUDO_USER` で実行します。
`--smoke` は CI 用、`--ext4-only` は root なしで非 Btrfs 参考計測だけを行います。
参照結果は BENCHMARKS.md / .ja に記録し、ログと生 TSV はリポジトリ外に置きます。

### Windows

Windows 11 / ローカル NTFS またはローカル ReFS では `scripts\test-windows.ps1` を実行してください。
リリーステスト、zip の作成、同梱物（日英両方）とハッシュ、Windows の OS Locale
（既定英語 / `--lang ja`）、JSON / CSV、長いパス、ジャンクション、UNC パスを
検証し、PASS / FAIL / SKIP を集計します。`-Manual` を付けると、ハーネスが
dskr の TUI を起動し、通常削除と再帰削除（ファイル、空フォルダ、非空フォルダの
拒否、隠しファイル / フォルダ、SYSTEM 属性ファイル、ジャンクション、リンク先の
保持、非空フォルダの再帰削除、読み取り専用ファイル）も手動で確認できます。ログは `%TEMP%\dskr-harness` に出力し、リポジトリ内には残しません。
`-UncTestPath \\server\share` を指定すると、UNC のスモークテストに明示した SMB 共有を使えます。指定した共有にアクセスできない場合は SKIP ではなく FAIL になります。

#### 非 NTFS ファイルシステム (VHDX)

Windows で NTFS 以外を検証するには、VHDX を接続してフォーマットするのが
追加ドライバなしで再現性の高い方法です。Windows からはローカルの固定
ディスクとして見えるため、exFAT / FAT32 の経路を通常の Windows API で
検証できます。Hyper-V や `New-VHD` は不要で、`diskpart` と Storage
モジュールがあれば足ります。作成・接続・フォーマット・切断には
管理者権限が必要です。

クイックスタート (PowerShell):

```powershell
# 自動テスト (管理者 PowerShell)
.\test-windows-fs.ps1 -FileSystems NTFS,exFAT,FAT32 -Force

# 手動 TUI 込み (通常ユーザー PowerShell。Setup / Teardown は UAC)
.\test-windows-fs.ps1 -FileSystems exFAT,FAT32 -Manual -Force
```

実行ポリシーでローカルスクリプトがブロックされる場合:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\test-windows-fs.ps1 `
  -FileSystems exFAT,FAT32 -Manual -Force
```

`test-windows-fs.ps1`（Command Prompt では `test-windows-fs.cmd`）は
`scripts\test-windows-filesystems.ps1` のラッパーです。オーケストレーターは
パッケージを 1 回ビルドし、プロファイル
ごとに VHDX を作成し、VHD 上の `tests\windows_fs.rs` と
`scripts\test-windows.ps1` を `-TestRoot` / `-ExpectedFileSystem` 付きで
実行して、後片付けします。

`-Manual` は**通常ユーザーのシェル**から実行してください。オーケストレーター
は Setup と Teardown だけを UAC で昇格し、ハーネスと TUI は通常ユーザーの
まま実行します。管理者シェルから `-Manual` を実行すると、再帰削除が
ハード拒否されるためエラーになります。

`-KeepAttached` を付けると後片付けを省略します。`-Manual` を付けない場合は
管理者シェルから実行してください。ReFS もスクリプトに含まれますが、
エディションによっては ReFS ボリュームを作成できず、理由付きで SKIP に
なります。既存のローカル ReFS ボリュームを `-TestRoot` と
`-ExpectedFileSystem ReFS` で指定して検証することもできます。
`tests/windows_fs.rs` は削除テストの前に、実際のファイルシステム名が
`DSKR_TEST_FS` と一致することを確認します。

トラブルシュート用に、個別に実行する手順も残しています。

```powershell
# 管理者シェル
powershell -File scripts\vhd-filesystem.ps1 -Action Setup -FileSystem exFAT -Force

# 通常ユーザーシェル
powershell -File scripts\test-windows.ps1 `
  -TestRoot X:\dskr-test -ExpectedFileSystem exFAT -SkipBuild -Manual

# 管理者シェル
powershell -File scripts\vhd-filesystem.ps1 -Action Teardown -FileSystem exFAT -Force
```

VHDX と状態ファイルは `%ProgramData%\dskr-vhd`、ログは
`%TEMP%\dskr-harness` に置き、リポジトリ内には書きません。Setup は接続した
VHDX のディスクオブジェクトから得たパーティションだけをフォーマットし、
システム / ブートディスクを拒否します。ドライブレター指定でフォーマット
することはありません。DiskPart のスクリプトを ASCII で書くため、VHDX の
パスは ASCII 文字に限定します。

`Mount-DiskImage` は VHDX ファイルの ACL をマウントしたボリュームに
引き継ぎます。VHDX は管理者シェルで作成するため、Setup は接続前に
一時 VHDX ファイルへ `Authenticated Users` の変更権限を付与します。
これは使い捨てのテスト VHDX に限った設定で、通常ユーザーでの TUI 確認を
可能にするためのものです。

非 NTFS の検証項目:

- Unicode ファイル名と長いパス
- 隠し / SYSTEM 属性と `--exclude-hidden`
- クラスタ丸めに対する割当サイズ。
  `Get-Volume.AllocationUnitSize` を使い、exFAT / FAT32 ではスパースも
  圧縮もないため、1 バイトファイルが 1 クラスタを占めることを確認する
- ローカル NTFS / ReFS / exFAT / FAT32 の通常ファイル・空ディレクトリ削除が
  成功すること (親 ID 照合、読み取り専用属性を変更しない拒否を含む)。リンク削除は
  ローカル NTFS / ReFS で成功し、ReFS ではリンク先が保持されること
  (exFAT / FAT32 はリンク非対応)。ローカル ReFS は 128-bit `FILE_ID_INFO`、
  exFAT / FAT32 は取得源付き 64-bit file index を使うこと
- `std::fs::remove_dir_all` による再帰削除
- FileId が取得できる場合は安定していること。取得できない場合は安全側で削除を拒否する
- 共有ブロック集計: ローカル ReFS で block clone したファイルが 1 回だけ計上され、
  部分書き換えで変更クラスタだけが private になり、スパースの穴が無視され、
  resident の小さいファイルは baseline に戻り、ハードリンクが 1 回だけ計上されること。
  CLI の `--metric shared-once` JSON が exact であること。ローカル NTFS は baseline、
  exFAT / FAT32 は非共有の exact 値、Windows のネットワークパスは FSCTL を
  呼び出さないこと

`tests/windows_fs.rs` はオーケストレーターが各プロファイルで自動実行します。
単独でデバッグする場合は、VHDX を接続したまま `DSKR_TEST_ROOT` と
`DSKR_TEST_FS` を設定して実行できます。

```powershell
$env:DSKR_TEST_ROOT = "X:\dskr-test"
$env:DSKR_TEST_FS = "exFAT"
cargo test --release --test windows_fs -- --nocapture
```

検証状況: Windows 11 の VHDX 上で NTFS / exFAT / FAT32 を検証済みです。
ローカル ReFS は、接続済みのローカル ReFS ボリュームを
`DSKR_TEST_ROOT` / `DSKR_TEST_FS=ReFS` で指定して Windows 11 で検証済みです。
詳細は [Windows の記録](docs/verification/windows.md) を参照し、生ログは
リポジトリ外で管理してください。

読み取り専用ボリュームでの拒否は、管理者 PowerShell から
`scripts\test-windows-readonly-volume.ps1 -FileSystem NTFS|exFAT|FAT32` で検証
できます。使い捨て VHDX を作成し、通常ファイル / 空ディレクトリ / ジャンクションの
フィクスチャを配置して `Set-Partition -IsReadOnly $true` で読み取り専用に切り替え、
`tests\windows_readonly.rs` を実行します。終了時は必ず属性を解除して VHDX を
Teardown します。`Format-Volume` が ReFS を拒否するエディションでは ReFS は
新規作成できません。

制限: VHDX は固定ディスクであり、リムーバブル媒体ではありません。
USB / SD カード特有の挙動 (サプライズリムーバル、書き込みキャッシュ、
ダーティビット、`chkdsk`) は再現できません。最終的なリムーバブル媒体の
確認は物理 USB / SD カードで行ってください。VHDX ハーネスはローカル専用で、
CI には含めていません。

### macOS

macOS では `scripts/test-macos.sh` を実行してください。リリーステスト、
universal2 パッケージの作成、同梱物とハッシュ、`--lang` / `DSKR_LANG` /
`LC_ALL=C`、JSON / CSV、`UF_HIDDEN` の既定包含と `--exclude-hidden`、
シンボリックリンクの扱いを検証し、PASS / FAIL / SKIP を集計します。`--manual`
を付けると、TUI の削除（ファイル、空フォルダ、非空フォルダ、隠しファイル /
フォルダ、シンボリックリンク、リンク先の保持）も手動で確認できます。ログは
`$TMPDIR/dskr-harness` に出力し、リポジトリ内には残しません。CI では macOS
パッケージジョブが `--skip-build --skip-tests` で実行します。

## 8. オフラインビルド

オフライン環境では、ネットワークのある環境で先に `cargo vendor vendor` を実行し、
`.cargo\config.toml` に以下を追加してからフォルダごとコピーしてください。

```toml
[source.crates-io]
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "vendor"
```

## 9. 実機での手動確認

実機では、UNC (`\\server\share`) の走査、長いパス (>260 文字)、ジャンクション、
OneDrive プレースホルダ、NTFS 圧縮 / スパース / ハードリンク、ファイルロック中、
読み取り専用属性・ACL、Windows Terminal での Ctrl+C / `q` 後の端末復元を確認して
ください。配布時はコード署名 (SmartScreen 警告の低減) も検討してください。

### TUI スクリーンショット

`docs/*.png` はヘッドレス X で実際の TUI を撮影したものです。
`scripts/screenshot.sh` が固定のフィクスチャを作り、Xvfb / xterm / xdotool /
ImageMagick で操作と撮影を行います。

```sh
scripts/screenshot.sh --all                    # すべて撮り直す
scripts/screenshot.sh --only main --only delete
```

| ファイル | 掲載先 | 状態 |
|---|---|---|
| `docs/tui.png` | README | メイン画面 |
| `docs/tui-filter.png` | USAGE §4 | 名前フィルタ適用中 |
| `docs/tui-export.png` | USAGE §4 | 保存設定 (`e`) |
| `docs/tui-errors.png` | USAGE §4 | エラー一覧 (`E`) |
| `docs/tui-delete.png` | USAGE §4 | 削除確認 (`--allow-delete`) |

スクリプトは `Xvfb` / `xterm` / `xdotool` / ImageMagick を必要とします。
フィクスチャは `/tmp/dskr-demo` に作成し (`--fixture` で変更可)、スクリプトが
作ったものでないディレクトリは置き換えません。エラー一覧の撮影には権限不足の
フォルダが必要なため、root ではなく通常ユーザーで実行してください。

個人パス・ユーザー名・マシン名を写さないでください。フィクスチャは汎用名と
固定の更新日時を使い、保存設定の画像はフィクスチャ内で起動して保存先が
`/tmp/dskr-demo` 配下になるようにしています。画像はパッケージには同梱せず、
README / USAGE からは絶対 URL で参照して GitHub 上で表示します。バージョンを
上げたときは、ヘッダーの表示を合わせるために撮り直してください。

## 10. 通信コードがないことの検証

通信コードが存在しないことは次のように検証できます。

```sh
# ネットワーク関連システムコールの実測 (AF_INET の socket/connect が 0 件であること)
strace -f -e trace=%network ./target/release/dskr /path --no-tui
# 動的インポートシンボルに通信 API がないこと
# (socketpair/sendmsg/recvmsg は crossterm の自己パイプ用)
objdump -T target/release/dskr | grep -E '(^|[[:space:]])(connect|getaddrinfo|sendto|bind|listen|accept|socket)$'
```

## 11. CI

CI (GitHub Actions) は Linux / macOS / Windows のマトリクスでテストし、
MSRV 1.85 のジョブも実行します。Linux の tar.gz / .deb / .rpm、macOS の
universal2、Windows の zip も CI で作成・検証します。Windows ランナーでは
`\\localhost\C$` を使った UNC スモークテストを任意ジョブとして実行し、
存在しない共有のエラーハンドリングは必須ジョブとして検証します。また、
ネットワーク対応クレートやネットワーク syscall がないこと、
`remove_dir_all` を許可するのは `src/recursive_delete.rs` だけであることも
検査します。Linux のテストジョブでは tmpfs / bind mount、読み取り専用の
tmpfs と bind mount、loop デバイスとイメージファイル上の ntfs-3g も
用意します。ntfs-3g のフィクスチャは `/dev/fuse` がない場合は省略します。
Linux のジョブでは、musl ターゲットの依存グラフ、MSRV 1.85 の musl
チェック、静的 musl バイナリの network client symbol 検査も行います
(musl libc 由来の `sendto` / `recvfrom` は除外)。

Draft PR では CI ジョブを実行せず、Ready の PR を作成したとき・Ready な PR に
push したとき・Draft を Ready for review に変更したときにフルマトリクスを
実行します。macOS のジョブは GitHub ホストの arm64 ランナーが容量制限で
待機・キャンセルされるため、Intel ランナー (`macos-26-intel`) を使います。
macOS パッケージでは引き続き universal2 (arm64 + x86_64) をビルド・検証します。

## 関連ドキュメント

- [README.ja.md](README.ja.md): 概要とクイックスタート
- [USAGE.ja.md](USAGE.ja.md): 詳細な使い方とオプション
- [ACCURACY.ja.md](ACCURACY.ja.md): 集計仕様と JSON / CSV スキーマ
- [BENCHMARKS.ja.md](BENCHMARKS.ja.md): 性能の参考値
- [AGENTS.md](AGENTS.md): コントリビューターとエージェント向けのリポジトリ規約
- [docs/recursive-delete.md](docs/recursive-delete.md): 再帰削除の安全設計
  (0.7.0 / R1)
- [docs/network-delete-design.md](docs/network-delete-design.md): ネットワーク
  削除の脅威モデルと Phase 0 の保証条件
- [CHANGELOG.md](CHANGELOG.md): 変更履歴
