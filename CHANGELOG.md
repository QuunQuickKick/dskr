# 変更履歴

日付は JST。実機検証と CI 検証は区別して記載し、実機検証の記録がない
リリースは CI の結果だけを書く。

> v0.5.0 以前の GitHub Release 本文は Full Changelog のみだったため、
> タグ間のコミットと当時の README / USAGE / ACCURACY を根拠にまとめた。

## [0.7.11](https://github.com/QuunQuickKick/dskr/releases/tag/v0.7.11) (2026-12-21)

### 修正

- Windows ローカル ReFS の `--shared-blocks` で、スキャン時にネイティブ
  ディレクトリ列挙で取得した 128-bit FileId (`WindowsFileId128`) を共有
  ブロック計測まで引き継ぎ、測定用ハンドルの `FILE_ID_INFO` から取得した
  FileId と照合するようにしました。FileId が一致しない場合は
  `changed_during_scan`、走査時・ハンドル側のどちらかで取得できない場合や
  128-bit FileId でない場合は `query_failed` とし、誤った共有ブロック情報を
  採用せず既存の baseline へフォールバックします。メタデータと照会後の
  再確認、他のファイルシステムの分類は従来どおりです。

### 変更

- CLI、JSON / CSV スキーマは変更ありません (`schema_version` は 5 のまま、
  CSV 列も不変です)。

### 検証

- Windows 11 build 26300 / x86_64 のローカル ReFS (4096 bytes/cluster) と
  ローカル NTFS で、release テスト（通常 / `probe` 付き）、clippy、fmt、
  Linux / macOS ターゲット check（通常 / `probe` 付き）を実施しました。
  単体・統合テストは lib `443`、bin `6`、`cli_output` `31`、
  `config_cli` `9`、`scan` `18`、`shared_blocks` `2`、`windows_fs` `33`
  （ReFS）、`windows_readonly` `1` ほかが成功しています。
- 実 ReFS で FileId 不一致時の `changed_during_scan`、走査時 FileId 欠落時の
  `query_failed` と baseline フォールバック、block clone の 1 回計上、
  `DSKR_NO_MERGED_HANDLE=1` の再オープン経路、NTFS の共有ブロック回帰を
  確認しました。privacy / docs / docs_links / i18n テスト、ライセンス一覧の
  生成チェック、Windows zip 成果物のバージョン・同梱ファイル・SHA-256・
  ネットワーク系インポート不在も確認しました。詳細は
  `docs/verification/windows.md` を参照してください。
- 未検証: 他 OS 上での実行テストと Linux / macOS パッケージ生成（ローカル
  未実施）、SMB ネットワークパスの ReFS baseline、ReFS の `--follow-links`
  先ファイル計測、4096 bytes/cluster 以外の ReFS、全スキャン中の同時置き換え
  注入。

## [0.7.10](https://github.com/QuunQuickKick/dskr/releases/tag/v0.7.10) (2026-12-21)

### 追加

- text / Markdown / HTML レポートの生成日時を、ローカルタイムゾーンと OS の
  地域設定（ロケール）の日時形式で表示するようにしました。表示形式は
  `--lang` に依存しません。JSON の `generated_at` は従来どおり UTC の
  ISO-8601、`schema_version` は 5 のままです。TUI で保存するファイル名にも
  ローカル時刻を使います。

### 性能改善

- Windows のネイティブ ディレクトリ列挙をローカル ReFS / exFAT / FAT32 にも
  拡大し、短い ASCII 名のインライン保持、名前バッチ追加、親集計の逐次更新、
  `Node` 配置のコンパクト化、ハードリンク候補ソートの高速化を追加しました。
- Linux の走査で `getdents64`、ディレクトリ fd 相対の `fstatat`、遅延パス
  構築、ワーカー単位のハードリンク集計を導入しました。
- JSON / CSV のバッファリングと ASCII 高速エスケープ、トップ一覧の一括走査・
  事前確保、ツリー描画の再利用バッファと出力事前確保、Markdown / HTML の
  埋め込みツリーの描画時エスケープ、人間向け出力の行バッチ書き込みを追加
  しました。計測条件と結果は `docs/verification/` と `BENCHMARKS` を参照して
  ください。
- `--shared-blocks` の Windows ローカル ReFS 検証でハンドル再利用・スナップ
  ショット・extent バッファ再利用を追加しました。

### 修正

- Unix の `--shared-blocks` で、複数ワーカーが同じハードリンクを処理した場合に
  `shared_blocks_once` が二重計上され得る問題を修正しました。
- Windows の共有ブロック判定で、フォルダにマウントしたボリュームやドライブ
  レター再利用時にファイルシステムを誤分類し得る問題を修正しました。
- ReFS のディレクトリレコード解析で、短い最終レコードの最小長判定と、
  検証前の構造体参照生成による境界外参照リスクを修正しました。
- ReFS のハードリンクキーで、merged handle 経路と native / fallback 経路の
  volume serial 取得源が混在していた問題を修正しました。
- Linux のディレクトリ open に `O_DIRECTORY | O_NONBLOCK | O_CLOEXEC` を
  指定し、FIFO への置換時にハングし得る問題を修正しました。
- Windows の日時 API バッファ長検証と、ローカル日時のテキスト / Markdown
  向け無害化を追加しました。Unix のロケール処理は `setlocale` による
  プロセス全体の変更をやめ、スレッドローカルな `newlocale` / `uselocale` /
  `freelocale` に変更しました。

### 検証

- Windows 11 / ローカル NTFS で release テスト（通常 / `probe` 付き）、
  clippy、fmt、Linux / macOS ターゲット check を実施しました。単体・統合
  テストは lib `441`、bin `6`、`cli_output` `31`、`windows_fs` `30`、
  `scan` `18` ほかが成功しています。詳細は
  `docs/verification/windows.md` を参照してください。
- WSL2 / ext4（glibc）で release テストと出力・性能検証を実施しました。
- WSL2 の `x86_64-unknown-linux-musl` ターゲットで全ターゲット check
  （`probe` あり・なし）、release テスト、静的 musl の `tar.gz` / `.deb` /
  `.rpm` 生成とパッケージ検証を実施しました。ネットワーク系シンボルが
  含まれないことも確認しています。
- 実機 / WSL の詳細と未実施項目は `docs/verification/` を参照してください。

### 注意・制限

- 人間向けレポートの日時形式は OS の地域設定に従うため、実行環境の
  ロケールによって表示が異なります。musl の最小ロケール環境では C ロケール
  形式にフォールバックします。
- フォルダにマウントした ReFS / exFAT / FAT32 やドライブレター差し替えの
  実機検証は未実施です。コード修正・単体テスト・コンパイル検証までです。
- `dskr` の公開 Rust API は CLI / JSON / CSV の互換性を保証するものでは
  ありません。今回 `Node` のカウント型、`Tree::nodes` の `NodeStore` 化、
  `ReportMeta::generated_at_local` 追加など内部公開型の変更があります。
  CLI と JSON / CSV schema（`schema_version` 5）は互換です。

## [0.7.9](https://github.com/QuunQuickKick/dskr/releases/tag/v0.7.9) (2026-12-18)

### 追加

- Windows 11 のローカル ReFS で、通常ファイル・空ディレクトリ・リンク
  （ファイル / ディレクトリ symlink、切れた symlink、ジャンクション）の
  ハンドルベース削除に対応しました。ローカル ReFS は 128-bit `FILE_ID_INFO`
  FileId を必須とし、64-bit のみの ID では拒否します。SMB / ネットワーク上の
  ReFS は従来どおり `unsupported_fs` で拒否し、exFAT / FAT32 の既存挙動も
  維持します。
- Windows の同一性検証を取得源付き 128-bit FileId に対応させました。ローカル
  NTFS の既存の高速ディレクトリ列挙経路は取得源付き 64-bit ID を維持し、削除時は
  走査時と同じ取得源で照合します。
- ローカルルートのボリューム情報（ファイルシステム名・合計容量・空き容量）を
  TUI ヘッダと text / Markdown / HTML レポートに表示し、JSON に `volume`
  オブジェクトを追加しました（`schema_version` 5）。ネットワークパスでは
  `volume` は `null` です。
- Windows のローカル exFAT / FAT32 で、通常ファイルと空ディレクトリの
  ハンドルベース削除に対応しました。取得源付き 64-bit file index (`WindowsFileIndex64`)
  を同一ハンドルで再検証し、読み取り専用ボリューム・読み取り専用属性・
  ハードリンク数・FS 種別を確認してから disposition を設定します。リンク削除は
  ローカル NTFS / ReFS のみ、ネットワーク共有は NTFS のみのままです。
