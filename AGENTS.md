# AGENTS.md

`dskr` は TUI とヘッドレス出力を備えた単一バイナリの Rust 製ディスク使用量
エクスプローラ (Windows/macOS/Linux)。リポジトリ名・クレート名・
バイナリ名は `dskr`。

## コマンド

```sh
cargo build --release                                  # target/release/dskr
cargo test                                             # 単体 + 統合テスト
cargo test --lib                                       # 単体テストのみ
cargo test --test scan                                 # テストファイル単位
cargo test --test cli_output units_and_sort_can_be_selected   # テスト1件
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
```

CI は `fmt` → `clippy` を実行し (どちらも失敗でブロック)、Ubuntu / macOS /
Windows でテストする。Linux / macOS / Windows のパッケージ生成と検証も
CI で実行する。DEVELOPMENT にある `cargo check --target ...` は CI では
実行されない。

作業中は PR を Draft で開き、ローカル検証が整ってから Ready for review に
する (Draft 中は CI ジョブを実行しない)。macOS の CI とパッケージ生成は
Intel ランナー (`macos-26-intel`) を使い、arm64 ランナーの割り当て待ちを
避ける。universal2 パッケージ生成で arm64 向けビルドも検証する。

Windows 向けパッケージング: `scripts/build-windows.ps1` (`build-windows.cmd`
はラッパー)。`cargo build --locked` を使うため、`Cargo.lock` は最新の状態で
コミットされている必要がある。出力先 `dist/` は `target/` と同様に gitignore
対象。Windows 実機の検証は `scripts/test-windows.ps1` を使う。`-Manual` を
付けると通常削除と再帰削除の手動確認（ファイル、空フォルダ、非空フォルダの
拒否、隠し / システム属性、ジャンクション、リンク先の保持、非空フォルダの
再帰削除、読み取り専用ファイル）も行う。

Linux 向けパッケージング: `scripts/build-linux.sh --all` で静的 musl の
tar.gz / .deb / .rpm を作る。`rustup target add x86_64-unknown-linux-musl` と
`musl-tools` / `rpm` / `cpio` が必要。検証は
`scripts/verify-linux-packages.sh dist`。ダウンロード配布用で、公式
ディストリビューションリポジトリ向けではない。

macOS 向けパッケージング: `scripts/build-macos.sh --universal` で
aarch64 + x86_64 の universal2 tar.gz を作る。Xcode Command Line Tools と
`rustup target add aarch64-apple-darwin x86_64-apple-darwin` が必要。
検証は `scripts/verify-macos-packages.sh dist`。署名・公証は行わない。

## 開発環境

Linux / macOS / Windows の差異は CI で検証する。ローカルで複数の環境を使う
場合は、環境ごとにクローンを分けて Git で同期し、`target/`、`dist/`、
`vendor/` を共有しない。どちらか一方の OS の PASS をもう一方の証拠にせず、
最終ゲートは CI とする。`core.autocrlf=false` を維持し、作業ツリーは LF に
保つ。

実装（コード・テスト・スクリプト・ドキュメントの実質変更）ごとに、完了前に
**2 回の自己レビュー**を行う。1 回目で問題を洗い出して修正し、2 回目で修正内容
と影響範囲を再確認してから報告する。

## 守るべき制約

- **ネットワークコードとネットワーク系クレートを追加しない。** CI は
  `cargo tree` を `reqwest|hyper|ureq|curl|tokio|tonic|...` で、`objdump -T`
  を `connect|socket|getaddrinfo|...` で検査する。非同期ランタイムや HTTP
  クライアントを追加しないこと。
- **CLI オプションはテストで文書化が強制される。** `Cli` の long オプションが
  `USAGE.md` / `USAGE.ja.md` にないと `tests/docs.rs` が失敗する。
  `src/cli.rs` のテストと `tests/cli_output.rs::help_is_os_specific` は
  OS 別ヘルプの内容も検証する。オプションを追加・変更したら両方の USAGE と
  該当する `cfg_attr` のヘルプを更新する。
