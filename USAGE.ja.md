# dskr 使い方ガイド

`dskr` は、指定したディレクトリ配下のディスク使用量を高速に調べるツールです。この文書は利用者向けの詳細ガイドです。概要とクイックスタートは [README.ja.md](README.ja.md)、ビルドとリリースは [DEVELOPMENT.ja.md](https://github.com/QuunQuickKick/dskr/blob/main/DEVELOPMENT.ja.md)、サイズの数え方や `du` との違いは [ACCURACY.ja.md](ACCURACY.ja.md) を参照してください。

> English: [USAGE.md](USAGE.md)

- 対象バージョン: 0.7.11
- 対象 OS: Windows / macOS / Linux
- `dskr --help` は、実行する OS に合わせた説明と例を表示します

> この文書の対応表は Linux を「Linux / Unix」列の基準にしています。その他の Unix では一部の機能が制限されます。備考も合わせて確認してください。

## 1. 起動と基本操作

```text
dskr [OPTIONS] [PATH]
```

`PATH` を省略するとカレントディレクトリを走査します。

```sh
dskr /var                         # TUI で探索
dskr                              # カレントディレクトリを TUI で探索
dskr /var --no-tui                # 概要レポートを標準出力
dskr /var --format tree --depth 2 # フォルダ構成
dskr /var --allow-delete          # TUI で削除も可能にする
```

### TUI と画面なし出力

- 既定は TUI です
- `--no-tui` を指定すると概要レポートを標準出力します
- `--format` / `--output` / `--json` / `--csv` / `--top` を指定した場合も、画面なしで出力します
- `--allow-delete` は TUI 専用です。画面なし出力と併用するとエラーになります

### 終了コード

| コード | 意味 |
|---:|---|
| `0` | 正常終了 |
| `1` | パス・出力などの実行時エラー |
| `2` | コマンドライン引数のエラー（clap の使用方法エラー） |
| `130` | 利用者による中止（TUI の `Esc` / 強制終了など） |

## 2. オプション対応マトリクス

記号の意味:

- `○`: その OS で利用可能
- `△`: 利用可能だが制限・警告あり
- `—`: 非対応、または指定しても効果なし（受け付けても無視・警告）

### 2.1 走査・負荷オプション

| オプション | 内容 | Windows | macOS | Linux / Unix | 備考 |
|---|---|:---:|:---:|:---:|---|
| `PATH` | 走査対象ディレクトリ | ○ | ○ | ○ | Windows は UNC・拡張長パスに対応 |
| `-l`, `--load` | 負荷プリセット | ○ | ○ | ○ | `low` の I/O 制御は OS 依存。`max` はスレッド数を通常の2倍にする |
| `-p`, `--profile` | ローカル / ネットワーク判定 | ○ | △ | △ | `auto` の UNC 自動判定は Windows のみ。Unix は `network` を明示 |
| `-j`, `--threads` | 走査ワーカースレッド数 | ○ | ○ | ○ | ネットワーク時は未指定なら自動調整 |
| `--nice` | nice 値 (0-19) | — | ○ | ○ | Windows では効果なし（ヘルプ非表示・指定時警告） |
| `--io-priority` | I/O 優先度 | ○ | △ | △ | Windows: プロセス優先度 + EcoQoS / macOS: 未対応 / Linux: ioprio |
| `--max-entries-per-sec` | 1秒あたりの処理数上限 | ○ | ○ | ○ | 全ワーカー合計。最小 50 |
| `--max-nodes` | 保持ノード数の上限 | ○ | ○ | ○ | 既定 5,000,000。`0` は実質無制限 |
| `-m`, `--min-size` | 最小ファイルサイズ | ○ | ○ | ○ | 例: `10M` |
| `-D`, `--max-depth` | 最大深さ | ○ | ○ | ○ | ルート = 0 |
| `-L`, `--follow-links` | リンクを辿る | ○ | ○ | ○ | Windows は同一ボリューム内のみ。Unix はループ検出あり |
| `--local-only` | ネットワークを走査しない | ○ | ○ | △ | Windows: UNC/ネットワークドライブ/別ボリューム。Linux は主要ネットワークFSに対応 |
| `-x`, `--one-file-system` | ファイルシステム境界を越えない | ○ | ○ | ○ | |
| `--shared-blocks` | 共有ブロックを1回だけ計上 | △ | — | △ | 実験的。Linux Btrfs single-device と Windows ローカル ReFS（NTFS / ネットワークは baseline） |
| `-e`, `--exclude` | 除外パターン | ○ | ○ | ○ | ファイル名に対する `*` / `?` |
| `--exclude-hidden` | 隠しファイル・システムファイルを除外 | ○ | ○ | ○ | 既定は含める。Windows: HIDDEN/SYSTEM 属性、macOS: UF_HIDDEN、Unix: ドット始まり |
| `--skip-cloud-placeholders` | クラウドプレースホルダを除外 | ○ | — | — | Windows のみ（他OSではヘルプ非表示・指定時警告） |

### 2.2 出力オプション

| オプション | 内容 | Windows | macOS | Linux / Unix | 備考 |
|---|---|:---:|:---:|:---:|---|
| `--metric` | 合計に使うサイズ | ○ | ○ | ○ | `auto` はローカル=allocated、ネットワーク=logical。`shared-once` は `--shared-blocks` が必要 |
| `-f`, `--format` | 出力形式 | ○ | ○ | ○ | 指定時は画面なし |
| `-o`, `--output` | 出力先 | ○ | ○ | ○ | `-` は標準出力 |
| `-d`, `--depth` | ツリーの深さ | ○ | ○ | ○ | ルート = 0 |
| `-s`, `--sort` | 並び順 | ○ | ○ | ○ | 既定 `size:desc` |
| `-u`, `--units` | 単位の基準 | ○ | ○ | ○ | IEC / SI |
| `-U`, `--unit` | 表示単位 | ○ | ○ | ○ | 既定 `auto` |
| `-a`, `--ascii` | ツリーの罫線を ASCII に | ○ | ○ | ○ | |
| `-C`, `--color` | 色付け | ○ | ○ | ○ | Windows の `auto` は Windows Terminal など色対応端末のみ |
| `-J`, `--json` | JSON の追加出力 | ○ | ○ | ○ | `--format json` と同じ形式の追加ファイル |
| `-c`, `--csv` | CSV の追加出力 | ○ | ○ | ○ | `--format csv` と同じ形式の追加ファイル |
| `-t`, `--top` | 上位 N 件 | ○ | ○ | ○ | `0` は無制限 |
| `-n`, `--no-tui` | 画面なし出力 | ○ | ○ | ○ | 既定は概要レポート |

主要なオプションには短縮形があります。例: `dskr /var -n -f tree -d 2`、`dskr /data -l low -p network`。

`--shared-blocks` は実験的なオプションです。APFS クローン / Btrfs・XFS reflink などの共有ブロックを、走査対象内で1回だけ計上します。`shared_blocks_exact=true` は、すべての namespace を正確に集計できた場合にだけ公開します: 共有機能がないと分類したファイルシステム（Windows ローカル exFAT / FAT32 を含む）、検証済みの Linux Btrfs single-device profile（data profile single、mixed block group なし、非 zoned、sectorsize 4096、通常 written extent）、または Windows ローカル ReFS です。Windows ローカル ReFS では `FSCTL_GET_RETRIEVAL_POINTERS_AND_REFCOUNT` が返す extent の位置を物理クラスタ範囲へ変換し、スパースの穴 (`LCN = -1`) は無視して、物理範囲の和集合がファイルの割当サイズと一致することを確認します。照会前に、ディレクトリ列挙で記録した走査時の 128-bit FileId (`WindowsFileId128`) とハンドルの FileId (`FILE_ID_INFO`) を照合し、ハンドルのメタデータも走査時と一致することを確認します。FileId 不一致は `changed_during_scan`、取得不能・128-bit でない場合やメタデータ不一致は `query_failed` にします。extent を持たない resident ファイルに割当サイズがある場合、extent の不一致、照会中の変更は baseline に戻します (`unsupported_extent` / `query_failed` / `changed_during_scan`)。Windows ローカル NTFS とネットワークパスは `own_alloc` 合計の baseline を使い、`shared_blocks_exact=false` になります (`unverified_address_space`。Windows のネットワークパスでは FSCTL を呼び出しません)。それ以外の Btrfs profile や optional / unknown のファイルシステムも baseline を使います（必要に応じて `shared_blocks_baseline=true`）。ファイルシステム種別や割当サイズ自体を取得できない場合は「判定不能」になります。`allocated` は従来の値のまま変更せず、JSON / CSV に `shared_blocks_once` とノード単位の `shared_once` を追加します。スキャン外の clone / snapshot は対象に含めません。

### 2.3 TUI・その他

| オプション | 内容 | Windows | macOS | Linux / Unix | 備考 |
|---|---|:---:|:---:|:---:|---|
| `--pause-on-start` | 一時停止状態で開始 | ○ | ○ | ○ | TUI 専用（画面なし出力では警告付きで無視） |
| `--allow-delete` | TUI で削除を許可 | ○ | ○ | ○ | 確認付きの完全削除。ファイル / 空フォルダ。TUI 専用 |
| `--allow-network-delete` | Windows のネットワーク共有で通常ファイル / 空フォルダ削除を許可 | ○ | — | — | `--allow-delete` が必要。TUI 専用。読み取り専用はサーバー権限に委任 |
| `--allow-recursive-delete` | 非空フォルダの再帰削除を許可 | ○ | ○ | ○ | `--allow-delete` が必要。TUI 専用。危険な OS 標準再帰削除 |
| `--lang` | 表示言語を指定 | ○ | ○ | ○ | `en` / `ja` |
| `--config FILE` | 設定ファイルからユーザー既定値を読み込む | ○ | ○ | ○ | 省略時は OS のユーザー設定パス |
| `--no-config` | 設定ファイルを読み込まない | ○ | ○ | ○ | `--config` とは併用不可 |
| `-h`, `--help` | ヘルプ | ○ | ○ | ○ | OS 別の内容を表示 |
| `-V`, `--version` | バージョン | ○ | ○ | ○ | |

### 表示言語

- `--lang en` / `--lang ja` で、help・メッセージの表示言語を指定します
- `--lang` を省略した場合は、`DSKR_LANG` → `LC_ALL` → `LC_MESSAGES` → `LANG` → OS の設定の順に決定します
- OS の設定は次のように読みます
  - macOS: `defaults read -g AppleLocale`（例: `ja_JP`）
  - Windows: ユーザーの既定ロケール（`GetUserDefaultLocaleName`、例: `ja-JP`）
- いずれの設定でも決まらない場合は**英語**で表示します
- TUI の文言 (ヘッダ・フッタ・ヘルプ・削除確認・保存フォーム) も表示言語に従います
- `DSKR_LANG` に対応外の値が入っていた場合は、解決した表示言語で標準エラー出力に警告を表示します
- JSON / CSV の内容は表示言語に依存しません

### 設定ファイル

`--config FILE` でユーザー既定値を記述した設定ファイルを読み込みます。省略時は、次の OS のユーザー設定パスにファイルがあれば読み込みます（既定パスのファイルが存在しない場合は無視します）。

- Windows: `%APPDATA%\dskr\config`
- macOS: `$HOME/Library/Application Support/dskr/config`
- Linux / Unix: `$XDG_CONFIG_HOME/dskr/config`（未設定時は `$HOME/.config/dskr/config`）

`--no-config` を指定すると、既定パスを含めて設定ファイルを読み込みません。`--config` と `--no-config` は併用できません。

書式は 1 行 1 項目の `key = value` です。`#` または `;` で始まる行と空行は無視します。キーは大文字小文字を区別しません（推奨は小文字）。値は `exclude` のパターンを除いて大文字小文字を区別しません（`exclude` は `--exclude` と同じホストの一致規則に従います）。クォートや行末コメントは使えません。不明なキー、重複キー（`exclude` の繰り返しを除く）、不正な値、書式エラーは起動時エラー（終了コード 1）になります。真偽値キーは `true` または `false` を指定します。

最初の `[path ...]` セクションより前のキーはグローバル既定値です。セクションは `[path <絶対パス>]` で始まり、そのパス自身または配下を走査するときに適用されます。パスは絶対パスが必要です。一致判定は `.` / `..` を除去した字句的な絶対パスで行い、シンボリックリンクは解決しません。Windows では大文字小文字を区別せず、`/`・`\`・`\\?\` プレフィックスを正規化します。Unix では大文字小文字を区別します。正規化後に同じパスになるセクションが重複するとエラーです。マップされたドライブレター、エイリアス、シンボリックリンクは解決しないため、走査対象と同じ形のパスで記述してください。

```text
# ~/.config/dskr/config
load = low
profile = auto
metric = allocated
lang = en
units = iec
color = auto
sort = size:desc
exclude = node_modules
exclude = *.tmp
exclude-hidden = true
min-size = 10M
max-depth = 4

[path /mnt/nas]
profile = network
metric = auto
one-file-system = true

[path C:\Users\<user>\projects]
load = normal
color = always
```

| キー | 値 | 備考 |
|---|---|---|
| `load` | `low` / `normal` / `max` | `--load` と同じ |
| `profile` | `auto` / `local` / `network` | 性能設定。削除ポリシーには使わない |
| `metric` | `auto` / `allocated` / `logical` | `shared-once` は CLI の `--shared-blocks` が必要なため指定不可 |
| `lang` | `en` / `ja` | CLI の `--lang` が優先。`--help` / `--version` は従来どおり `--lang` / 環境変数を使う |
| `units` | `iec` / `si` | `--units` と同じ |
| `unit` | `auto` / `b` / `kib` / `mib` / `gib` / `tib` / `pib` / `eib` | `--unit` と同じ |
| `color` | `auto` / `always` / `never` | `--color` と同じ |
| `sort` | `size` / `name` / `count` / `mtime` と任意の `:asc` / `:desc` | `--sort` と同じ |
| `exclude` | `*` と `?` を使うファイル名パターン | `--exclude` と同じ。同一スコープで複数回指定でき、より具体的なスコープまたは CLI がリスト全体を置き換える |
| `exclude-hidden` | `true` / `false` | `--exclude-hidden` と同じ |
| `min-size` | `10M` や `512` のようなサイズ | `--min-size` と同じ |
| `max-depth` | `0`..`65535` の整数 | `--max-depth` と同じ |
| `max-nodes` | 符号なし整数 | `--max-nodes` と同じ |
| `follow-links` | `true` / `false` | `--follow-links` と同じ |
| `one-file-system` | `true` / `false` | `--one-file-system` と同じ |
| `local-only` | `true` / `false` | `--local-only` と同じ |
| `depth` | 0 以上の整数 | `--depth` と同じ（ツリー / Markdown / HTML の深さ） |
| `ascii` | `true` / `false` | `--ascii` と同じ |
| `skip-cloud-placeholders` | `true` / `false` | `--skip-cloud-placeholders` と同じ（Windows 専用。他 OS では警告） |
| `threads` | 0 以上の整数 | `--threads` と同じ（1..256 にクランプ、256 超は警告） |
| `nice` | 整数 | `--nice` と同じ（Windows では効果なし、指定時に警告） |
| `io-priority` | `idle` / `low` / `normal` | `--io-priority` と同じ（対応状況は OS により異なる） |
| `max-entries-per-sec` | 0 以上の整数 | `--max-entries-per-sec` と同じ（最小 50） |
| `pause-on-start` | `true` / `false` | `--pause-on-start` と同じ（TUI 専用。ヘッドレスでは警告付きで無視） |

優先順位は **CLI > 一致したパスセクション > グローバル既定値 > 組み込み既定値** です。コマンドラインで明示した値だけが設定ファイルを上書きします。複数のパスセクションが一致する場合は、より広いパスから順に適用し、キーごとに最も具体的なセクションが優先します。`lang` は CLI > 一致したパスセクション > グローバル既定値 > `DSKR_LANG` / `LC_ALL` / `LC_MESSAGES` / `LANG` / OS の設定の順です。

`exclude` は同じグローバルまたはパスセクション内で複数回指定してリストを作れます。より具体的な一致セクション（または CLI の `--exclude`）がリスト全体を置き換えます。真偽値キーは、対応する CLI フラグを指定すると有効になって設定値を上書きし、省略すると設定値を使います。

安全系オプション（`allow-delete`、`allow-network-delete`、`allow-recursive-delete`）はパスセクション内も含めて設定ファイルに書けず、エラーになります。設定ファイルで削除を有効にしたり安全性チェックを迂回することはできません。

出力モードや試験的な集計を切り替えるオプション（`format`、`output`、`json`、`csv`、`no-tui`、`top`、`shared-blocks`）は設定ファイルのキーではありません。指定すると不明なキーとしてエラーになります。必要に応じてコマンドラインから指定してください。

### 2.4 OS 固有の機能・パス

| 機能 | Windows | macOS | Linux / Unix | 備考 |
|---|:---:|:---:|:---:|---|
| UNC パス `\\server\share` | ○ | — | — | Windows のみ |
| 拡張長パス `\\?\...` | ○ | — | — | Windows の長いパス対応 |
| ネットワークドライブの自動判定 | ○ | — | — | Unix は `--profile network` を指定 |
| ジャンクション / 再解析ポイント | ○ | — | — | Windows のみ |
| シンボリックリンク | ○ | ○ | ○ | |
| OneDrive プレースホルダの判定 | ○ | — | — | この実装では Windows のみ |
| ディスク上の使用量 (allocated) | ○ | ○ | ○ | Windows: 割当サイズ (NTFS 圧縮対応) / Unix: `st_blocks` |
| ハードリンクの重複排除 | ○ | ○ | ○ | Windows のネットワークプロファイルでは省略 |
| 260 文字超のパス | ○ | — | — | Windows のみ（他OSでは不要） |
| 色付け `auto` | ○ | ○ | ○ | Windows は Windows Terminal 判定あり |
| 完全削除 | ○ | ○ | ○ | ゴミ箱移動は非対応 |
| ゴミ箱へ移動 | — | — | — | `--allow-delete` でも完全削除 |

## 3. OS 別の注意点

### Windows

- `\\server\share` 形式の UNC パス、`Z:\` 形式のネットワークドライブに対応しています
- 長いパスは自動的に拡張長表記で走査します。明示する場合は `\\?\UNC\server\share\...` も使えます
- `--profile auto` は UNC / ネットワークドライブを自動判定します
- ジャンクション / シンボリックリンクは既定では辿りません。`--follow-links` 指定時も同一ボリューム内のみです
- 隠しファイルとシステムファイル（HIDDEN / SYSTEM 属性）は既定で一覧・集計に含まれます。除外するには `--exclude-hidden` を指定してください
- システムファイルを含めると `System Volume Information` などで権限エラーが増えることがあります。`--exclude-hidden` や `--exclude` で除外できます
- `--local-only` は UNC / ネットワークドライブに加え、ルートと異なるボリュームも走査しません
- OneDrive などのプレースホルダは、`--skip-cloud-placeholders` で集計から除外できます
- `--nice` は効果がないためヘルプに表示されません。指定すると警告を出して無視します
- `--io-priority` はプロセス優先度と EcoQoS を下げます
- 通常削除では、読み取り専用属性が付いたファイル / リンクは削除しません。属性も変更しません
- 再帰削除は OS 標準 API に委ねます。Windows 11 のローカル NTFS / ReFS では読み取り専用ファイルも削除できますが、exFAT / FAT32 と検証した SMB の NTFS / ReFS 共有では失敗して読み取り専用ファイルが残ることがあります（既知の制限）
- `--color auto` は Windows Terminal など色対応端末のときだけ色付けします

### macOS

- `--profile auto` は通常ローカル扱いです。`/Volumes` などのネットワークマウントは `--profile network` を指定してください
- ドットファイルと `UF_HIDDEN` フラグ付きの項目は既定で一覧・集計に含まれます。除外するには `--exclude-hidden` を指定してください
- `--local-only` は NFS / SMB / WebDAV / AFP / FTP などのネットワークマウントを走査しません
- `--io-priority` は macOS では未対応です。指定すると警告を出し、nice のみ適用します
- 負荷を下げたい場合は `--load low` または `--nice` を使用してください
- `--skip-cloud-placeholders` はこの実装では Windows 専用のため、ヘルプに表示されません

### Linux / その他 Unix

- NFS / CIFS / SMB / FUSE / 9p などのネットワークFSを `--local-only` で除外できます
- WSL の `/mnt/c` は 9p として扱われるため、`--local-only` の対象になります
- `--io-priority` は Linux の x86_64 / aarch64 で ioprio を設定します。未対応アーキテクチャでは警告を出します
- Linux 以外の Unix では、ネットワークFSの自動判定や I/O 優先度が制限される場合があります
- `--profile auto` は通常ローカル扱いです。ネットワークマウントは `--profile network` を指定してください
- ドット始まりの隠しファイル・フォルダは既定で一覧・集計に含まれます。除外するには `--exclude-hidden` を指定してください
- `.cache` などの隠しキャッシュも既定で走査します。不要な場合は `--exclude-hidden` や `--exclude` で除外できます
- Linux / Unix には Windows の SYSTEM 属性に相当する概念がないため、システムファイルの判定は行いません
- `--skip-cloud-placeholders` はこの実装では Windows 専用のため、ヘルプに表示されません

## 4. TUI 操作

### 基本キー

| キー | 動作 |
|---|---|
| `↑` / `↓` / `j` / `k` | 項目を移動 |
| `Enter` / `l` | フォルダを開く |
| `h` / `Backspace` / `←` | 一つ上へ |
| `g` / `G` | 先頭 / 末尾へ |
| `s` | 並び順の切替（サイズ → 名前 → ファイル数 → 更新日時） |
| `S` | 昇順 / 降順の反転 |
| `a` | 合計の種類（ディスク使用量 → 見かけのサイズ → 共有ブロック、利用可能な場合） |
| `u` | 表示単位の切替（自動 → B → KiB → MiB → …） |
| `U` | 単位の基準（IEC = 1024基準 ⇔ SI = 1000基準） |
| `/` | 名前で絞り込み（`Left`/`Right`/`Home`/`End`、`Delete`、`Ctrl+U`、`Ctrl+W` で編集、`Enter` 適用 / `Esc` 解除） |
| `E` | エラー一覧 |
| `e` | 結果を保存 |
| `d` | 選択項目を削除（`--allow-delete` 指定時のみ） |
| `?` | 全画面ヘルプ |
| `q` | 終了（適用中の絞り込みがあるときは解除） |

全画面ヘルプは `j` / `k` と `PageUp` / `PageDown` でスクロールできます。

### 走査中

| キー | 動作 |
|---|---|
| `Space` | 一時停止 / 再開 |
| `Esc` | 中止（途中までの結果を表示） |
| `q` | 中止して終了（`y` で強制終了） |

応答しないネットワーク先では中止に時間がかかることがあります。`Esc` で止まらない場合は `q` → `y` で強制終了してください。端末は元に戻ります。終了確認ダイアログは狭い端末では折り返して表示されます。経過時間と項目/秒は一時停止していた時間を除外します。

### 絞り込み・並び順

- 既定は **サイズの大きい順** です
- `s` はサイズ → 名前 → ファイル数 → 更新日時 の順に切り替えます
- `S` で昇順 / 降順を反転します
- 画面が十分に広いときは更新日時 (`YYYY-MM-DD HH:MM`) も表示されます
- `/` で入力した文字列は、現在の階層の項目名に対する部分一致です
- 絞り込み入力中は `Left`/`Right`/`Home`/`End` でカーソル移動、`Delete` で
  前方削除、`Ctrl+U` で全消去、`Ctrl+W` で直前の単語を削除できます
- 絞り込み入力中は、現在の階層での一致件数を表示します。一覧の再構築は
  `Enter` を押したときだけ行います
- 絞り込み適用後は、絞り込みモードに入り直さなくても `Esc` / `q` で解除できます
  適用中の絞り込み状態の右側には `[Esc/q]解除` の案内が表示されます

![TUI の名前フィルタ](https://raw.githubusercontent.com/QuunQuickKick/dskr/main/docs/tui-filter.png)

*入力した文字列を含む項目だけを一覧に表示します。*

### 単位・合計の種類

- `a` は「ディスク使用量」「見かけのサイズ」「共有ブロック」を巡回します
  （共有ブロックは `--shared-blocks` で値を公開できた場合のみ）
- `u` は表示単位を切り替えます
- `U` は IEC（1024基準）と SI（1000基準）を切り替えます

### エラー一覧

`E` を押すと、権限不足などで走査できなかったパスとメッセージを表示します。`Esc` または `q` で閉じます。選択中のエラーのパスとメッセージ全文は一覧の下に表示されます。

![TUI のエラー一覧](https://raw.githubusercontent.com/QuunQuickKick/dskr/main/docs/tui-errors.png)

*読み取れなかったフォルダと理由が表示されます。*

### 結果の保存

`e` を押すと保存設定が開きます。

- `↑` / `↓`（または `Tab` / `Shift+Tab`）: 形式 → 件数 → 深さ → 保存 の移動
- `←` / `→`: フォーカス中の値の変更（形式・件数・深さ）
- 数字: 件数・深さの指定
- `Backspace`: 数字の削除
- `Enter`: 次の項目へ / 保存
- `Esc`: キャンセル

保存先はカレントディレクトリです。既存ファイルは上書きしません。形式ごとに使わない項目は自動で無効になります。狭い端末ではラベルと値を 1 行にまとめ、キー案内を折り返します。

![TUI の保存設定](https://raw.githubusercontent.com/QuunQuickKick/dskr/main/docs/tui-export.png)

*形式・件数・深さ・保存先を指定します。*

### 削除

`d` は `--allow-delete` 指定時だけ有効です。詳細は「削除機能」を参照してください。

削除確認ダイアログが画面に収まらない場合は、`↑` / `↓` / `PageUp` / `PageDown` / `Home` / `End` でスクロールできます。対象パスと確定 / キャンセルの案内は常に表示されます。端末が小さい場合でも操作できますが、実用最小は 40×10 程度です。

![TUI の削除確認](https://raw.githubusercontent.com/QuunQuickKick/dskr/main/docs/tui-delete.png)

*対象・サイズ・内容・隠し / システム項目かどうかが表示されます。削除できるのは空のフォルダだけです。*

## 5. 出力形式

| 形式 | 内容 | 既定の深さ / 件数 |
|---|---|---|
| `report` | 合計・容量の大きいフォルダ / ファイル・エラー | 上位10件 |
| `tree` | フォルダ構成（ルート比 %） | 深さ2 / 各階層20件 |
| `flat` | `サイズ 割合 パス` の一覧 | 上位50件 |
| `markdown` | 表と折りたたみを含む共有用 Markdown レポート | 深さ2 / 上位10件 |
| `html` | クリックで並べ替えできる単一 HTML（外部参照なし） | 深さ2 / 上位10件 |
| `json` | 機械処理用 JSON（ツリー全体） | 全件 |
| `csv` | 機械処理用 CSV（フラットな行） | 全件 |

```sh
dskr /var --no-tui
dskr /var --format tree --depth 2
dskr /var --format flat --top 50
dskr /var --format markdown --output report.md
dskr /var --format html --output report.html
dskr /var --no-tui --json out.json --csv out.csv
```

- `--output -` または省略時は標準出力です
- `--output` でファイルを指定した場合、既存ファイルは上書きされます。上書きしたくない場合は TUI の保存 (`e`) を使用してください
- `--format` / `--output` / `--json` / `--csv` / `--top` を指定すると、画面なしで出力します
- `--json` / `--csv` は、`--format json` / `--format csv` と同じ形式の追加ファイルを書き出します。これらは別の出力であり、別の主形式と併用できます
- `--top 0` は無制限です。巨大な出力になる点に注意してください
- `--depth` はルートを 0 とした深さです
- `--format json` と `--json`、`--format csv` と `--csv` は同時に指定できません
- 一覧の並びは既定でサイズの大きい順です。`--sort name:asc` などで変更できます
- `--sort` は `tree` / `flat` の並びに適用されます
- `--ascii` でツリーの罫線を ASCII にできます
- `--color auto|always|never` で色付けを制御します
- 「走査: N 項目」の項目数は、`--exclude-hidden` / `--min-size` / `--exclude` / `--max-depth` で集計から外した項目も含む「調べた項目数」です

JSON はツリー全体を、CSV はフラットな行を出力します。JSON / CSV は制御文字や表計算の数式を無害化します。JSON の `incomplete` は取得できなかった項目があること、`errors_truncated` はエラー一覧が上限 (1000件) を超えて省略されていることを示します。`allocated_collected` が false のとき、`allocated` は実際の割当サイズではありません。`mtime` は取得できない場合 `null` です。text / Markdown / HTML レポートの生成日時はローカルタイムゾーンと OS の地域設定の日時形式で表示します（`--lang` には依存しません）。JSON の `generated_at` は従来どおり UTC の ISO-8601 です。TUI の保存ファイル名にもローカル時刻を使います。ローカルルートでは JSON の `volume` オブジェクトと text / Markdown / HTML レポートに、取得できる場合のファイルシステム名・ボリューム容量・空き容量を表示します（ネットワークパスでは `volume` は `null`）。TUI ヘッダにも走査後に同じ概要を表示します。`schema_version` は公開スキーマのバージョン、`blocked_folders` は対象外フォルダ数です。CSV の各行には、スキャン全体の状態として `cancelled` / `scan_truncated` / `scan_errors` / `allocated_collected` / `scan_blocked` / `schema_version` も入ります。

JSON の `errors[]` の各要素は `path` と `code` を持ちます。`code` は dskr の固定 reason code (英語のスネークケース) で、OS のエラーコードやメッセージとは別物です。値域は [ACCURACY.ja.md](ACCURACY.ja.md) §11 を参照してください。表示向けの説明が必要な場合は、テキスト / Markdown / HTML レポートを利用してください。

JSON / CSV は preorder (親 → 子) で出力します。深い階層でも再帰せず、明示的なスタックで処理します。CSV の `path` はルートからのフルパスです。

`-x` や `--local-only` で走査しないと決めたフォルダは、一覧では `(対象外)` と表示され、JSON の `"type"` は `"blocked"` になります (中身は集計されません)。

## 6. ネットワーク共有

### Windows

```sh
dskr \\fileserver\share\projects
dskr \\?\UNC\fileserver\share\data
dskr Z:\data
dskr \\fileserver\share --load low --max-entries-per-sec 500
```

- `--profile auto`（既定）は UNC / ネットワークドライブを検出します
- 実際のネットワークパス / ネットワークFS上では、ファイル ID を削除用に検証するため、通常削除は既定で拒否します。Windows の UNC / ネットワークドライブは `--allow-network-delete`（`--allow-delete` が必要）で明示的に許可した場合だけ、通常ファイル / 空フォルダを削除できます。`--profile local` を明示しても同じです。`--profile network` は性能設定であり、それだけでローカルルートの削除を無効にしません。再帰削除は警告付きで使用できます（§8 参照）
- ネットワーク越しは「見かけのサイズ」を既定にします。`--metric allocated` で切り替えられます（Windows のネットワークプロファイルでは、`--metric allocated` を指定しない限り `a` キーでの切り替えはできません）
- `--metric shared-once` は `--shared-blocks` と併用し、走査対象内で共有ブロックを1回だけ計上したサイズを表示します。`shared_blocks_once` を公開できない場合、TUI は注記付きで見かけのサイズへ戻り、画面なし出力はエラーになります
- ジャンクション / シンボリックリンクは既定では辿りません。`--follow-links` 指定時も同じボリューム内のみです
- 認証は OS の既存セッションのみ使用します。パスワードの入力・保存は行いません
- OneDrive などのプレースホルダはダウンロードされません。`--skip-cloud-placeholders` で集計から除外できます
- `--local-only` でネットワーク上の場所を走査しないようにできます
- **信頼できる共有のみ指定してください**

### macOS / Linux

```sh
dskr /Volumes/nas --profile network --load low     # macOS
dskr /mnt/nas --profile network --load low         # Linux
dskr /mnt/nas --profile network --local-only
```

- `--profile auto` は通常ローカル扱いです。NFS / SMB などのマウントでは `--profile network` を明示してください
- `--local-only` は OS が判定したネットワークFSへのアクセスを避けます
- `--profile network` ではファイル ID を収集しないため、通常の TUI 削除は使用できません。再帰削除は警告付きで使用できます
- `--profile network` を指定しなくても、ローカルFS配下のネットワークマウントを検出し、その配下の ID を収集しません
- FUSE / 9p / autofs のうち、種別だけではローカルと断定できないもの
  (ネットワーク FUSE など) は `Unknown` として削除を拒否します。ローカルの
  ブロックデバイスを裏付けとする FUSE (ntfs-3g など) はローカルとして扱います。
- ネットワーク共有がネットワークFSとして検出できない場合、削除はサーバ側の権限に従います。検出できたネットワークマウントは ID を収集しないため、通常削除は拒否されます

### リンクと `--local-only`

- `--follow-links` はシンボリックリンクを辿ります。ループ検出があります
- `-x` / `--local-only` 指定時はリンクを辿りません
- ルートのボリュームIDを取得できない場合、境界判定は安全側で走査を制限し、エラー一覧に記録します
- Windows では `--follow-links` 指定時も同一ボリューム内のリンク先のみ辿ります

## 7. 負荷制御

### `--load` プリセット

| プリセット | スレッド (local) | スレッド (network) | nice | I/O 優先度 | レート上限 |
|---|---|---|---|---|---|
| `low` | 論理CPU数 / 4（1〜8） | 基準の 1/4（2〜8） | +10 | idle | local: 無制限 / network: 2,000 項目/秒 |
| `normal` | 論理CPU数 | 8〜32 | なし | なし | 無制限 |
| `max` | 論理CPU数 × 2（2〜64） | 基準の 2 倍（16〜64） | なし | なし | 無制限 |

- ネットワークの基準スレッド数は `clamp(論理CPU数 × 4, 8, 32)` です。`low` / `max` はこの基準を分割・倍加します
- `max` はスレッド数を増やして SSD/NVMe や高レイテンシのネットワーク向けに振った設定です。HDD ではシーク競合で逆効果になる場合があります
- `--threads` はプリセットより優先され、1〜256 に制限されます
- `--max-entries-per-sec` はプリセットより優先され、最小 50 です
- 個別オプションで `--load` の内容を上書きできます

### OS ごとの違い

- Windows: `--nice` は効果がありません。`--io-priority` はプロセス優先度と EcoQoS を下げます
- macOS: `--io-priority` は未対応です（警告を出し、nice のみ適用）
- Linux: `--io-priority` は ioprio を設定します。対応アーキテクチャは x86_64 / aarch64 です
- その他の Unix: I/O 優先度が未対応の場合があります

```sh
dskr /data --load low
dskr /data --max-entries-per-sec 500 --threads 1
dskr /data --load low --max-entries-per-sec 500
```

`--pause-on-start` を使うと、TUI で確認してから走査を再開できます。画面なし
出力では警告付きで無視します。

## 8. 削除機能（`--allow-delete`）

既定では削除できません。起動時に `--allow-delete` を指定したときだけ、TUI で `d` による削除が使えます。

`--allow-delete` は削除の意思を示すだけで、削除を保証するものではありません。安全性の検証に失敗した対象は削除しません (fail-closed)。`--allow-delete` は TUI 専用で、画面なし出力 (`--json` / `--format` / レポート) が削除を行うことはありません。

```sh
dskr /data --allow-delete
```

### 操作

- 選択項目で `d` を押すと確認ダイアログが開きます
- ファイル / リンクは `y` で確定します
- 空のフォルダは `yes` と入力して `Enter` で確定します
- `Esc` でキャンセルします

### ネットワーク削除（`--allow-network-delete`）

Windows のネットワーク共有（UNC パス / マップされたネットワークドライブ）では、`--allow-delete` を指定しても通常ファイル / 空フォルダの削除は既定で無効です。`--allow-network-delete`（`--allow-delete` が必要）で明示的に有効化します。

```sh
dskr \\server\share --allow-delete --allow-network-delete
```

有効にしても、対象を削除用ハンドルで開き、同一ハンドルで FileId・種別・属性・ハードリンク数・ファイルシステムを再検証してから disposition を設定し、ハンドルを閉じた後に対象が消えていることを確認します。検証に失敗した場合は削除しません。ネットワークでは path-based 削除へフォールバックしません。

安全モデルはサーバー委任（server-enforced）です。共有が読み取り専用属性を返す場合は、読み取り専用のファイル / フォルダを拒否します。返さない場合（DOS 属性対応を無効にした Samba など）は、確認画面に警告を表示し、共有側の ACL / パーミッションに従います。そのため「読み取り専用の項目は削除しない」保証は、ローカル NTFS / ReFS より弱くなります。

- 対応するのは Windows の UNC パスとネットワークドライブだけです。NFS や Unix の SMB マウントなど、その他のネットワークファイルシステムは引き続き削除を拒否します
- 共有が返すファイルシステム名が、既存の NTFS 判定を満たす必要があります。満たさない場合は削除を拒否します（SMB だからという理由で NTFS 扱いにはしません）
- `--allow-network-delete` 指定時は、走査でも共有上のファイル ID を収集するためネットワークの往復が増えます。走査性能は `--profile network` / `--load` で調整してください
- 検証は SMB 共有で行いました。Windows のその他のネットワークリダイレクタも同じハンドル検証とサーバー委任ポリシーを使いますが、未検証です
- ネットワーク共有では、シンボリックリンク / ジャンクションなどの reparse point を削除しません
- `--allow-network-delete` は TUI 専用で、画面なし出力には影響しません

### 再帰削除（`--allow-recursive-delete`）

`--allow-recursive-delete` は `--allow-delete` が必要で、TUI 専用です。安全性の判定、確認画面、実際の再帰削除、必須の再スキャンを実装しています。

- 非空フォルダは OS の再帰削除 API (`remove_dir_all`) を使い、`delete` の入力で確定します
- ハード拒否: root / 管理者権限、既存の保護パス（OS ルート、システムディレクトリ、ホームディレクトリ本体）、対象自身の symlink / reparse point、対象自身のマウントポイント、走査ルート、読み取り専用ファイルシステム上の対象（Unix と Windows のローカルボリューム）。Windows で管理者権限を判定できない場合は確認画面に警告を表示します
- ネットワーク / `Unknown`、フィルタ付き走査は強い警告付きで許可します。表示件数・容量は実際より少ない可能性があります
- Unix ではマウント先の内容も削除され得ます。マウントポイント自体の削除に失敗しても、内部データは削除済みの可能性があります。走査順により内容が残る場合があります
- Windows は現在の実装で reparse point のリンク自体を削除し、ターゲットは削除しません。未検証の reparse point は保証しません
- 子要素の FileId 照合は行いません。確認から実行までの間に対象が差し替わる可能性があります
- 進捗表示と中止はありません。停止した場合はプロセスを終了してください。強制終了後は `reset` / `stty sane`（Linux / macOS）または terminal の再起動（Windows）で復旧してください
- 成功・失敗にかかわらず再スキャンします。再スキャン中は削除前のツリーを表示しません。再スキャンに失敗した場合はツリーをクリアしたままにし、最新として扱いません
- 一部削除の可能性があり、削除済みの項目は復元されません

### 動作と制限（通常削除）

- 削除は**ゴミ箱ではなく完全削除**です。取り消せません
- `--allow-recursive-delete` を指定しない場合、フォルダは**空のときだけ**削除できます。中身があるフォルダは削除しません。表示されていない除外項目（`--exclude-hidden` など）がある場合も削除しません
- シンボリックリンク / ジャンクションはリンク先を辿らず、リンク自体だけを削除します
- 削除直前に、走査時のファイル ID (Unix: device / inode、Windows: 128-bit `FILE_ID_INFO` FileId または取得源付き 64-bit file index)、リンク種別、親ディレクトリの ID を再取得して照合します。一致しない場合は削除しません。ローカル ReFS は 128-bit FileId を必須とし、64-bit へフォールバックしません。Windows は親をハンドルで開き、ディレクトリでない場合や再解析ポイントの場合は拒否します。親 ID を取得できない場合も拒否します
- マウントポイントであるフォルダは、親ディレクトリが書き込み不可でも OS の削除 API を呼ぶ前に拒否します。Unix では読み取り専用ファイルシステム上の対象も削除を試みずに拒否し (Linux は bind mount も検出)、Windows はローカルの読み取り専用ボリュームを削除前に確認し、ネットワークパスは書き込み保護のエラーを同じ理由で返します
- Windows 11 のローカル NTFS / ReFS / exFAT / FAT32 上の通常ファイルは、削除用ハンドルを開き、同じハンドルで FileId (走査時と同じ取得源)・種別・属性・ハードリンク数・ファイルシステムを再検証してから削除指示を出します。ローカル ReFS は 128-bit FileId を必須とし、exFAT / FAT32 は取得源付き 64-bit file index を使います
- Windows 11 のローカル NTFS / ReFS 上のファイルシンボリックリンク / ディレクトリシンボリックリンク / ジャンクションは、リンク自身のハンドルを開き、同じハンドルで FileId・ボリューム・再解析タグ・DIRECTORY 属性・READONLY・ハードリンク数・ファイルシステムを再検証してから削除指示を出します。リンク先は開きません
- Windows のリンク削除で許可する再解析タグは `IO_REPARSE_TAG_SYMLINK` (ファイル / ディレクトリ) と `IO_REPARSE_TAG_MOUNT_POINT` (DIRECTORY 属性ありのジャンクション) だけです。OneDrive プレースホルダ等の未知の再解析タグ、属性の組み合わせが一致しないリンク、ハードリンク数が 1 でないリンク、READONLY のリンク、非対応ファイルシステム上のリンクは拒否します。ネットワーク共有のリンクは SMB ReFS を含めて削除しません
- Windows 11 のハンドルベース削除では、通常ファイルのハードリンク数が 1 でない場合、読み取り専用ファイル、ディレクトリ、非対応ファイルシステム (ネットワーク ReFS / exFAT / FAT32 共有など) を拒否します
- Windows のローカル NTFS / ReFS / exFAT / FAT32 では、空ディレクトリも同じハンドルで検証して削除します。それ以外のローカルファイルシステムは従来の非再帰ディレクトリ経路を維持します
- Windows 10 のハンドルベース削除は未検証です。Windows 10 での動作は保証しません
- Windows の通常ディレクトリも空のときだけ削除します。Windows 以外のリンクは従来の削除経路を維持します。Windows のリンクでハンドル取得・検証・削除指示に失敗した場合は、`DeleteFileW` / `RemoveDirectoryW` などの path-based 削除へフォールバックしません
- ファイル ID を取得できない場合や、走査時と削除時のどちらかで取得できなかった場合も削除しません
- 実際のネットワークパスでは、Windows の UNC / ネットワークドライブだけ `--allow-network-delete` で通常ファイル / 空フォルダ削除を許可できます。指定がない場合は削除できません。NFS や Unix の SMB マウントなどは引き続き拒否します。`--profile network` は性能設定であり、それだけでローカルルートの削除を無効にしません
- ローカルFSをルートにした場合も、配下の NFS / SMB などのネットワークマウントを検出し、その配下の ID を収集しません
- FUSE / 9p / autofs など、種別だけではローカルと断定できないファイルシステムは `Unknown` として削除を拒否します
- ID を取得できない特殊なファイルシステムでも削除できません
- `--allow-recursive-delete` を指定しない場合、フォルダ削除は非再帰です。空のフォルダだけを削除し、中身・マウントポイント・マウント境界を含むフォルダは削除しません
- `--follow-links` で辿ったリンクノードも、Windows 11 ではリンク自身だけを削除します。リンク先のファイル・ディレクトリ・内容は削除しません。Windows 以外では従来どおり、集計ずれを避けるため削除を拒否します
- `--follow-links` でリンク経由で到達した子孫は削除しません。リンク先の項目を削除する場合は、リンク先を直接ルートに指定して走査してください
- OS のルート、システムディレクトリ、ホームディレクトリ本体などの保護パスは削除しません。ホーム配下の通常のファイルやプロジェクトは削除できます
- 走査ルートがシンボリックリンク / ジャンクションの場合、`--allow-delete` は無効になります。実体のパスを指定してください。走査ルートに `..` を含む場合も削除モードは無効になります
- 走査ルートの途中に含まれるリンクは、指定したパスとして扱います。実体を確認したい場合は実パスを指定してください
- `--allow-recursive-delete` を指定しない場合、マウントポイントやマウント境界を含むフォルダは削除されません。再帰削除では Unix でマウントを越える可能性があります
- 通常削除に成功すると、画面の一覧と合計を即時更新します。再帰削除は必ず再スキャンします
- Unix でハードリンクの一方を削除した場合、割当サイズは残存リンクへ引き継ぎます
- 削除できるのは、いま開いているフォルダの子項目だけです。走査ルート自体は削除できません
- 走査中は削除できません
- `--allow-recursive-delete` を指定しない場合、`--exclude` / `--exclude-hidden` / `--min-size` / `--max-depth` / `--max-nodes` / クラウドプレースホルダなどで一覧に出ていない項目があると、フォルダが空でないため拒否されます。再帰削除では、非表示の項目も OS の再帰削除で削除されます
- 削除できなかった場合は「削除しませんでした」と表示します。削除の最終状態を確定できない場合は「再走査してください」と表示し、自動再試行はしません。ツリーは自動で再走査しないため、必要なら dskr を起動し直してください
- 削除結果は「成功 / 拒否 / 失敗（一部削除の可能性を含む） / 保留中 / 状態不明」を区別して表示します。保留中・状態不明を成功として表示しません
- Windows で他のプロセスが `FILE_SHARE_DELETE` を許可してファイル / リンクを開いている場合、削除指示後に pending delete となり、最終状態を確認できないことがあります。この場合は「保留中」として表示し、成功扱いせず再走査を促します
- 通常削除では、Windows の読み取り専用属性が付いたファイル / リンクを削除せず、属性も変更しません。再帰削除は OS 標準 API に委ねるため、Windows 11 のローカル NTFS / ReFS では削除できる場合があり、exFAT / FAT32 と検証した SMB の NTFS / ReFS 共有では失敗して残ることがあります（既知の制限）。Windows のネットワーク共有では、再帰削除の確認画面が注意を表示し、アクセス拒否の失敗には読み取り専用ファイルが原因となり得ることを補足します
- Windows のリンク削除は Windows 11 / ローカル NTFS とローカル ReFS（ファイル / ディレクトリ symlink、切れた symlink、ジャンクション）で検証済みです。Windows 10、FAT / exFAT、UNC / ネットワークドライブは対象外です
- Windows ローカル exFAT / FAT32 は VHDX で検証済みです。取得源付き 64-bit file index が利用でき、通常ファイル削除と親 ID 付き空フォルダ削除は成功し、削除ハンドル上で再検証されます。exFAT / FAT32 はリンク削除の対象外です
- Windows 11 ローカル ReFS では、128-bit `FILE_ID_INFO` FileId が利用可能で安定し、通常ファイル削除と空フォルダ削除（親 ID 付きを含む）は成功、誤った ID は拒否、読み取り専用ファイルは属性を変更せず拒否、リンク / ジャンクションはリンク先を保持して削除、入れ子の再帰削除は成功、読み取り専用ファイルを含む再帰削除も成功しました。スパースファイルと整合性ストリーム付きファイルも OS の AllocationSize を維持し、削除でき、読み取り専用の整合性ストリーム付きファイルは属性を変更せず拒否しました。ローカル ReFS の削除では 64-bit のみの ID を拒否します。割当サイズは OS の AllocationSize を使い、1 クラスタ以下は 8 バイト境界、それ以上はクラスタ境界です。ローカル NTFS のネイティブ列挙経路は取得源付き 64-bit ID を維持し、削除時は同じ取得源で照合します。リモート SMB の ReFS 共有は FS 名 `ReFS`、`FileRemoteProtocolInfo` 利用不可（998）で、通常ファイル / 空フォルダ削除は引き続き `unsupported_fs` で拒否されます
- `IO_REPARSE_TAG_MOUNT_POINT` は DIRECTORY 属性ありのジャンクションとして扱います。ボリューム マウント ポイントは個別に検証していません。削除するのは再解析ポイント自身で、リンク先のボリュームや内容は削除しません
- Windows のリンクでハンドル取得・検証・削除指示に失敗した場合、path-based 削除へのフォールバックは行いません
- 通常削除は、実際のネットワークパス / ネットワークFS上では既定で拒否します。Windows のネットワーク共有だけ `--allow-network-delete` で明示的に許可できます。`--profile network` は性能設定であり、それだけでローカル削除を拒否しません。再帰削除はネットワーク / `Unknown` を強い警告付きで許可します
- 通常削除 / 再帰削除とも、`--no-tui` / `--format` / `--json` などの画面なし出力とは併用できません

> **注意**: 重要なデータは事前にバックアップしてください。

## 9. トラブルシューティング

### 結果が表示されない・少ない

- 権限不足の場合は `E` でエラー一覧を確認してください
- 割当サイズを取得できないファイルは、見かけのサイズで代替したうえでエラー一覧に記録されます
- 隠しファイル・システムファイルは既定で含まれます。不要な場合は `--exclude-hidden` を指定してください
- `--min-size` で小さいファイルを除外していないか確認してください
- `--max-depth` で深い階層を切っていないか確認してください
- `--max-nodes` の上限に達すると、子要素が省略され `truncated` と表示されます

### 走査が遅い・止まる

- ネットワークでは `--load low` や `--max-entries-per-sec 500` を試してください
- `Esc` で中止できます。応答しない場合は `q` → `y` で強制終了してください
- ネットワーク越しの `allocated` は時間がかかることがあります。`--metric logical` も検討してください

### Windows で長いパスを扱いたい

- dskr は長いパスを自動的に拡張長表記へ変換します
- 明示する場合は `\\?\UNC\server\share\...` などを使ってください

### OneDrive の項目を除外したい

- Windows では `--skip-cloud-placeholders` を指定してください
- macOS / Linux ではこのオプションは表示されません

### macOS で I/O 優先度の警告が出る

- macOS は `--io-priority` に未対応です
- `--nice` または `--load low` を使用してください

### Linux で I/O 優先度の警告が出る

- ioprio は x86_64 / aarch64 で対応しています
- それ以外のアーキテクチャでは `--nice` を使用してください

### 色が付かない

- `--color always` を指定してください
- Windows では Windows Terminal など色対応端末を使用してください

### 削除できない

- `--allow-delete` を付けて起動したか確認してください。空でないフォルダは `--allow-recursive-delete` も必要です
- 実際のネットワークパス / ネットワークFS上では、通常削除は既定で拒否します。Windows のネットワーク共有は `--allow-network-delete` で明示的に許可した場合だけ通常ファイル / 空フォルダを削除できます。Unix のネットワークマウントは引き続き拒否します。`--profile network` は性能設定であり、それだけでローカル削除を拒否しません。再帰削除は警告付きで許可されます
- 通常削除では、FUSE / 9p / autofs など `Unknown` のファイルシステムも削除できません。再帰削除は警告付きで許可します
- 通常削除では、走査後にファイルが置き換わった場合や、ファイル ID を取得できない場合は、安全のため削除を拒否します。dskr を起動し直して最新の状態を確認してください
- `--allow-recursive-delete` を指定しない場合、空でないフォルダは削除されません。表示されていない除外項目（`--exclude-hidden` など）がある場合も同様です。指定した場合は、記載の警告付きで再帰削除できます
- Windows の読み取り専用属性、権限、ネットワーク共有の権限を確認してください
- Windows の exFAT / FAT32 と検証した SMB の NTFS / ReFS 共有では、再帰削除の対象に読み取り専用ファイルが含まれるとアクセス拒否で失敗し、読み取り専用ファイルが残ることがあります。dskr は読み取り専用属性を変更しません（既知の制限）。必要なら属性を解除してから削除してください
- 削除の最終状態が不明な場合は、dskr を起動し直して最新の状態を確認してください。自動再試行は行いません

### ネットワークパスを指定できない

- UNC パスは Windows のみ対応です
- macOS / Linux ではマウント後のパス（`/Volumes/...`、`/mnt/...` など）を指定してください
- ネットワークマウントでは `--profile network` を指定してください

### `--allow-delete` でエラーになる

- `--allow-delete` は TUI 専用です
- `--no-tui` / `--format` / `--json` / `--csv` / `--output` / `--top` とは併用できません

## 10. セキュリティとプライバシー

- dskr 自身はネットワーククライアントコードを持たず、テレメトリも送りません。
  アクセスするのは指定されたパスだけです
- UNC パス / ネットワークドライブ、NFS、SMB/CIFS、WebDAV、AFP、FTP、FUSE、
  9p などの OS がマウントしたネットワークファイルシステムを走査すると、
  ネットワーク I/O は OS が行います。`--local-only` は dskr が判定できる
  ネットワークFSを避けますが、検出は OS 依存で完全ではありません。Unix で
  自動判定できない NFS / SMB などは `--profile network` を指定してください
- iSCSI / NBD / Ceph RBD などのネットワーク経由のブロックデバイスはローカル
  ファイルシステムに見えます。dskr では判別できず、走査・削除ともローカルと
  して扱われ得ます
- 既定は読み取り専用です。`--allow-delete` を指定しない限り、削除・移動・属性変更は行わず、ファイルの中身も開きません
- 隠しファイル (`.ssh`、`.env` など) と Windows のシステムファイルは既定で一覧・合計・出力に含まれます。除外するには `--exclude-hidden` を指定してください
- `--allow-delete` 指定時の削除は、確認ダイアログを経た完全削除です
- ファイル名やエラーメッセージの制御文字は表示前に無害化します (端末制御やクリップボード操作を防ぐため)
- Markdown / HTML はファイル名をエスケープし、HTML は外部 CSS / JS / 画像を参照しません
- JSON / CSV は制御文字や表計算の数式を無害化します。Unix では 0600 で作成し、シンボリックリンクは辿りません
- TUI の `e` は保存設定で内容を確認してから保存し、既存ファイルを上書きしません

## 11. 付録：既定値一覧

| 項目 | 既定値 |
|---|---|
| `--load` | `normal` |
| `--profile` | `auto` |
| `--threads` | プリセット / ネットワーク時は自動調整 |
| `--nice` | なし |
| `--io-priority` | なし |
| `--max-entries-per-sec` | 無制限（`low` はネットワーク時のみ 2,000） |
| `--max-nodes` | 5,000,000（`0` は実質無制限） |
| `--min-size` | 0 |
| `--max-depth` | なし |
| `--follow-links` | 無効 |
| `--local-only` | 無効 |
| `-x`, `--one-file-system` | 無効 |
| `--exclude` | なし |
| `--exclude-hidden` | 無効（隠しファイル・システムファイルを含める） |
| `--skip-cloud-placeholders` | 無効（Windows のみ表示） |
| `--metric` | `auto` |
| `--format` | なし（TUI。画面なし時は `report`） |
| `--output` | 標準出力 |
| `--depth` | 形式ごとの既定値 |
| `--sort` | `size:desc` |
| `--units` | `iec` |
| `--unit` | `auto` |
| `--ascii` | 無効 |
| `--color` | `auto` |
| `--json` / `--csv` | なし |
| `--top` | 形式ごとの既定値 |
| `--no-tui` | 無効 |
| `--pause-on-start` | 無効 |
| `--allow-delete` | 無効 |
| `--allow-network-delete` | 無効（`--allow-delete` が必要） |
| `--allow-recursive-delete` | 無効（`--allow-delete` が必要） |
| `--lang` | 環境変数 / OS の設定から解決（解決できなければ英語） |
| `--config` | なし（ユーザー設定パスのファイルがあれば読み込む） |
| `--no-config` | 無効 |

## 12. Linux パッケージの導入

配布用の Linux パッケージは静的 musl バイナリです。glibc のバージョンに依存しません。

```sh
# Debian / Ubuntu
sudo apt install ./dskr_0.7.11-1_amd64.deb

# RHEL / Fedora / openSUSE
sudo dnf install ./dskr-0.7.11-1.x86_64.rpm
```

tar.gz を使う場合:

```sh
tar -xzf dskr-0.7.11-linux-x86_64.tar.gz
cd dskr-0.7.11-linux-x86_64
./dskr --version
```

パッケージは未署名です。ダウンロードしたファイルの SHA-256 を確認してから
導入してください。ライセンスは各パッケージの `LICENSE`、`LICENSE-MUSL`、
`LICENSE-RUST-MIT`、`LICENSE-RUST-APACHE`、`THIRD-PARTY-LICENSES.md` に
含まれます。公式リポジトリ向けではなく、プロジェクトのダウンロード配布用です。

パッケージには英語版 (`README.md` / `USAGE.md` / `ACCURACY.md`) と
日本語版 (`README.ja.md` / `USAGE.ja.md` / `ACCURACY.ja.md`) の文書を同梱します。

## 13. macOS パッケージの導入

macOS は Apple Silicon と Intel の両方を含む universal2 の tar.gz です。

```sh
tar -xzf dskr-0.7.11-macos-universal2.tar.gz
cd dskr-0.7.11-macos-universal2
xattr -d com.apple.quarantine ./dskr   # ブラウザで取得した場合
./dskr --version
```

`xattr` は Gatekeeper の quarantine 属性を外すためのものです。パッケージは
Apple の公証 (notarization) を受けていません。ライセンスは `LICENSE`、
`LICENSE-RUST-MIT`、`LICENSE-RUST-APACHE`、`THIRD-PARTY-LICENSES.md` に含まれます。

パッケージには英語版 (`README.md` / `USAGE.md` / `ACCURACY.md`) と
日本語版 (`README.ja.md` / `USAGE.ja.md` / `ACCURACY.ja.md`) の文書を同梱します。

## 関連ドキュメント

- [README.ja.md](README.ja.md): 概要とクイックスタート
- [ACCURACY.ja.md](ACCURACY.ja.md): 集計仕様と精度
- [DEVELOPMENT.ja.md](https://github.com/QuunQuickKick/dskr/blob/main/DEVELOPMENT.ja.md): ビルド・パッケージ・リリース・CI
- [BENCHMARKS.ja.md](https://github.com/QuunQuickKick/dskr/blob/main/BENCHMARKS.ja.md): 性能の参考値
- [README.md](README.md): 英語版の概要
- [USAGE.md](USAGE.md): 英語版の使い方ガイド
- [ACCURACY.md](ACCURACY.md): 英語版の集計仕様と精度
- `dskr --help`: 実行中の OS に合わせたオプション一覧