- 実験的な `--shared-blocks` を Windows ローカル ReFS に対応しました。
  `FSCTL_GET_RETRIEVAL_POINTERS_AND_REFCOUNT` の VCN / LCN extent から物理
  クラスタ範囲を求め、block clone された共有ブロックを走査対象内で 1 回だけ
  計上します。スパースの穴 (`LCN = -1`) は無視し、resident ファイルや範囲不一致・
  照会失敗・照会中の変更は baseline に戻します。Windows ローカル NTFS と
  ネットワークパスは baseline（ネットワークでは FSCTL を呼ばない）、ローカル
  exFAT / FAT32 は共有機能なしとして exact に集計します。ハードリンクは従来どおり
  1 回だけ計上します。

### 変更

- Windows のローカルファイルシステム分類を `LocalFsKind` に集約し、FS 名の
  判定、割当サイズ取得、削除許可、リンク許可を共通モデルから引くようにしました。
  ボリューム単位の FS 種別キャッシュも `LocalFsKind` を保持します。

### 修正

- Windows のハンドルベース削除で、ローカルの読み取り専用ボリュームを削除用
  ハンドルを開く前に確認して `ReadOnlyFilesystem` で拒否するようにしました。
  `ERROR_WRITE_PROTECT` の disposition 失敗も同じ理由に統一し、拡張長表記の
  ローカルパス (`\\?\C:\...`) をボリューム確認で通常表記へ戻すようにしました。

### 検証

- Windows 11 (build 26300) のローカル ReFS ボリュームで `windows_fs` 22 件が
  成功し、通常ファイル / 空ディレクトリ削除、親 ID 照合、誤った ID / 64-bit ID
  の拒否、読み取り専用ファイル / ディレクトリの属性を変更しない拒否、
  symlink / ジャンクション削除とリンク先保持、非空ディレクトリ拒否、走査 ID
  からの削除、TUI キー操作経路 (`App::on_key`) での削除、スパースファイルの
  割当サイズと削除、整合性ストリーム付きファイルの割当・削除・読み取り専用
  拒否、ルート事前検証を確認しました。ローカル NTFS でも同じ 22 件が成功しました。
- 読み取り専用ボリュームの事前拒否はパス正規化とエラー対応付けの単体テストで
  確認し、ローカル ReFS / NTFS の `windows_fs` 22 件が回帰なしでした。実際の
  読み取り専用ボリュームを接続した実機確認は未実施です。
- ボリューム情報はローカル ReFS で JSON の `schema_version=5`・
  `volume.filesystem=ReFS`・合計 / 空き容量、ローカル NTFS で text レポートの
  ファイルシステム名と空き / 合計容量を実機確認しました。リモート SMB ReFS
  共有では JSON が `volume=null`、ネットワークプローブ 2 件・ReFS 削除
  プローブ 14 件が成功しました。`cargo test` は単体 393 件、`windows_fs` は
  22 件成功です。
- exFAT / FAT32 の VHDX 回帰を再実行し、`test-windows-fs.ps1
  -FileSystems NTFS,exFAT,FAT32 -Force` が `PASS: 10 FAIL: 0 SKIP: 0` で
  成功しました。初回に exFAT / FAT32 のボリュームルート FileId が取得できない
  場合のテスト panic があったため、テストをスキップするよう修正しました。
- 読み取り専用 VHDX を `Set-Partition -IsReadOnly $true` で切り替え、
  `scripts\test-windows-readonly-volume.ps1` を実行しました。NTFS では通常
  ファイル・空ディレクトリ・ジャンクション、exFAT / FAT32 では通常ファイル・
  空ディレクトリの削除が `read_only_filesystem` で拒否され、対象が残ること、
  読み取り専用属性の解除と VHDX の Teardown が成功することを確認しました
  （各 FS で `windows_readonly` 1 件成功、exFAT / FAT32 のジャンクション作成は
  非対応のためスキップ）。
- ローカル ReFS の対話端末で `scripts\test-windows.ps1 -Manual` を実行し、
  `PASS: 51 FAIL: 0 SKIP: 1` でファイル / 空フォルダ / 隠し項目 / システム属性 /
  ジャンクション / 再帰削除 / 読み取り専用ファイルを含む再帰削除とリンク先保持を
  確認しました。
- ローカル exFAT / FAT32 のハンドルベース削除を VHDX で検証し、
  `.\test-windows-fs.ps1 -FileSystems NTFS,exFAT,FAT32 -Force` が
  `PASS: 10 FAIL: 0 SKIP: 0` で成功しました。exFAT / FAT32 は各 22 テスト成功
  （通常ファイル / 空ディレクトリ削除、親 ID 照合、走査 ID、読み取り専用属性拒否、
  非空ディレクトリ拒否、誤 ID 拒否、TUI キー操作経路）。ボリュームルートの
  FileId 不可によるスキップとリンク非対応は既知のとおりです。
- Windows ローカル ReFS の `--shared-blocks` を実機確認しました。ローカル
  ReFS / NTFS の `windows_fs` が各 28 件成功し、ReFS の block clone 1 回計上、
  部分書き換え後の private クラスタ、スパースの穴、resident の baseline
  フォールバック、ハードリンク 1 回計上、`--metric shared-once` の JSON を
  確認しました。NTFS は baseline (`unverified_address_space`)、exFAT / FAT32 は
  非共有の exact として分類されます。VHDX 回帰は
  `.\test-windows-fs.ps1 -FileSystems NTFS,exFAT,FAT32 -Force` が
  `PASS: 10 FAIL: 0 SKIP: 0`、各 FS の `windows_fs` は 28 件成功、`cargo test`
  は単体 406 件を含めて成功しました。
- 未検証: Windows 10、読み取り専用の ReFS ボリューム、4096 bytes/cluster 以外の
  ReFS クラスタサイズ、Windows ネットワークパスの `--shared-blocks` baseline、
  ReFS スナップショットや走査中の同時 extent 変更。

## [0.7.8](https://github.com/QuunQuickKick/dskr/releases/tag/v0.7.8) (2026-12-17)

### 追加

- 設定ファイルで走査条件を指定できるようにしました。`exclude`（同一スコープで
  複数指定可）、`exclude-hidden`、`min-size`、`max-depth`、`max-nodes`、
  `follow-links`、`one-file-system`、`local-only` を `key = value` 形式で
  記述でき、`[path ...]` セクションによるパス別上書きと CLI 優先の規則に従います。
  `exclude` のリストはより具体的なスコープまたは CLI の `--exclude` が全体を
  置き換えます。
- 設定ファイルで `depth`、`ascii`、`skip-cloud-placeholders`、`threads`、
  `nice`、`io-priority`、`max-entries-per-sec`、`pause-on-start` も指定できる
  ようにしました。値は CLI と同じ表記で、優先順位とパス別上書きは既存の規則に
  従います。`--format` / `--output` / `--json` / `--csv` / `--no-tui` / `--top`
  と `--shared-blocks` は実行モードや試験的集計を切り替えるため CLI 専用の
  ままです。
- Windows 検証ハーネス `scripts\test-windows.ps1` に `-UncTestPath` を追加しました。
  任意の UNC 共有を指定して UNC スモークテストを実行でき、指定した共有に
  アクセスできない場合は SKIP ではなく FAIL になります。

### 変更

- CI の macOS テスト / パッケージジョブを Intel ランナー `macos-26-intel` に
  変更し、Draft PR では CI ジョブを実行しないようにしました。CI は Ready な
  PR への push / Ready for review への変更と main への push で実行されます。
- Windows のネットワークパスで FS 名を取得できる非 NTFS の空ディレクトリは、
  通常ファイル経路と同じ `unsupported_fs` で拒否するようにしました。
  FS 名を取得できない場合は `capability_unavailable` で拒否し、path-based
  削除へはフォールバックしません。

### 修正

- TUI の文章メッセージを文の区切りごとに改行し、1 文が表示幅を超える場合だけ
  幅に合わせて折り返すようにしました。日本語と英語が混在する文でも空白位置で
  早く折れず表示幅まで埋めて折り返し、先頭のインデントも折り返し後の各行に
  保持します。削除確認ダイアログ、再帰削除のリスク表示、終了確認、走査中
  メッセージ、フッタメッセージ、エラー一覧の詳細、ヘルプ、保存フォームの
  エラーに適用します（キー案内の列レイアウトは従来どおり維持します）。
- Windows のネットワーク共有で再帰削除の確認画面に読み取り専用ファイルの
  注意を表示し、アクセス拒否 (`PermissionDenied`) で失敗した場合は
  SMB / 読み取り専用ファイルの補足をエラー詳細に表示するようにしました。
  dskr は属性を変更しません。

### 検証