- **利用者向け文字列は日本語を正本とし、英語版を併設する。** 実行時文言は
  `src/l10n.rs` で en/ja を切り替える。コメントは日本語。README / USAGE /
  ACCURACY / DEVELOPMENT / BENCHMARKS は英語を既定名 (`README.md` 等)、
  日本語を `README.ja.md` 等として両方を維持し、相互リンクを更新する。
- **README は入口として簡潔に保つ。** 目安 180〜220 行。詳細な使い方は
  USAGE、計測仕様と JSON / CSV スキーマは ACCURACY、ビルド・リリース・CI は
  DEVELOPMENT、性能測定は BENCHMARKS に置く。DEVELOPMENT / BENCHMARKS は
  パッケージに同梱せず、README / USAGE からは GitHub の絶対 URL (`main`) で
  参照する。
- **パッケージ同梱文書:** Linux / macOS / Windows のパッケージには
  README / USAGE / ACCURACY の日英6文書のみを同梱する。開発者向け文書を
  同梱リストへ追加しない。
- **既定の表示言語は英語。** `DEFAULT_LOCALE = En`。`--lang ja`、`DSKR_LANG`、
  `LC_ALL` / `LC_MESSAGES` / `LANG`、macOS / Windows の OS Locale の順で
  日本語を選択できる。既定を変える場合は `src/locale.rs` とテストを更新する。
- **実機ログと個人情報をコミットしない。** 実機テストのログ・トランスクリプトには
  ユーザー名・PC 名・絶対パスが含まれる。各 OS のローカルログとベンチマーク生出力は
  リポジトリ外 (`%TEMP%` / `$TMPDIR`) に置き、`*.log` / `*.tsv` は gitignore する。
  Windows ハーネスの既定ログは `%TEMP%\dskr-harness`、macOS ハーネスは
  `$TMPDIR/dskr-harness`。パッケージスクリプトは
  RUSTFLAGS の実パスを表示せず、bench は base を `~` / `<custom>` に置換する。
  RPM の `Build Host` は `localhost` に固定し、パッケージメタデータに実機名を
  残さない。
  追跡ファイルは `tests/privacy.rs` で絶対ユーザーパス、`LAPTOP-` /
  `DESKTOP-` のマシン名、Markdown 内の実ホストらしい UNC パスを検査し、
  違反時も内容は CI ログに出さない。CI の artifact は `dist/dskr*` に限定する。
  共有時はパスをプレースホルダに置き換える。
- **検証記録:** 実機 / WSL / CI の検証結果は `docs/verification/` に環境別
  ファイルで記録する。共通の書式・サニタイズ方針・追記手順は
  `docs/verification/README.ja.md` に従い、ログ・生出力・ユーザー名・
  ホスト名・絶対パスをコミットしない。
- **リリースノート:** `.github/RELEASE_NOTES_TEMPLATE.md` の構成に従う。
  先頭に「対象環境」を置き、Windows のハンドルベース削除は
  Windows 11 / ローカル NTFS / ReFS / exFAT / FAT32 (通常ファイル・空フォルダ。
  ReFS は 128-bit FileId 必須、exFAT / FAT32 は 64-bit 取得源) と、
  リンク削除はローカル NTFS / ReFS に限定されることを明記する。Windows 全般で
  安全に削除できると誤解されないよう、対象外の環境・操作も書く。
  本文は日本語とし、末尾に英語サマリ (安全情報を含む) を置く。
  `CHANGELOG.md` とコミット履歴から作成し、タグ push 後に Release ワークフローが
  作成したリリースへ `gh release edit --notes-file` で反映する。