- Windows 11 実機のローカル ReFS VHDX と、ローカル / リモート SMB の ReFS・
  NTFS 共有で、ReFS の割当サイズ境界、FileId、通常削除拒否、空ディレクトリ /
  再帰削除、読み取り専用ファイルの挙動を確認しました。ローカル ReFS の
  ボリュームテストは 9 件、リモート SMB の削除プローブは ReFS / NTFS 各 14 件が
  成功しました。`network_delete_probe` は ReFS の拒否と対象残存、公開経路の
  空ディレクトリ拒否、SMB 再帰削除を検証するよう更新しています。
- 読み取り専用ファイルを含む再帰削除は、Windows 11 のローカル NTFS / ReFS では
  成功し、検証したリモート SMB NTFS / ReFS 共有ではアクセス拒否 (os error 5) で
  失敗して内容が残ることを確認しました。
- SMB サービスの再起動・共有設定変更・NAS 全体再起動中の削除プローブ記録を
  `docs/verification/windows.md` に追加しました。プローブ一時停止フック
  (`probe` feature / debug ビルド限定) も追加しています。
- 未検証: フェイルオーバー、NAS 再起動の `after-close` 以外の段階、Windows
  NTFS の SMB サービス再起動 / ホスト再起動、TUI での ReFS 削除、
  ReFS 以外の非 NTFS SMB 共有（exFAT / FAT32 など）、DFS 紹介、Unix の SMB
  マウント、その他の Windows リダイレクタ。

### ドキュメント

- `AGENTS.md` / `DEVELOPMENT` 日英に 2 回の自己レビュー、Draft PR の CI 規則、
  `macos-26-intel`、`-UncTestPath` を追記しました。README / USAGE / ACCURACY
  日英、設計メモ、検証記録を最新の実装と実機検証に合わせて更新しました。

## [0.7.7](https://github.com/QuunQuickKick/dskr/releases/tag/v0.7.7) (2026-12-15)

### 追加

- 削除の能力・信頼モデルを追加し、通常削除の前にファイル ID と親ディレクトリ
  ID を再検証するようにしました。削除後の状態を確定できない pending delete /
  共有違反 / ロック違反は成功として扱いません。
- `--allow-network-delete` を追加しました。`--allow-delete` が必要な TUI 専用
  オプションで、Windows のネットワーク共有（UNC / ネットワークドライブ）に
  限り、通常ファイルと空ディレクトリの削除を許可します。
- ネットワークの読み取り専用ポリシーを `ServerEnforced`（共有が属性を返す
  場合は拒否、返さない場合はサーバー ACL に従う）とし、確認画面と起動時に
  警告を表示します。
- Windows のネットワーク調査用プローブ（読み取り専用 / 削除）を `probe`
  feature と debug ビルド限定で追加しました。通常ビルド・CLI には公開しません。
- `--config FILE` / `--no-config` とユーザー既定値の設定ファイルを追加しました。
  `load` / `profile` / `metric` / `lang` / `units` / `unit` / `color` / `sort` を
  `key = value` 形式で記述し、CLI > 設定ファイル > 組み込み既定値の順で適用します。
  `[path <絶対パス>]` セクションでパス配下専用の既定値も指定でき、より具体的な
  パスが優先します。パス一致は字句的な絶対パス比較でシンボリックリンクを
  解決しません。削除の許可など安全系オプションは設定ファイルで指定できません。

### 変更

- `--profile network` を性能設定として分離し、削除の安全性判定には使わない
  ようにしました。実際のパスとファイルシステムで対象単位に判定します。

### 検証

- Windows 実機の SMB 3 共有（Samba / Btrfs 2 共有、Windows NTFS 1 共有）で、
  走査によるファイル ID 収集、通常ファイル / 空ディレクトリ削除、opt-in なし
  拒否、非空ディレクトリ拒否、読み取り専用の扱いを各 8 件確認しました。
- Windows 実機の exFAT / FAT32 VHDX で親 ID 照合と削除可否を確認しました。
- SMB 3 共有すべてで共有違反と pending delete を追加確認しました。共有違反は
  `handle_unavailable` で拒否され、pending delete は
  `PendingDelete` (`delete_status_unknown`) となり成功扱いされず、別ハンドルを
  閉じた後に完了しました。
- Samba / Btrfs 共有と Windows NTFS 共有で、ローカル確認スクリプトによる TUI
  手動確認を実施しました。opt-in なしでフィクスチャが残ること、opt-in ありで
  通常ファイルと空フォルダが削除され非空フォルダと読み取り専用ファイルが残る
  こと、起動時警告を確認しました。既定設定ファイル
  (`%APPDATA%\dskr\config`) の `[path ...]` セクション、CLI `--lang` 上書き、
  `--no-config` も確認しました。
- 未検証: サーバー再起動 / フェイルオーバー、共有設定変更、DFS 紹介、ReFS、
  非 NTFS の SMB 共有、Windows のその他のネットワークリダイレクタ。

## [0.7.6](https://github.com/QuunQuickKick/dskr/releases/tag/v0.7.6) (2026-12-13)

### 追加

- 実験的な `--shared-blocks` を追加しました。Linux の Btrfs などで clone /
  reflink の共有ブロックを走査対象内で1回だけ計上し、JSON / CSV に
  `shared_blocks_once` (`schema_version` 4) とノード単位の `shared_once` を
  追加します。`allocated` の値は変わりません。
- `--metric shared-once` と TUI の `a` キーによる切り替えを追加しました。
  テキスト / Markdown / HTML レポートと TUI に共有ブロックの値と exact /
  baseline の注記を表示します。
- 検証済みの Linux Btrfs single-device profile（data profile single、mixed
  block group なし、非 zoned、sectorsize 4096、通常 written extent）で
  `shared_blocks_exact=true` を公開します。それ以外の Btrfs profile や
  optional / unknown のファイルシステムは baseline と `false` になります
  （共有機能がない FS は従来どおり exact）。

### 変更

- SquashFS と NTFS (ntfs3) は内部 dedup があり得るため optional 扱いにし、
  baseline / `shared_blocks_exact=false` にしました。
- 共有範囲の per-file / 全体の保持量に上限を設け、超過時は baseline に
  戻すようにしました。断片化した大量のファイルでもメモリ使用量を抑えます。
- ハードリンクの `shared_once` は allocated の代表パスに揃え、削除後の
  再スキャン判定を非共有ファイルにも広げました。
- `--format tree` / `--format flat` は従来どおり生の一覧で、exact / baseline
  のメタデータは表示しません。JSON / CSV と通常レポートで確認できます。

### 修正

- TUI で `--metric shared-once` が非 exact のとき、`!` 注記が消えて正確な
  値に見える問題を修正しました。
- HTML の Total カードに選択中の指標名を表示し、text / Markdown と揃えました。
- 「判定不能」と baseline の説明を整理し、ファイルシステム種別や割当サイズを
  取得できない場合は `shared_blocks_once=null` になることを明記しました。

### 検証

- WSL2 / Linux の Btrfs single-device で、full clone、partial rewrite、
  subvolume 間 reflink を検証しました。検証当時の exact ゲートは `false`
  でした。
- CI の `shared-blocks-btrfs` で、exact=true と 4 テスト
  （`--metric shared-once` の CLI / JSON を含む）が PASS しました。
- CI の Linux / macOS / Windows、lint、MSRV、各パッケージ、Windows UNC が
  PASS しました。
- 未検証: XFS reflink、16 KiB sectorsize、multi-device / RAID、zoned、
  実機 Linux / macOS / Windows での共有ブロック、走査中の Btrfs balance /
  外部 dedupe。同一 FSID の Btrfs クローンイメージ同時マウントは前提外です。

## [0.7.5](https://github.com/QuunQuickKick/dskr/releases/tag/v0.7.5) (2026-12-13)

### 性能

- Windows のローカル NTFS 走査で、ディレクトリを
  `GetFileInformationByHandleEx(FileIdBothDirectoryInfo)` で一括列挙し、
  通常ファイルごとの `CreateFileW` をなくしました。1,000,000 個の
  空ファイルで 14.3 秒から 0.41 秒、1 KiB ファイルで 12.5 秒から
  0.44 秒になりました (Windows 11 / ローカル NTFS / Defender 有効 /
  5 回中央値)。圧縮・スパース・FAT/exFAT・ReFS・SMB は従来経路です。
  ハードリンクの重複排除は列挙時の FileId を使い、走査後にまとめます。

### 修正

- `--pause-on-start` を画面なし出力 (`--no-tui` / `--format` など) と併用した
  ときに走査が一時停止したまま再開されない問題を修正しました。画面なし出力
  では警告付きで無視します。

### 変更

- 利用者向け・開発者向けドキュメントを実装に合わせて整理しました。

## [0.7.4](https://github.com/QuunQuickKick/dskr/releases/tag/v0.7.4) (2026-12-12)

### 変更

- Linux musl のディレクトリ走査を `getdents64` と 64 KiB のワーカー
  再利用バッファに変更しました。ファイル名はワーカーローカルの arena に
  置き、子パス `PathBuf`、バッチ、Tree のノードと子リストの容量も
  再利用・予約することで、1 エントリあたりのヒープ確保と Tree ロック中の
  再確保を削減しています。glibc / macOS / Windows は従来の std 経路の
  ままです。WSL2 の 100,000 ファイルで wall 367 ms → 105 ms、
  1,000,000 ファイルで 3.31 s → 0.76 s、隠しファイル 100,000 個で
  363 ms → 86 ms になりました。
- JSON 出力をノードごとの再利用バッファに組み立て、文字列エスケープと
  整数整形を `String` 確保なしで行うようにしました。1 ノード 1 回の
  `write` にまとめ、大量ファイル時の出力コストを削減しています。

## [0.7.3](https://github.com/QuunQuickKick/dskr/releases/tag/v0.7.3) (2026-12-12)

### 修正

- TUI の容量バーを `█` / `░` の文字ではなく背景色付きの空白セルで描画する
  ようにしました。日本語フォントがブロック要素を全角で描画する環境
  (Debian 13 + LXQt + QTerminal など) で、バーの背景が名前カラムへ
  はみ出す問題を修正しました。`--lang en` でも同じフォントを使うため
  発生していた問題です。
- TUI が生成する省略記号・ダッシュ・ヘッダのソート矢印・保存フォームの
  キー表記を ASCII に統一しました。East Asian Ambiguous な文字が日本語
  フォントで全角になり、ヘッダ・保存フォームの幅がずれるのを防ぎます。
  フッタの移動キー (`↑↓←→`) は罫線に接しないため残しています。ratatui の
  枠線 (U+2500〜257F) は端末が1セルとして扱う前提でそのまま使用します。
- 表示用テキストの無害化で、Unicode の行区切り (U+2028 / U+2029) を `?` に
  置き換え、Arabic letter mark (U+061C) を除去するようにしました。細工した
  ファイル名で TUI の行構造が崩れるのを防ぎます。
- 絞り込みモードに入った直後から `絞り込み: |` の入力欄とキー案内を表示する
  ようにしました。`/` を押した時点で適用中の絞り込みを解除して一覧を
  再構築するため、入力欄と表示内容が一致します。
- QTerminal など Backspace を `Ctrl+H` (0x08) として送る端末で、絞り込み入力に
  `h` が入る問題を修正しました。削除確認・保存フォーム・通常画面の
  Backspace も同じ扱いにしました。
- 絞り込み入力で Left/Right/Home/End/Delete、Ctrl+U (全消去)、Ctrl+W (単語削除)
  とカーソル表示に対応しました。
- 絞り込み入力中に、現在の階層での一致件数を表示するようにしました。
  一覧の再構築と並び替えは従来どおり Enter 時に行います。
- 絞り込み適用後は、絞り込みモードに入り直さなくても Esc / q で解除できる
  ようにしました。適用中の絞り込み状態の右側に `[Esc/q]解除` の案内を表示します。
- エラー一覧で、選択中のエラーのパスとメッセージ全文を一覧の下に折り返して
  表示するようにしました。タイトルとフッタには一覧で使える `[Esc/q]` の
  閉じる案内を表示し、通常画面のキー案内は出さないようにしました。
- 保存・削除確認・終了確認のダイアログ表示中は、背後のフッタに通常画面の
  キー案内を出さないようにしました。各ダイアログの案内と混同しません。
- 保存フォームを 72 桁未満の端末でも表示できるようにしました。狭い画面では
  固定幅の桁揃えをやめてラベルと値を 1 行にまとめ、キー案内を折り返します。
  極端に狭い場合は最小限のキー案内に切り替えます。
- 終了確認ダイアログを狭い端末でも表示できるようにしました。本文とキー案内を
  折り返し、ダイアログの高さを内容に合わせます。
- 走査中に Space で一時停止している間、経過時間と項目/秒が更新され続ける
  問題を修正しました。一時停止していた時間を走査時間と項目/秒の計算から
  除外します。
- フッタの操作メッセージを `...` で切らず、幅に応じて折り返すようにしました。
  長すぎる場合は最大 6 行で末尾を省略し、本文の表示領域を圧迫しすぎない
  ようにしています。
- 絞り込み入力中の一致件数を、直前の一致候補を絞り込む方式に変更しました。
  文字を追加するときは一致済みの項目だけを再評価し、ASCII の名前は
  大文字小文字を無視した部分一致を割り当てなしで比較します。削除や
  カーソル移動で前方一致が崩れた場合は全件を調べ直します。
- 保存フォームの `↑` / `↓` を項目移動に変更し、`←` / `→` で
  フォーカス中の値（形式・件数・深さ）を変更するようにしました。
  `Tab` / `Shift+Tab` も引き続き項目移動に使えます。
- TUI の選択行を背景色に加えて文字色も明るくし、QTerminal など配色に
  よって見づらい環境でも視認しやすくしました。ディレクトリ名・エラー
  マーカー・容量バーも選択行用の色に調整しています。
- TUI フッタの操作表示を整理し、`[j/k]↑↓`、`[h/l]←→`、
  現在の昇順 / 降順 (`[S]昇順` / `[S]降順`)、現在の単位基準 (`[U]IEC` / `[U]SI`)
  を表示するようにしました。
- TUI フッタを端末幅に合わせて段階的に省略するようにしました。削除キーの
  有無などで固定幅の境界をはみ出す場合でも、重要なキー案内を残して
  切り詰めないようにしています。
- Ctrl/Alt/Super/Hyper/Meta 付きの文字キーを、通常画面のショートカットや
  文字入力として扱わないようにしました (Shift は除く)。
- TUI のヘルプを実行時のオプションとルートに合わせて構築するようにしました。
  `--allow-delete` がないときは `d` と削除手順を表示せず、必要なフラグを
  案内します。`--allow-recursive-delete` の有無で再帰削除の説明を切り替え、
  削除できないルートではその旨を表示します。割当サイズを取得できない
  ルートでは `a` の説明を省きます。
- TUI のヘルプを狭い端末で折り返すようにしました。キー一覧は説明の開始列に
  継続行を揃え、注記行は先頭のインデントを保ちます。
- 走査中などの長い日本語メッセージを折り返すようにしました。

## [0.7.2](https://github.com/QuunQuickKick/dskr/releases/tag/v0.7.2) (2026-12-12)

### 変更

- 走査エンジンの per-entry コストを削減しました。
  - `Control` の状態を `AtomicU8` にし、1 エントリあたり 2 回の Mutex 取得を
    なくしました。一時停止の待機だけ既存の `Condvar` を使います。
  - 走査完了の待ちを 50 ms スリープのポーリングから `pending` の通知に
    変えました。通常完了は即座に、キャンセルは 5 ms 間隔で検出します。
  - TUI 用の「現在のディレクトリ」更新を 64 ディレクトリごとに間引きました。
- 巨大ディレクトリのファイル登録に 4,096 件の上限を設け、ピークメモリと
  Tree Mutex の保持時間を有界にしました。上限未満のディレクトリは従来と
  同じ順序で登録されます。
- `Node` から子ノード一覧を外し、ディレクトリごとの疎な `HashMap` に移しました。
  全ノードが持っていた `Vec<u32>` (24 バイト) をなくし、1,000,000 ファイルで
  `Node` 本体が約 112 MiB から約 88 MiB になります (実測値は環境依存)。
  ファイルは子リストの探索をスキップするため、集計の走査コストは増えません。
- ファイル名をチャンク式アリーナに移し、`Node` を 88 バイトから 80 バイトに
  しました。名前ごとの個別確保がなくなり、大量ファイル時のメモリと
  アロケータ負荷を削減します。
- ハードリンクの計上状態とノード一覧を 1 つの `HashMap` に統合しました。

### ドキュメント

- JSON の `children` 配列の兄弟順が走査順であり、安定した仕様ではないことを
  ACCURACY に追記しました。
- Windows 用のベンチマークスクリプト `scripts\bench-windows.ps1` を追加し、
  BENCHMARKS に使い方を追記しました。

### 検証

- Windows 11 (build 26300) / ローカル NTFS / Defender 有効 / warm cache /
  通常ユーザーで、0.7.1 (`66cdde9`) と比較しました。1,000,000 ファイルの
  最大 RSS は 136.6 MiB → 115.0 MiB、wall と CPU は誤差範囲でした。
  詳細は [docs/verification/windows.md](docs/verification/windows.md)。