- **0.7.0 の削除方針:** 通常削除は従来どおり FileId 検証と保護パスを使い、
  マウントポイントと読み取り専用 FS は OS の削除 API を呼ぶ前に拒否する。
  再帰削除は `--allow-delete` と `--allow-recursive-delete` の両方を要求し、
  TUI 専用とする。OS 標準の `std::fs::remove_dir_all` に委ね、Unix は C
  相当（マウント先の内容も削除され得る）、Windows は B とする。
  root / 管理者、保護パス、symlink / reparse 起点、マウントポイント起点、
  読み取り専用 FS はハード拒否する。Windows で管理者権限を判定できない場合は
  警告を表示する。ネットワーク / `Unknown` とフィルタ走査は警告付きで許可する。
  子要素の FileId 照合は行わない。
  削除後は必ず再スキャンする。詳細は
  [docs/recursive-delete.md](docs/recursive-delete.md) に従う。
- **ネットワーク削除:** 通常削除のネットワークパスは既定で拒否する。
  Windows の UNC / ネットワークドライブだけ `--allow-network-delete`
  (`--allow-delete` 必須、TUI 専用) で通常ファイルと空ディレクトリの削除を
  許可する。読み取り専用ポリシーは `ServerEnforced`（共有が属性を返す場合は
  拒否、返さない場合はサーバー ACL に従う）。同一ハンドルでの FileId /
  種別 / 属性 / ハードリンク数 / FS 検証、disposition、close 後の不在確認は
  必須で、失敗時に path-based 削除へフォールバックしない。ネットワーク上の
  リンク / reparse point と Unix のネットワーク FS は拒否する。
  `--profile network` は性能設定であり、削除安全性には使わない。
- **既定値はテスト済みの仕様:** 隠しファイル / フォルダは既定で表示・集計する。
  `--exclude-hidden` で除外できる（`--exclude` でも名前で個別に除外できる）。
  ヘッドレスの既定形式は `report`。`--json` 単独でもヘッドレスになりファイル
  だけを書き出す。`--format json` と `--json` は併用不可。`--allow-delete` は
  TUI 専用。Markdown/HTML は外部参照のない単一ファイル。
- **共有ブロック集計（`--shared-blocks`）:** 実験的。Linux は検証済み Btrfs
  single-device profile だけ exact にし、それ以外の Btrfs profile は baseline に
  する。Windows はローカル ReFS だけ `FSCTL_GET_RETRIEVAL_POINTERS_AND_REFCOUNT`
  で VCN / LCN extent を取得して exact にし、resident ファイル・範囲不一致・
  照会失敗は baseline に戻す。ローカル NTFS とネットワークパスは baseline
  （ネットワークでは FSCTL を呼び出さない）。exFAT / FAT32 は共有機能なしとして
  exact。`allocated` の意味は変えない。
- MSRV は 1.85 (`Cargo.toml` の `rust-version`)。それより新しい std API を
  使わない。

## アーキテクチャ

- `src/main.rs` — エントリポイント。引数解析、ヘッドレス/TUI の振り分け、
  終了コード (0 正常 / 1 実行時エラー / 2 clap の引数エラー / 130 中止) を
  担当。端末を復元するパニックフックも設定する。
- `src/lib.rs` — 統合テストが使う公開モジュール群。
- `src/cli.rs` — clap の定義と OS 別ヘルプ。
- `src/config.rs` — ユーザー既定値の設定ファイル。`--config` または OS の
  ユーザー設定パスから読み込み、CLI > 一致した `[path ...]` セクション >
  グローバル既定値 > 組み込み既定値の順で適用する。パス一致は字句的に
  正規化した絶対パスのコンポーネント比較で行い、シンボリックリンクは解決
  しない。Windows は大文字小文字を区別しません。走査条件 (`exclude` /
  `exclude-hidden` / `min-size` / `max-depth` / `max-nodes` / `follow-links` /
  `one-file-system` / `local-only`) も指定でき、`exclude` は同一スコープで
  複数回指定できる。より具体的なスコープまたは CLI の `--exclude` が
  リスト全体を置き換える。動作・性能系 (`depth` / `ascii` /
  `skip-cloud-placeholders` / `threads` / `nice` / `io-priority` /
  `max-entries-per-sec` / `pause-on-start`) も指定できる。実行モードや
  試験的集計を切り替える `format` / `output` / `json` / `csv` / `no-tui` /
  `top` / `shared-blocks` は設定ファイルの対象外。安全系オプション
  (`--allow-delete` / `--allow-network-delete` /
  `--allow-recursive-delete`) は設定ファイルで指定できない。