- WSL2 (kernel 6.18, ext4) / warm cache / 通常ユーザーで、0.7.1
  (`66cdde9`) と比較しました。1,000,000 ファイルの最大 RSS は
  148.1 MiB → 124.8 MiB、wall は 498 ms → 462 ms、CPU は 2.72 s →
  2.42 s でした。詳細は [docs/verification/wsl.md](docs/verification/wsl.md)。
- Windows 11 / ローカル NTFS で、名前 Arena 適用前後の 1,000,000 ファイルを
  比較し、最大 RSS が 115.1 MiB → 96.4 MiB になりました。wall と CPU は
  誤差範囲です。詳細は
  [docs/verification/windows.md](docs/verification/windows.md)。
- WSL2 (kernel 6.18, ext4) で、0.7.1 (`66cdde9`) から名前 Arena 適用後
  (`d63e338`) までを比較しました。1,000,000 ファイルの最大 RSS は
  148.3 MiB → 90.7 MiB、wall は 501 ms → 416 ms、CPU は 2.61 s →
  2.05 s です。詳細は [docs/verification/wsl.md](docs/verification/wsl.md)。

## [0.7.1](https://github.com/QuunQuickKick/dskr/releases/tag/v0.7.1) (2026-12-11)

### 修正

- Windows の exFAT / FAT32 で `allocated` がクラスタ丸めされず、見かけの
  サイズになっていた問題を修正しました。NTFS は従来の
  `GetCompressedFileSizeW` 互換の値を維持し、非 NTFS は
  `FILE_STANDARD_INFO.AllocationSize` を使います。
- 通常削除で、マウントポイントを OS の削除 API より先に拒否するように
  しました。親ディレクトリが書き込み不可の場合も `mount_busy` として扱います。
- 読み取り専用ファイルシステム上の対象を、専用の理由
  (`read_only_filesystem`) で拒否するようにしました。再帰削除の事前判定でも
  読み取り専用ファイルシステムをハード拒否します。Unix は削除前に判定し、
  Windows はローカルの読み取り専用ボリュームを削除前に判定します
  (UNC / ネットワークドライブは書き込み保護エラーの写像)。

### 変更

- Linux で、ローカルのブロックデバイスを裏付けとする FUSE マウント
  (ntfs-3g など) をローカルファイルシステムとして扱うようにしました。
  これにより `--local-only` の対象になり、`--allow-delete` 時の ID 収集と
  削除も可能になります。sshfs / rclone などのネットワーク FUSE は
  `Unknown` のまま削除を拒否します。iSCSI / NBD は判別できません。
- macOS の macFUSE / osxfuse も source が `/dev/*` のときだけローカルとして
  扱い、ネットワーク FUSE やイメージファイルは `Unknown` のままにしました。

### ドキュメント

- Windows の exFAT / FAT32 では、読み取り専用ファイルを含む再帰削除が
  アクセス拒否で失敗し、読み取り専用ファイルが残ることがある既知の制限を
  USAGE / ACCURACY / docs/recursive-delete.md に追記しました。
- フォルダの allocated / logical にディレクトリ自身の占有を含めないことと、
  `du` との差 (特に FAT / exFAT の大きなクラスタ) を ACCURACY に明記しました。
- 環境ごとの検証結果を共有するため、`docs/verification/` に共通テンプレート、
  サニタイズ方針、Windows 11 と WSL2 の記録を追加しました。リンク検査は
  `docs/verification/` の Markdown を自動で対象にします。

### 検証

- WSL2 の loop マウント上で FAT32 / exFAT / XFS / Btrfs / ntfs-3g を検証し、
  allocated、スパース、ハードリンク、分類、削除拒否を確認しました。詳細は
  [docs/verification/wsl.md](docs/verification/wsl.md) に記録しています。
- Linux の user namespace で読み取り専用 bind mount を検証しました。
- Windows の読み取り専用ボリューム判定は、CI のコンパイルとフラグ単体テスト
  のみで、実機の読み取り専用ボリュームでは未検証です。
- Windows 11 の VHDX 上で NTFS / exFAT / FAT32 を検証しました。ReFS は
  未検証です。正確な環境・件数・ログはリポジトリ外で管理しています。
- 2026-12-11 に Windows 11 Home (build 26300) / ローカル NTFS / 非管理者で
  `cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、
  `cargo test --locked`、`cargo build --release --locked` を確認しました。
  `scripts\test-windows.ps1 -SkipUnc` は 35 PASS / 0 FAIL / 1 SKIP (UNC) で、
  `dskr --version` は 0.7.1 です。
- TUI の手動削除確認は 0.7.1 では未実施です。0.7.0 の実機結果と、削除経路の
  単体 / CI テストを参照してください。
- CI (run `48598308402`) は Linux / macOS / Windows、MSRV、lint、パッケージを
  含む 10 ジョブが成功しました。初回は macOS の 2 ジョブがランナー割当前に
  キャンセルされ、再実行で成功しています。詳細は
  [docs/verification/ci.md](docs/verification/ci.md) に記録しています。

## [0.7.0](https://github.com/QuunQuickKick/dskr/releases/tag/v0.7.0) (2026-12-05)

### 追加

- TUI に `--allow-recursive-delete` を追加しました。
  `--allow-delete` との併用が必要で、非空フォルダの確認画面、安全性の判定、
  `remove_dir_all` による再帰削除を実装しています。
  - root / 管理者権限、保護パス、symlink / reparse 起点、マウントポイント
    起点、走査ルートはハード拒否します。
  - ネットワーク / `Unknown` とフィルタ走査は警告付きで許可します。
  - Unix はマウント先の内容も削除され得ます（走査順により残る場合も
    あります）。Windows は reparse point のリンクだけを削除し、リンク先は
    残します。危険性は確認画面に表示します。
  - Linux では `statx` の mount ID でマウントポイントを判定し、取得できない
    場合は `st_dev` にフォールバックします。
  - 削除はワーカースレッドで実行し、進捗表示と中止は提供しません。
  - 成功・失敗にかかわらず再スキャンし、再スキャン中は削除前のツリーを
    表示しません。ルートの再スキャンに失敗した場合は古いツリーをクリアします。
  - 失敗時に最終状態を確認できない場合は「状態不明」として表示し、
    成功として扱いません。
- Windows の `scripts\test-windows.ps1 -Manual` に再帰削除の手動確認を追加
  しました。非空フォルダ、読み取り専用ファイル、ジャンクションのリンク先
  保持を確認します。

### ドキュメント

- README / README.ja に TUI のスクリーンショット (`docs/tui.png`) と
  「dskr の特徴」を追加しました。
- README / README.ja の「dskr の特徴」を、価値（特徴）と主な機能に整理し、
  能力表と外部ツール名を含む比較段落を削除しました。
- README / USAGE / ACCURACY / AGENTS のネットワーク記載を修正しました。
  OS がマウントした NFS / SMB などのネットワーク I/O と、iSCSI / NBD などの
  ブロックデバイスがローカルに見えることを明記しています。
- USAGE / USAGE.ja の TUI 操作節に、名前フィルタ・エラー一覧・保存設定・
  削除確認のスクリーンショット (`docs/tui-*.png`) を追加しました。
- `scripts/screenshot.sh` を追加し、スクリーンショットを再生成できるように
  しました。DEVELOPMENT に手順と画像一覧を記載しています。
- `docs/recursive-delete.md` を OS 標準 API 版に更新し、AGENTS / README /
  USAGE / ACCURACY に再帰削除の危険性・制限・ハード拒否条件を反映しました。

### 修正

- TUI のエラー一覧タイトルの英語表記を `Errors: N (N shown)` に修正しました。
- Phase 1 の再帰削除で、Windows の `--follow-links` リンクと、関係のない
  走査エラーによる空フォルダの誤判定を修正しました。
- Windows ターゲットの clippy 警告を解消しました。Windows 実機検証で
  `cargo clippy --all-targets -- -D warnings` が失敗していた既存コードの
  指摘で、Phase 1 の変更ファイル外です。
- Windows で管理者権限を判定できない場合、再帰削除の確認画面に警告を
  表示するようにしました。
- CI の Linux マウントフィクスチャに、再帰削除がマウント先の内容を削除する
  場合があり、マウントポイント自体は残る C 相当の挙動テストを追加しました。
- ACCURACY / DEVELOPMENT の通常削除と再帰削除の記述を現在の実装に
  合わせました。
- README / USAGE の通常削除と再帰削除の記述を整理しました。

### ベンチマーク

- `scripts/bench.sh` に `BENCH_HIDDEN_RATIO` と `BENCH_DSKR_ARGS` を追加し、
  隠しファイルを含む木を測定できるようにしました。
- 2026-11-29 に、100,000 ファイル（1 ディレクトリあたり 1,000、すべて
  ドット始まり）で測定しました。
  - 既定: 95 ms / 最大 RSS 20.7 MiB / CPU 0.30 s
  - `--exclude-hidden`: 70 ms / 最大 RSS 4.0 MiB / CPU 0.17 s
  - dskr 0.6.0 / WSL2 / ext4 / warm cache / 3 回の中央値

### 検証

- macOS 実機テストハーネス `scripts/test-macos.sh` を追加しました。
  universal2 パッケージ、ロケール、JSON / CSV、`UF_HIDDEN` の既定包含、
  `--exclude-hidden`、シンボリックリンク、任意の TUI 削除確認を検証します。
- CI の macOS パッケージジョブで
  `scripts/test-macos.sh --skip-build --skip-tests` を実行するようにしました。
- Windows ハーネスの手動削除に、隠しファイル / フォルダと SYSTEM 属性ファイルの
  確認を追加しました。
- CI の Windows ビルドジョブで
  `scripts\test-windows.ps1 -SkipBuild -SkipTests -SkipUnc` を実行するように
  しました。
- CI run `46253476588` で macOS ハーネスと Windows 機能ハーネスが成功しました。
- Windows 11 Home (build 26200) / ローカル NTFS で
  `scripts\test-windows.ps1 -SkipTests -Manual` を実行し、
  43 PASS / 0 FAIL / 1 SKIP を確認しました。隠しファイル、隠しフォルダ、
  SYSTEM 属性ファイルの削除も成功しています。
- 2026-12-05 に Windows 11 Home 25H2 (build 26200.9974) / ローカル NTFS /
  非管理者で Phase 1 を実機検証しました。fmt、clippy、`cargo test --locked`
  (271 件)、CLI、TUI の非空フォルダ確認・通常削除・ジャンクション /
  シンボリックリンクは PASS です。管理者 terminal の確認は UAC secure
  desktop のため SKIP で、`elevated: true` を注入する単体テストのみ確認して
  います。
- WSL (Debian) の疑似 TTY で非空フォルダの再帰削除、再スキャン、ツリー更新を
  確認しました。
- CI run `47502324231` で lint / MSRV / Linux・macOS・Windows のテスト、
  Linux の bind mount 起点拒否とマウント越境テスト、Windows の
  ジャンクション / ディレクトリ symlink のリンク先保持、パッケージ生成が
  成功しました。これらは CI のランナーとフィクスチャによる結果で、実機検証
  とは区別します。
- Release run `47502613427` で Linux tar.gz / .deb / .rpm、macOS universal2、
  Windows zip を作成し、`v0.7.0` として公開しました。
- 2026-12-05 に Windows 11 Home 25H2 (build 26200.9974) / ローカル NTFS /
  非管理者で Phase 2 を実機検証しました。`scripts\test-windows.ps1 -Manual`
  は 48 PASS / 0 FAIL / 0 SKIP、`cargo test --locked` は検証時点で 282 件
  PASS です。非空フォルダの再帰削除、読み取り専用ファイルの削除、
  ジャンクションのリンク先保持、削除後の再スキャンを確認しました。
- 実機検証は `b869e9c` 時点です。以降の自動再スキャン中のヒント表示、
  管理者権限の判定不能警告、状態不明表示は CI と単体テストで確認しています。
- 再帰削除の長いパスと、再スキャン失敗の実機確認は未実施です。
- macOS の実機での手動削除テストは未実施です。

## [v0.6.0](https://github.com/QuunQuickKick/dskr/releases/tag/v0.6.0) (2026-11-29)

### 破壊的変更

- 隠しファイルとシステムファイルを既定で表示・集計するようにしました。
  ドット項目、Windows の HIDDEN / SYSTEM 属性、macOS の `UF_HIDDEN` が
  対象です。合計・TUI・JSON / CSV・各レポートは `du` と同様にこれらを
  含みます。
- `--hidden` / `-H` を削除しました。隠しファイル / フォルダを除外する場合は
  `--exclude-hidden` を指定してください。
- JSON の `options.hidden` を `options.exclude_hidden` に変更しました。

### 改善

- 削除確認画面で、対象が隠しファイル、隠しフォルダ、またはシステムファイルで
  あることを表示するようにしました。

### 互換性

- 合計値と出力に隠しファイル / フォルダが含まれるため、0.5.3 までと同じ対象
  でも数値が大きくなります。
- 再帰削除は引き続き行いません。ハンドル相対削除は 0.7.0 以降に移します。

### 検証

- ローカルで `cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、
  `cargo test` (267 件) を確認しました。
- CI (run `46251519227`) で lint / MSRV / Ubuntu・macOS・Windows のテスト、
  Linux・macOS パッケージ、Windows UNC smoke が成功しました。
- Windows 実機 / macOS 実機は未実施です。Windows ハーネスは新しい既定に
  合わせて更新しましたが、実機では実行していません。

## [v0.5.3](https://github.com/QuunQuickKick/dskr/releases/tag/v0.5.3) (2026-11-29)

### 改善

- 表示言語を英語 / 日本語に対応しました。`--lang en|ja` で指定でき、
  TUI・ヘルプ・人間向けレポート・エラー・警告が選択した言語で表示されます。
- 既定の表示言語を英語に変更しました。`--lang` と環境変数で決まらない場合は
  英語になります。日本語は `--lang ja` または `DSKR_LANG=ja` で選択できます。
- 環境変数で決まらない場合、macOS は `defaults read -g AppleLocale`、
  Windows はユーザーの既定ロケール (`GetUserDefaultLocaleName`) を参照します。
- 英語版の README / USAGE / ACCURACY を追加し、配布パッケージには英語版と
  日本語版の両方を同梱するようにしました。
- README を初見向けに再編し、ビルド・リリース手順を DEVELOPMENT、性能測定を
  BENCHMARKS に分離しました。詳細な使い方と JSON / CSV スキーマは
  USAGE / ACCURACY に集約しました。
- リリースノートは日本語本文＋英語サマリの方針にしました。

### 互換性

- JSON / CSV の契約は変わりません (`schema_version` 2、`errors[]` は
  `path` + `code`)。
- CLI オプションの意味と既定値は変わりません。
- 既定の help / メッセージ言語が日本語から英語に変わります。
- 0.6.0 は通常ディレクトリの再帰削除用に予約したままとし、本リリースでは
  使用しません。

### 安全性・対応範囲

- 削除の安全性条件、空ディレクトリのみの削除、リンク非追跡、
  UNC / ネットワーク / Unknown の拒否は変更しません。

### 検証

- ローカルで `cargo fmt` / `cargo clippy` / `cargo test --locked` (263 件) /
  MSRV 1.85 / 4 ターゲットのクロス check を確認。
- Linux: `scripts/build-linux.sh --all` と
  `scripts/verify-linux-packages.sh dist` を実行。tar.gz / .deb / .rpm に
  日英 6 文書を同梱し、静的 musl、既定 en / `--lang ja` を確認。
- Windows 11 Home (build 26200) / ローカル NTFS / PowerShell 5.1 /
  rustc・cargo 1.100.0 の実機で `scripts/test-windows.ps1` を実行し、
  **41 PASS / 0 FAIL / 0 SKIP**。
  - OS Locale は `ja-JP` で既定日本語。`--lang en/ja`、`LC_ALL=C`、
    不正な `DSKR_LANG` の警告とフォールバックを確認。
  - 配布 zip の同梱物・SHA-256・`--version` 0.5.3、JSON schema 2、CSV、
    長いパス、ジャンクション、UNC (`\\localhost\C$`) を確認。
  - TUI 削除で、ファイル削除、空フォルダ削除、非空フォルダの拒否、
    ジャンクション削除、リンク先の保持を確認。
- GitHub Actions の CI (run 46240765536) で、lint / MSRV 1.85 /
  Ubuntu・macOS・Windows のテスト、Linux・macOS パッケージ、
  Windows UNC とビルドスクリプトの全ジョブが成功。
- 日英文書のリンク切れ検査と翻訳監査を追加し、CI で実行。
- macOS は macos-latest の CI で Locale 解決と universal2 パッケージを確認。
  macOS 実機検証は未実施です。

## [v0.5.2](https://github.com/QuunQuickKick/dskr/releases/tag/v0.5.2) (2026-11-28)

### 改善