- `src/scan/engine.rs` — `crossbeam-channel` と `Control`/`Progress` による
  独自ワーカープール (一時停止・中止・レート制限)。rayon/tokio は使わない。
- `src/scan/node.rs` — アリーナ型ツリー。ノードは `u32` インデックスで参照
  するため、ノード数と `MAX_NODES_DEFAULT` の上限が重要。
- `src/scan/platform.rs` — Unix/Windows の割当サイズ、ハードリンク重複排除、
  FileId 取得 (Windows は 128-bit `FILE_ID_INFO` 優先、NTFS 高速列挙は取得源付き
  64-bit)、ボリューム識別、マウントポイント / 読み取り専用 FS の判定、優先度処理を
  `cfg` で分岐。Linux の FUSE と macOS の macFUSE は、ローカル block device
  上のものだけ `Local` として扱う。
- `src/scan/shared/` — 共有ブロック集計。`mod.rs` が範囲の正規化・和集合・
  namespace 集計と baseline への fail-closed フォールバック、`linux.rs` が
  Btrfs の FIEMAP、`windows.rs` がローカル ReFS の VCN / LCN extent 取得を担当する。
- `src/output/` — report/tree/flat/Markdown/HTML。`src/report.rs` —
  ストリーミング JSON/CSV。
- `src/app.rs` / `src/ui.rs` — TUI の状態と描画。
- `src/delete/capability.rs` — 削除の能力・信頼モデル。`--profile network` は
  性能設定として扱い、実際のパスとファイルシステムで対象単位に判定する。
  ネットワークの ID 収集は実際のネットワークルートで `--allow-network-delete`
  指定時だけ行い、`--profile network` だけでは停止しない。Unix/macOS の
  ネットワークマウントと Unknown のファイルシステムでは収集しない。
  iSCSI / NBD などのネットワーク経由のブロックデバイスは OS からローカル FS に
  見えるため判別できず、削除対象として扱われ得る。
- `src/scan/network_probe.rs` — Windows ネットワークの読み取り専用プローブ。
  `probe` feature と debug ビルド限定で、FileId 64/128 ビットと
  `FileRemoteProtocolInfo` の取得可否を調べる。通常ビルド・CLI には公開しない。
- `src/delete.rs` — 通常削除の前のファイル ID 検証と能力ゲート。
  `--allow-delete` 時のみ走査時に ID を収集し、削除直前に再取得して照合する。
  親ディレクトリ ID も照合する。リンク先は辿らない。空のディレクトリだけを
  削除する。マウントポイントと読み取り専用 FS は OS の削除 API を呼ぶ前に拒否する。
  リンク経由の子孫は削除しない。保護パスは Exact / Subtree で判定し、削除しない。
  Windows 11 ローカル NTFS / ReFS / exFAT / FAT32 の通常ファイルと空ディレクトリは
  同一ハンドルで FileId (走査時と同じ取得源)・種別・属性・ハードリンク数・FS を
  再検証してから disposition を設定し、close 後に新規ハンドルで不在を確認する。
  ローカル ReFS は 128-bit FileId を必須とし、64-bit のみの ID では拒否する。
  exFAT / FAT32 は取得源付き 64-bit file index を使う。`NotFound` のみ成功と
  し、pending delete・置換・ID 取得失敗などは `Unknown` として扱う。
  ファイルシンボリックリンク / ディレクトリシンボリックリンク / ジャンクションも、
  `FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS` でリンク自身の
  ハンドルを開き、ID・再解析タグ・DIRECTORY 属性・READONLY・ハードリンク数・
  FS (ローカル NTFS / ReFS) を同じハンドルで検証してから disposition を設定する。
  対応タグは `IO_REPARSE_TAG_SYMLINK` と `IO_REPARSE_TAG_MOUNT_POINT`
  (DIRECTORY あり) だけで、失敗時に path-based 削除へフォールバックしない。
  ネットワーク上の ReFS / exFAT / FAT32 とリンクは拒否する。