- 通常ディレクトリの削除を空ディレクトリのみに限定し、再帰削除を停止しました。
- `--follow-links` でリンク経由で到達した子孫の削除を拒否するようにしました。
- OS のルート、システムディレクトリ、ホームディレクトリ本体などの保護パスを
  削除対象から除外しました。
- 削除結果を「拒否」「失敗」「一部削除」「状態不明」に区別して表示するように
  しました。

### 修正

- Windows でファイルやリンクの削除が pending delete 状態になった場合に、
  削除完了と誤認しないようにしました。
- 削除用ハンドルのクローズ後に対象パスの最終状態を確認し、削除完了を確認
  できない場合は `Unknown` として扱います。
- `Unknown` の場合はツリーから対象を取り除かず、自動再試行しません。
- 通常ファイル、ファイルシンボリックリンク、ディレクトリシンボリックリンクの
  pending delete 回帰テストを追加しました。

### 安全性・対応範囲

- Unix / Windows の通常ディレクトリで `remove_dir_all` を使いません。
  マウントポイントやマウント境界を越える再帰削除を行いません。
- 非空ディレクトリ、表示されていない項目を含むディレクトリ、マウントポイントは
  削除しません。
- リンク経由の子孫は削除しません。リンク自身の削除は既存の検証済み経路を
  維持します。
- UNC / ネットワーク / Unknown の削除拒否を維持します。
- 走査ルートがシンボリックリンク / ジャンクションの場合は `--allow-delete` を
  無効化します。
- pending delete の検出は `CloseHandle` 後の事後確認による best-effort であり、
  TOCTOU を完全には排除しません。

### 検証

- ローカルで `cargo fmt` / `cargo clippy` / `cargo test` / MSRV 1.85 を確認。
- Linux の tmpfs / bind mount を用意したテストで、マウント境界を越えないことを
  確認。
- Windows 11 Home 25H2 (10.0.26200) / NTFS で、非管理者・管理者の両方で
  25 PASS、0 FAIL、4 SKIP。pending delete（通常ファイル、file symlink、
  directory symlink、junction）を `Unknown` として扱い、ツリーを detach
  しないことを確認しました。
- 修正前の管理者環境では 21 PASS / 1 FAIL / 4 SKIP で pending delete を
  確認していました。
- macOS 実機検証は未実施です。
- CI: Run `46108609825` 成功 (Linux / macOS / Windows、MSRV、パッケージ、
  Linux マウントテスト)。Windows の pending delete テストも成功しました。

## [v0.5.1](https://github.com/QuunQuickKick/dskr/releases/tag/v0.5.1) (2026-11-28)

### 改善

- ファイルシステム分類を強化し、ネットワークマウントや不明なファイルシステム上でのファイル識別情報の収集を制御。
- Windows 11 / ローカル NTFS において、通常ファイルの削除をハンドルベースに変更。
- Windows 11 / ローカル NTFS において、ファイルシンボリックリンク、ディレクトリシンボリックリンク、ジャンクションの削除をハンドルベースに変更。
- 削除対象の識別情報・属性・ファイルシステムを検証し、対象を安全に確認できない場合は削除を拒否。
- `--follow-links` で記録された Windows のリンクノードについて、リンク先ではなくリンク自身を削除するよう改善。

### 内部改善

- GitHub Release の Windows 成果物を zip と SHA-256 のみに整理した。

### 安全性・対応範囲

- Windows のハンドルベース削除に失敗した場合、パスベース削除へのフォールバックを行わない。
- Windows 11 / ローカル NTFS 以外の環境や、未対応の再解析ポイントは引き続き制限される。
- Windows 10、ReFS、FAT、exFAT、UNC、および通常ディレクトリの再帰削除は今回の対応対象外。

### 検証

- Windows 11 実機（非管理者・管理者）で通常ファイル・シンボリックリンク・
  ジャンクションの削除を検証。
- Linux / macOS / Windows の CI テストに成功 (Run `46089949246`)。
- MSRV 1.85、fmt、clippy の検証に成功。
- Release: Run `46090159180` 成功。
- タグ: `v0.5.1` / コミット: `dd80f13`

## [v0.5.0](https://github.com/QuunQuickKick/dskr/releases/tag/v0.5.0) (2026-11-28)

### 利用者に見える変更

- TUI の削除前に、走査時のファイル ID とリンク種別を再検証するようにした。
  置き換え・ID 取得失敗・種類変更は削除を拒否する。
- Linux 向け tar.gz / .deb / .rpm と macOS universal2 のダウンロード配布
  パッケージを追加した。ディストリビューションの公式リポジトリ向けではない。
- Windows zip に加えて Linux / macOS の成果物を GitHub Releases に添付する
  ようになり、1 リリースあたり 10 ファイル（各 SHA-256 を含む）になった。
- 配布パッケージに musl libc / Rust 標準ライブラリのライセンス通知を追加した。

### 内部改善

- JSON / CSV のツリー出力を明示的なスタックによる反復処理に変更し、深い階層で
  スタックオーバーフローしないようにした。
- CSV のパス構築を再利用バッファに変更し、行ごとの `join` と文字列再確保を
  なくした。出力順・パス表現・スキーマは変えていない。
- ハードリンクの allocated を、ルートからのパス順で決定的な代表ノードへ集約
  するようにした。全体合計は変えず、フォルダ別の計上先だけを安定させた。
- 10,000 階層の JSON 完全パース、2,000 / 10,000 階層の CSV 行数・最深パス、
  Unicode・特殊文字を含む出力テストを追加した。
- Windows のファイルシンボリック置換テストと、NTFS 圧縮 / スパース /
  ハードリンクの実機確認項目を追加した。
- ベンチマーク結果と環境記録を更新し、CSV 最適化の前後比較を追記した。
- Release 作成 job で git 履歴を取得するよう修正した。初回の Release 実行は
  この不足で失敗し、修正後の再実行で成功した。

### 安全性・対応範囲

- `--allow-delete` 時だけ、Unix は `(device, inode)`、Windows は
  `(volume serial, file index)` を走査時に収集し、削除直前に再取得して照合する。
  ID 不明・取得失敗・不一致は削除しない。
- リンクはリンク自身の ID を使い、リンク先の ID とは比較しない。削除するのも
  リンク自身だけ。
- 走査時のリンク種別も保持し、ID が再利用されてもリンクと通常ファイルの
  種類変更を拒否する。
- ディレクトリ削除はディレクトリ自身の ID だけを検証し、中身は削除実行時点の
  状態を削除する。内部の全ファイルについて走査時の ID 一致は保証しない。
- 検証後から削除までの FileId 再利用は残存リスクとして明記した。
- `--follow-links` で辿ったリンクの削除は、この時点では引き続き拒否する。
  Windows 11 でリンク自身を削除できるようになったのは v0.5.1。
- Windows の通常ファイル / リンクに対するハンドルベース削除はまだ導入されて
  おらず、削除はパスベース。ハンドルベース削除は v0.5.1 で追加された。

### 検証

- CI: Run `46022405691` 成功。lint、Ubuntu / macOS / Windows テスト、
  MSRV 1.85、Linux / macOS パッケージ、Windows ビルド、UNC smoke /
  error handling を含む 10 ジョブ。
- Release: Run `46022412143` 成功。成果物 10 件を公開。
- 実機検証: v0.5.0 時点の Windows 実機検証結果は確認できない。実機確認項目の
  追加はあるが、実施結果の記録は確認できない。
- タグ: `v0.5.0` / コミット: `da54f5a`

## [v0.4.0](https://github.com/QuunQuickKick/dskr/releases/tag/v0.4.0) (2026-11-27)

### 利用者に見える変更

- JSON / CSV の出力処理を反復化した。出力順・スキーマは変えていない。
- ハードリンクの allocated を、ルートからのパス順で決定的な代表パスへ集約
  するようにした。全体合計は変わらないが、フォルダ別の allocated の計上先が
  変わる場合がある。
- ベンチマークで gdu / dua / ncdu を任意比較できるようにした。外部ツールは
  同梱せず、自動インストールもしない。未導入時はスキップする。
- ベンチマーク出力に OS・CPU・ファイルシステム・キャッシュ状態・dskr の
  バージョンとコミットを記録するようにした。
- Windows の読み取り専用属性付きファイルの削除可否を「環境によって失敗する」
  と表現するようドキュメントを修正した。属性は変更しない。

### 内部改善

- JSON / CSV のツリー出力を明示的スタックに変更し、深いツリーの出力テストを
  追加した。
- TUI 削除の失敗系・部分削除・走査中・ルート拒否・シンボリックリンク削除時の
  リンク先保持の回帰テストを追加した。
- ベンチマークに外部ツールのバージョン、OS、CPU、FS、キャッシュ状態の記録を
  追加した。ツールごとのコマンドは環境変数で上書きできる。
- Windows のロック中ファイル削除テストは環境依存のため、最終的に削除した。

### 安全性・対応範囲

- ハードリンクの allocated は代表パスへ集約するが、全体合計は変えない。
- `--follow-links` で辿ったリンクの削除は、この時点では引き続き拒否する。
- JSON / CSV の公開スキーマは v0.3.0 から変更していない。
- Windows の読み取り専用属性は変更しない。削除可否は環境に依存する。

### 検証

- CI: Run `45991914097` 成功。lint、Ubuntu / macOS / Windows テスト、
  MSRV 1.85、Windows ビルド、UNC smoke / error handling を含む 8 ジョブ。
- Release: Run `45992234339` 成功。Windows zip と SHA-256 を公開。
- 実機検証: v0.4.0 時点の実機検証結果は確認できない。Windows のロック中
  ファイル削除テストは環境依存のため削除された。
- タグ: `v0.4.0` / コミット: `8be6dbf`

## [v0.3.0](https://github.com/QuunQuickKick/dskr/releases/tag/v0.3.0) (2026-11-26)

### 利用者に見える変更

- JSON / CSV に公開スキーマの `schema_version` を追加した。
- JSON に `blocked_folders`、CSV に `scan_blocked` を追加し、`-x` /
  `--local-only` で対象外にしたフォルダ数を出力するようにした。
- CSV のパス区切りを実行 OS のネイティブ表記に統一した。
- 集計仕様の決定事項を ACCURACY.md に明記した。

### 内部改善

- JSON / CSV の出力構造とレポートに、スキーマバージョンと対象外フォルダ数を
  反映した。
- 0.3.0 の仕様決定を文書化し、以降の集計仕様の基準を固定した。

### 安全性・対応範囲

- ディレクトリ自身の割当ブロックは合計に含めない。
- APFS クローン / Btrfs・XFS reflink は共有ブロックの重複排除をしない。
- ハードリンクの allocated は実体ごとに 1 回、logical はパスごとに加算する。
- `--follow-links` で辿ったリンクの削除は拒否する。
- Windows ネットワークの allocated は取得しない
  (`allocated_collected=false`)。
- これらの数値の意味を変更する場合はマイナーバージョンアップとして扱う。

### 検証

- CI: Run `45832171177` 成功。lint、Ubuntu / macOS / Windows テスト、
  MSRV 1.85、Windows ビルド、UNC smoke / error handling を含む 8 ジョブ。
- Release: Run `45832611841` 成功。Windows zip と SHA-256 を公開。
- 実機検証: v0.3.0 時点の実機検証結果は確認できない。
- タグ: `v0.3.0` / コミット: `8e09fcd`

## [v0.2.0](https://github.com/QuunQuickKick/dskr/releases/tag/v0.2.0) (2026-11-26)

### 利用者に見える変更

- ACCURACY.md を追加し、allocated / logical、ハードリンク、ディレクトリ、
  clone / reflink、エラー・不完全スキャン・mtime 不明値・`du` との差分を
  明文化した。Windows zip にも同梱するようになった。
- JSON / CSV に `incomplete`、`errors_truncated`、`allocated_collected`、
  `cancelled`、`truncated` などの状態フィールドを追加した。
- 割当サイズを取得できない場合は見かけのサイズで代替し、エラー一覧に記録
  するようにした。
- ハードリンクの一方を削除した場合、allocated を残存リンクへ引き継ぐように
  した。
- `--follow-links` で辿ったリンクの削除を拒否するようにした。
- Windows の allocated 取得と `--metric logical` の扱いを修正した。
- ボリューム・allocated・mtime の不明値を明示するようにした。
- Windows ネットワークプロファイルでは allocated を取得しないようにした。
- 再現可能なベンチマークスクリプトを追加し、1,000,000 ファイルの測定結果を
  README に追記した。

### 内部改善

- ReadDir の列挙中エラーを記録し、不完全スキャンを通知するようにした。
- `max_nodes` 超過時の truncated を全体レポートへ反映した。
- CI に MSRV 1.85 を追加し、存在しない UNC 共有のエラー処理を必須、
  管理者共有の UNC スモークを任意ジョブに分離した。
- CI のビルドとテストを `--locked` に統一し、GitHub Actions を Node.js 24
  対応版へ更新した。
- 性能計測と OS 固有テストを追加した。Linux スパースファイル、macOS APFS
  クローン、Windows 長いパスを含む。
- `follow_links` の重複排除テストを readdir 順序に依存しない形に修正した。

### 安全性・対応範囲

- `--follow-links` で辿ったリンクの削除は拒否する。
- ハードリンク削除時は allocated を残存リンクへ移譲する。
- 不明値・不完全スキャンを JSON / CSV で明示する。
- Windows ネットワークプロファイルでは allocated を取得しない。
- 削除前のファイル ID 検証はまだ導入されていない。

### 検証

- CI: Run `45830397192` 成功。lint、Ubuntu / macOS / Windows テスト、
  MSRV 1.85、Windows ビルド、UNC smoke / error handling を含む 8 ジョブ。
- Release: Run `45830745521` 成功。Windows zip と SHA-256 を公開。
- 実機検証: v0.2.0 時点の Windows 実機検証結果は確認できない。
  1,000,000 ファイルの測定は WSL2 / Linux 環境の記録で、Windows 実機検証
  ではない。
- タグ: `v0.2.0` / コミット: `f948fe4`

## [v0.1.0](https://github.com/QuunQuickKick/dskr/releases/tag/v0.1.0) (2026-11-26)

### 利用者に見える変更

- 初回リリース。TUI のディスク使用量エクスプローラ、画面なしのレポート /
  ツリー / フラット一覧 / Markdown / HTML / JSON / CSV 出力を提供した。
- `--load`、スレッド数、nice、I/O 優先度、レート上限による負荷制御に対応した。
- 走査中の一時停止 / 再開 / 中止、UNC / ネットワークドライブの走査に対応した。
- 隠しファイル・Windows システムファイルを既定で除外し、`--hidden` で表示
  できるようにした。
- `-x` / `--local-only` で走査しないディレクトリを `(対象外)` として表示し、
  JSON では `type: blocked` として出力するようにした。
- クラウドプレースホルダの除外設定を `--follow-links` 経路にも適用した。
- `--allow-delete` 指定時の TUI 削除に対応した。完全削除で、フォルダは
  中身ごと削除し、リンクはリンク先を辿らない。
- Windows x86_64 の zip を GitHub Releases で配布した。

### 内部改善

- マルチスレッド走査、単一バイナリ、ネットワーク通信コードなしの方針を
  確立した。
- Windows の割当サイズとハードリンクキーを 1 回のハンドルオープンで取得する
  最適化を追加した。失敗時は `GetCompressedFileSizeW` にフォールバックし、
  `DSKR_NO_MERGED_HANDLE` で無効化できる。
- Pacer を単調時計化し、NTP 調整の影響を排除した。
- 名前比較のアロケート削減、ファイル追加処理の共通化などの性能改善を
  行った。
- タグ push で Windows zip をビルドして GitHub Release に公開する自動化を
  追加した。
- 依存クレートの第三者ライセンス一覧を生成し、配布 zip に同梱するように
  した。

### 安全性・対応範囲

- 既定は読み取り専用。`--allow-delete` 指定時だけ、TUI で確認付きの完全削除を
  行う。`--no-tui` / `--format` / `--json` などの画面なし出力とは併用できない。
- フォルダは中身ごと削除する。シンボリックリンク / ジャンクションはリンク先を
  辿らず、リンク自体だけを削除する。
- Windows の読み取り専用属性付きファイルは削除に失敗する扱いで、属性は
  変更しない。
- ネットワーク共有上の削除はサーバ側の権限に従う。
- 削除前のファイル ID 検証は未実装。削除はパスベースで、走査時と削除時の
  同一性検証は行わない。ID 検証は v0.5.0 で追加された。

### 検証

- CI: タグ時点の Run `45668133593` は失敗。Ubuntu の `cargo test` が失敗し、
  Windows / macOS のテストはキャンセルされた。失敗ログは現在取得できないため、
  原因は特定していない。lint、Windows ビルド、UNC smoke は成功。
- Release: Run `45668222900` 成功。Windows zip と SHA-256 を公開。
- 実機検証: 個別の Windows 最適化コミット `47326c6` に、Windows 実機で
  1.86 倍・ハンドル開放漏れなし・圧縮 / スパース / 4 GiB で値一致という記録が
  ある。これは最適化の実機確認であり、v0.1.0 全体の実機検証ではない。
- タグ: `v0.1.0`（軽量タグ）/ コミット: `a9c81b7`