- `src/recursive_delete.rs` — 再帰削除の事前判定と実行。root / 保護パス /
  symlink / reparse / マウントポイント起点 / 読み取り専用 FS をハード拒否し、
  ネットワーク / `Unknown` / フィルタ / 不完全走査をリスクとして返す。実行は
  `std::fs::remove_dir_all` に委ね、削除後の再スキャンは TUI 側が行う。

## 再帰削除（0.7.0）

0.6.x までは通常ディレクトリの再帰削除を行わない。0.7.0 で OS 標準の
`std::fs::remove_dir_all` を使う限定対応の再帰削除を追加した。主要動作は
Windows / Linux / CI で検証済み。管理者権限の判定不能警告と状態不明表示は
CI / 単体テストで確認している。設計の詳細は
[docs/recursive-delete.md](docs/recursive-delete.md) に従う。

### 必須条件

- `--allow-delete` と `--allow-recursive-delete` の両方を要求する。
- TUI 専用とし、ヘッドレス削除は提供しない。
- 非空フォルダの確認では `delete` の入力を要求する。
- root / 管理者権限、既存の保護パス、symlink / reparse point の起点、
  マウントポイントの起点、走査ルートはハード拒否する。Windows で管理者権限を
  判定できない場合は、確認画面で警告する。
- ネットワーク / `Unknown` とフィルタ走査は、危険性を明示したうえで許可する。
- Unix は C 相当（マウント先の内容も削除され得る。走査順により残る場合が
  ある）、Windows は B（reparse リンクだけを
  削除）として扱い、確認画面とドキュメントに明記する。
- 子要素の FileId 照合は行わない。確認から実行までの置換競合は残余リスクと
  して明記する。
- 部分削除を成功として表示しない。中止・進捗は提供しない。
- 成功・失敗にかかわらず再スキャンする。再スキャン失敗時は古いツリーを
  最新として扱わない。
- 安全条件を満たさない場合はフォールバックせず拒否する。
- `remove_dir_all` は再帰削除モジュールだけで使用し、通常削除の
  path-based 経路には使わない。

### 実装フェーズ

1. Phase 1: CLI、事前判定、確認 UI。完了。
2. Phase 2: `std::fs::remove_dir_all` の実行と再スキャン。完了。
3. Phase 3: ドキュメント、CI、実機検証、リリースノート。0.7.0 リリース済み。

### 必須テスト

入れ子ディレクトリ、空ディレクトリ、隠しファイル / フォルダ、除外項目、
シンボリックリンク、ディレクトリシンボリックリンク、ジャンクション、
マウントポイント、bind mount、ネストしたマウント、異なるファイルシステム、
ネットワーク / `Unknown`、対象 / 祖先の置き換え競合、使用中ファイル、
アクセス拒否、部分削除、再スキャン失敗。削除対象外のファイル、リンク先、
マウント先が保持されていることも確認する。実機検証、CI 検証、
クロスコンパイル確認は区別して報告する。

## テストの注意点

- テストは OS で分岐する (`#[cfg(unix)]`、`#[cfg(windows)]`、
  `#[cfg(target_os = "macos")]`)。ローカルの `cargo test` はホスト OS のみを
  対象とする。
- `tests/cli_output.rs` は `CARGO_BIN_EXE_dskr` 経由でビルド済みバイナリを
  起動する。テキスト検証を安定させるため `--color never` を渡す。
- `tests/scan.rs` は一時ディレクトリにフィクスチャを構築する。ハードリンク、
  レート制限、権限のテストはファイルシステムやタイミングに依存し、環境差が
  出やすい。
- 特定の開発環境に依存する検証手順・結果・パスは公開ドキュメントに追加せず、
  リポジトリ外のローカルノートで管理する。一般的なテスト手順と実装上の制限だけを
  公開する。
