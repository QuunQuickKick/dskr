# dskr 集計仕様と精度

この文書は、dskr が「サイズ」をどう数えているか、どのような場合に `du` などの
ツールと一致しないかを説明します。

> English: [ACCURACY.md](ACCURACY.md) · 概要: [README.ja.md](README.ja.md) ·
> 使い方: [USAGE.ja.md](USAGE.ja.md)

対象バージョン: 0.7.10

## 1. 2つのサイズ

dskr は次の2種類を別々に集計します。

| 名前 | 意味 | 主な取得方法 |
|---|---|---|
| allocated (ディスク使用量) | 実際にディスク上で占有している量 | Unix: `st_blocks × 512` / Windows: 割当サイズ |
| logical (見かけのサイズ) | ファイル長として見えるサイズ | ファイルのメタデータ上の長さ |
| shared-once (実験的) | 走査対象内で clone / reflink の範囲を1回だけ計上した割当サイズ | Linux の `--shared-blocks` (FIEMAP)、Windows ローカル ReFS (`FSCTL_GET_RETRIEVAL_POINTERS_AND_REFCOUNT`)、baseline フォールバック |

レポートの「合計」は `--metric` で選んだ方を使います。JSON / CSV には両方が
入ります。実験的な `--metric shared-once` は `--shared-blocks` が必要で、
ノード単位の `shared_once` を使います。JSON の `metric` は `shared-once` に
なります。値を公開できない場合、TUI は見かけのサイズへ戻し、画面なし出力は
エラーになります。

### Unix

- `st_blocks` はファイルシステムが報告する割当ブロック数です。
- スパースファイルでは allocated が logical より小さくなります。
- 圧縮ファイルシステムでは、圧縮後の占有量が allocated に反映されます。

### Windows

- NTFS 圧縮・スパースファイルは、圧縮後／実占有サイズを allocated として扱います。
- NTFS は `GetCompressedFileSizeW` と同じ割当サイズを使います。NTFS 圧縮・
  スパースファイルも反映します。
- exFAT / FAT32 は `FILE_STANDARD_INFO.AllocationSize` を使います。これは
  クラスタ丸め後の割当サイズです。`GetCompressedFileSizeW` はこれらの
  ファイルシステムでは見かけのサイズを返すため、allocated には使いません。

### 取得できなかった場合

allocated を取得できない場合は、見かけのサイズで代替したうえで
エラー一覧に記録します。JSON の `allocated_collected` が `false` のとき、
`allocated` は実際の割当サイズではありません。

Windows のネットワークプロファイルでは、サーバへの余計な問い合わせを避けるため
既定で allocated を取得しません。この場合も `allocated_collected` は `false` です。

## 2. ハードリンク

同じ実体を指す複数のパスをハードリンクと呼びます。

- allocated は、スキャン範囲内で実体ごとに1回だけ計上します。
- logical は、パスごとに加算します。同じ内容を複数の名前で持つ場合、
  logical の合計は実際のデータ量より大きくなります。
- 判定キーは Unix では `(device, inode)`、Windows では
  `(volume serial, file index)` です。
- allocated を計上する代表パスは、ルートからのパス順で決定的に選びます。
  フォルダ別の allocated はこの代表パスに集約され、全体合計は変わりません。
- Windows のネットワークプロファイルでは、追加のハンドルオープンを避けるため
  ハードリンク判定を行いません。
- スキャン範囲外に別のハードリンクがある場合、範囲内の1本は通常のファイルとして
  集計されます。

TUI で `--allow-delete` を使い、allocated を計上していた側のハードリンクを
削除した場合は、残存リンクへ割当サイズを引き継ぎます。

## 3. ディレクトリ

dskr の合計は、ファイルとリンクのサイズを中心に集計します。

- ディレクトリ自身のメタデータが占有するブロックは、原則として合計に含めません。
- `du -s` はディレクトリ自身のブロックも含むため、小さいファイルやディレクトリが
  多い場所では dskr の方が小さく出ることがあります。FAT / exFAT の大きな
  クラスタでは、ディレクトリごとに 1 クラスタを占有するため差が大きくなります。
- フォルダ数は集計上のディレクトリ数であり、ディレクトリ自身のサイズは含みません。

## 4. シンボリックリンク・ジャンクション

- 既定ではリンク先を辿りません。
- リンク自体は `other` として扱い、allocated は 0、logical はリンクの
  メタデータ長です (OS により意味が異なります)。
- `--follow-links` を指定するとリンク先を辿ります。Windows とネットワーク
  プロファイルでは、同一ボリューム内のリンク先だけを辿ります。
- ループや同一ディレクトリの重複は検出し、1回だけ集計します。
- `-x` / `--local-only` 指定時はリンクを辿りません。
- Windows 11 のローカル NTFS / ReFS では、`--follow-links` で中身を辿った
  リンクノードも、リンク自身だけを TUI から削除できます。リンク先のファイル・
  ディレクトリ・内容は削除しません。Windows 以外では、従来どおり集計ずれを
  避けるため TUI からの削除を拒否します。

## 5. スパース・圧縮・clone / reflink

| 種類 | allocated | logical | 備考 |
|---|---:|---:|---|
| 通常ファイル | 実占有 | ファイル長 | |
| スパースファイル | 穴を除く占有 | ファイル長 | Unix の `st_blocks`、Windows の割当サイズ (NTFS は圧縮サイズ) |
| NTFS 圧縮 | 圧縮後の占有 | 元のファイル長 | |
| APFS クローン | ファイルごとの報告値 | ファイル長 | 共有ブロックの重複排除はしない |
| Btrfs / XFS reflink | ファイルごとの報告値 | ファイル長 | 検証済み Linux Btrfs では `--shared-blocks` で重複排除、それ以外はしない |
| ReFS ブロック クローン | ファイルごとの報告値 | ファイル長 | Windows ローカル ReFS では `--shared-blocks` で重複排除 |

APFS のクローンや Btrfs / XFS の reflink は、複数ファイルが同じ物理ブロックを
共有できます。dskr はこれらの共有関係を判定しないため、allocated の合計が
実際の物理使用量より大きくなる場合があります。

実験的な `--shared-blocks` を指定すると、走査対象内で共有ブロックを1回だけ
計上した `shared_blocks_once` を追加できます。`allocated` の意味は変わりません。
`shared_blocks_exact=true` は、すべての namespace を正確に集計できた場合に
だけ公開します。共有機能がないと判定できたファイルシステム（Windows ローカル
exFAT / FAT32 を含む）、検証済みの Linux Btrfs single-device profile（data
profile single、mixed block group なし、非 zoned、sectorsize 4096、通常
written extent）、または Windows ローカル ReFS が対象です。Windows ローカル
ReFS では `FSCTL_GET_RETRIEVAL_POINTERS_AND_REFCOUNT` が返す VCN -> LCN
extent をボリュームのクラスタサイズで物理バイト範囲へ変換し、
`(volume serial, cluster size)` の namespace 内で重複を排除します。スパースの
穴 (`LCN = -1`) は無視します。照会前に、ディレクトリ列挙時に記録した走査時の
FileId と、ハンドル (`FILE_ID_INFO`) から取得した FileId を 128-bit
`WindowsFileId128` で照合します。不一致は `changed_during_scan`、どちらかが
取得不能または 128-bit でない場合は `query_failed` とし、共有ブロック計測には
採用せず baseline に戻します。あわせてハンドルのサイズ・作成 / 最終書き込み
時刻・属性が走査時のメタデータと一致することを確認し、不一致は `query_failed`
にします。照会後はチェンジタイムも含めて同じハンドルを再確認し、変化があれば
`changed_during_scan` にします。割当サイズがクラスタ境界でない resident
ファイルは照会前に `unsupported_extent` を返し、照会失敗、FileId の照合失敗、
物理範囲の和集合と割当サイズの不一致は baseline に戻します
(`unsupported_extent` / `query_failed` / `changed_during_scan`)。Windows ローカル NTFS
（ここで照会する block cloning API を持たない）とネットワークパスは
`unverified_address_space` / `shared_blocks_exact=false` で baseline を使い、
ネットワークパスでは FSCTL を呼び出しません。それ以外の Btrfs profile や
optional / unknown のファイルシステムも baseline を使います。SquashFS の
重複除去や NTFS の dedup のように内部で共有し得るものも optional として
扱います。走査中の Btrfs balance、Windows ReFS スナップショット、外部 dedupe
による extent の移動は検出しないため、exact は安定したスナップショットに対する
値です。extent を判定できないファイル、未対応の extent、資源上限の超過を含む
namespace は `own_alloc` 合計の baseline に戻り、
`shared_blocks_baseline=true` になります。ファイルシステム種別や割当サイズ
自体を取得できない場合は `shared_blocks_once` が null となり、「判定不能」と
して表示されます。
スキャン外の clone / snapshot は対象に含めません。ノード単位の `shared_once`
は共有範囲をパス順で最初のファイルへ配賦するため、走査対象の外や後続の
サブツリーと共有している場合、そのサブツリーの値は自身の `allocated` より
小さくなることがあります。サブツリー内だけの dedup ではありません。
Windows のハードリンクはこの配賦の前に1回だけ計上されます。exFAT / FAT32 は
共有ブロックの仕組みを持たないため、exact で `shared_once` は `allocated` と
等しくなります。

## 6. ファイルシステム境界

- `-x` / `--one-file-system` は、ルートと同じボリュームだけを走査します。
- `--local-only` は、dskr が判定できるネットワークファイルシステムを走査
  しません。判定は OS 依存で完全ではありません。
- 走査しないと決めたディレクトリは `blocked` として表示され、サイズは 0 です。
- ルートのボリュームIDを取得できない場合、境界判定は安全側で制限され、
  エラー一覧に記録されます。

## 7. 除外・上限・中止

次の条件は「エラー」ではなく、意図的な除外・制限です。

- 隠しファイル・システムファイル (`--exclude-hidden`)
- `--exclude` に一致する項目
- `--min-size` 未満のファイル
- `--max-depth` より深い項目
- `--max-nodes` を超えた項目

`--max-depth` / `--max-nodes` で省略が発生した場合は `truncated` が立ちます。
走査を中止した場合は `cancelled` が立ち、途中までの結果を表示します。

## 8. エラーと不完全な結果

次のような場合は、取得できなかった項目をエラーとして記録します。

- ディレクトリを開けない
- ディレクトリの列挙中に I/O エラーが発生した
- ファイル種別・メタデータを取得できない
- `--follow-links` のリンク先を取得できない
- 割当サイズを取得できない

`error_count > 0` のとき、dskr は結果を「不完全」として扱います。
テキスト / Markdown / HTML には警告を表示し、JSON では `incomplete` が
`true` になります。

エラー一覧はメモリ保護のため最大 1000 件まで保持します。全体のエラー数が
それを超える場合は、JSON の `errors_truncated` が `true` になります。

## 9. mtime

更新日時を取得できない場合は、UI では `-`、JSON では `null` になります。
0 (1970年) として扱いません。

## 10. du との比較

同じディレクトリでも、次の違いにより `du` と一致しないことがあります。

| 項目 | `du` | dskr |
|---|---|---|
| ディレクトリ自身のブロック | 含む | 含まない |
| ハードリンクの allocated | 重複排除する | 重複排除する |
| ハードリンクの logical | 通常は重複排除 | パスごとに加算 |
| スパースファイル | `st_blocks` を使う | `st_blocks` を使う |
| シンボリックリンク | 既定では辿らない | 既定では辿らない |
| ファイルシステム境界 | `-x` で制限 | `-x` で制限 |
| clone / reflink | ツール・FS依存 | 共有ブロックを判定しない |

`--metric logical` と `du --apparent-size` を比較する場合も、
ディレクトリの扱いとハードリンクの logical の扱いが異なります。

## 11. 出力ごとの状態フィールドと JSON / CSV スキーマ

JSON の例:

```json
{
  "schema_version": 5,
  "dskr_version": "0.7.10",
  "generated_at": "2026-11-25T00:30:04.357Z",
  "root": "\\\\fileserver\\share",
  "root_kind": "unc",
  "volume": null,
  "profile": "network",
  "metric": "logical",
  "allocated_collected": false,
  "cancelled": false,
  "truncated": false,
  "incomplete": true,
  "errors_truncated": false,
  "blocked_folders": 0,
  "shared_blocks": false,
  "shared_blocks_once": null,
  "shared_blocks_exact": false,
  "shared_blocks_baseline": false,
  "shared_blocks_status": ["disabled"],
  "stats": { "entries": 4, "dirs": 3, "errors": 1, "elapsed_ms": 51, "threads": 12 },
  "options": { "load": "normal", "...": "..." },
  "errors": [ { "path": "...", "code": "read_dir_failed" } ],
  "tree": { "name": "…", "type": "dir", "allocated": 0, "logical": 0, "files": 0, "dirs": 0, "children": [ … ] }
}
```

`tree` の `type` は `dir` / `file` / `other` (リンク・特殊ファイル) /
`blocked` (`-x` や `--local-only` で走査しないフォルダ。中身は集計されない)
のいずれかです。

`incomplete` は、権限不足や列挙中エラーなどで取得できなかった項目があること
を示します。`errors_truncated` は、エラー一覧が上限 (1000件) を超えて省略
されていることを示します。`allocated_collected` が false のとき、`allocated`
は実際の割当サイズではありません (Windows のネットワークプロファイルなど)。
`mtime` は取得できない場合 `null` になります。JSON の `generated_at` は
常に UTC の ISO-8601 で、text / Markdown / HTML レポートはローカルタイムゾーンと
OS の地域設定の日時形式で生成日時を表示します。`truncated` は `--max-depth` や
`--max-nodes` などの走査上限でノードの子が省略されたこと、`cancelled` は走査が
中止されたことを示します。`schema_version` は JSON / CSV
の公開スキーマのバージョン、`blocked_folders` は `-x` / `--local-only` で
対象外にしたフォルダ数です。`volume` はネットワークパスやボリューム情報を
取得できない場合 `null`、ローカルの場合は `filesystem` (文字列または `null`)、
`total_bytes` (数値または `null`)、`available_bytes` (数値または `null`) を
持つオブジェクトです。text / Markdown / HTML レポートにもローカルの
ファイルシステムと空き容量を表示し、TUI では走査後にヘッダへ表示します。
`options` は情報提供用で、キーは安定した
スキーマではありません。隠しファイル / フォルダは既定でツリーに含まれ、各ノードに隠し
属性は付きません。出力自体に含めたくない場合は `--exclude-hidden` を
指定してください。

`errors[]` の各要素は `path` と `code` を持ちます。`code` は dskr が割り当てた
固定の reason code (英語のスネークケース) で、OS のエラーコードやエラーメッセージ
とは別物です。スキーマ 5 (値域はスキーマ 4 と同じ) の `code` の値域は次のとおりです。

| code | 意味 |
|---|---|
| `read_dir_failed` | ディレクトリの列挙を開始できなかった |
| `readdir_iter_failed` | ディレクトリ列挙中にエラーが発生した |
| `file_type_failed` | エントリの種別を取得できなかった |
| `metadata_failed` | エントリのメタデータを取得できなかった |
| `link_target_failed` | リンク先のメタデータを取得できなかった |
| `allocated_unavailable` | 割当サイズを取得できず、見かけのサイズで代替した |
| `root_volume_unavailable` | ルートのボリュームを取得できず、`-x` / `--local-only` の境界判定を適用できない |
| `worker_spawn_failed` | ワーカースレッドを作成できなかった |
| `worker_panicked` | 走査ワーカーが異常終了した |

スキーマ履歴: 1 (0.5.x まで) は `errors[]` が `path` + `message`、2 からは
`path` + `code`、4 で共有ブロックのフィールドと CSV 列を追加、5 で JSON に
ルートの `volume` オブジェクトを追加しました (CSV 列は不変。3 は設計ドラフト用に
予約)。消費者は `schema_version` を読んで未知の値を未知の schema として扱ってください。

CSV ヘッダ:
`path,is_dir,allocated,logical,file_count,dir_count,error_count,truncated,cancelled,scan_truncated,scan_errors,allocated_collected,scan_blocked,schema_version,shared_once,shared_blocks_exact,shared_blocks_baseline`

- `scan_blocked` はスキャン全体の対象外フォルダ数、`schema_version` は公開
  スキーマのバージョンです。JSON と CSV で同じ番号を共有します
- パス区切りは実行 OS のネイティブ表記です
- 各 CSV 行には、スキャン全体の状態として `cancelled` / `scan_truncated` /
  `scan_errors` / `allocated_collected` / `scan_blocked` / `schema_version`
  も入ります

## 12. 精度に関する既知の制約

- APFS クローンの共有ブロックは重複排除しません。Btrfs / XFS reflink と
  Windows ローカル ReFS のブロック クローンは `--shared-blocks` 指定時だけ
  重複排除します (Btrfs は検証済み profile のみ、Windows NTFS / ネットワークは
  baseline)。
- ディレクトリ自身の割当ブロックは合計に含めません。
- ハードリンクの logical はパスごとに加算します。
- Windows ネットワークでは allocated を取得しません。
- 走査中にファイルが変更された場合、結果は各メタデータ取得時点の
  スナップショットです。
- ファイルシステムや OS が報告するメタデータの精度を超えることはできません。

## 13. 0.3.0 の決定事項

以下は 0.3.0 時点の仕様として確定します。

| 項目 | 決定 |
|---|---|
| ディレクトリ自身の割当ブロック | 合計に含めない |
| APFS クローン / Btrfs・XFS reflink | 共有ブロックの重複排除をしない |
| ハードリンクの allocated | 実体ごとに1回 |
| ハードリンクの logical | パスごとに加算 |
| `--follow-links` で辿ったリンクの削除 | 拒否する |
| Windows ネットワークの allocated | 取得しない (`allocated_collected=false`) |

これらの変更は、数値の意味が変わるため、将来変更する場合はマイナーバージョン
アップとして扱います。

> この表は 0.3.0 時点の履歴です。現在は Windows 11 のローカル NTFS / ReFS で、
> `--follow-links` で辿ったリンクノードもリンク自身だけを削除できます。
> Windows 以外では 0.3.0 と同じく拒否します。詳細は「15. 削除時の同一性検証」を
> 参照してください。

## 14. 0.4.0 の変更

- JSON / CSV の出力処理を反復化しました。出力順・スキーマは変わりません。
- ハードリンクの allocated は、ルートからのパス順で決定的な代表パスへ集約します。
  全体合計は変わりませんが、フォルダ別の allocated の計上先が変わる場合があります。
- TUI 削除の失敗系・部分削除・走査中・ルート拒否の回帰テストを追加しました。
- ベンチマークで gdu / dua / ncdu を任意比較できるようにしました。
  外部ツールは同梱せず、自動インストールもしません。

## 15. 削除時の同一性検証

TUI で `--allow-delete` を指定した場合、走査時に各ノードのファイル ID を
記録し、削除直前に再取得して照合します。

- Unix は `(device, inode)`、Windows は `(volume serial, file index)` を使います。
- リンク・ジャンクションはリンク自身の ID を記録し、リンク先の ID とは
  比較しません。削除するのもリンク自身だけです。走査時のリンク種別も保持し、
  ID が再利用されてもリンク ⇔ 通常ファイルの種類変更を拒否します。
- ファイル ID の収集は `--allow-delete` 時だけ行います。通常の TUI 走査と
  ヘッドレス出力では収集しません。ID とリンク種別はノードごとに保持するため、
  `--allow-delete` では 100 万ノードあたり約 17 MiB の追加メモリを使います。
- 次の場合は削除を拒否します。エラーはそれぞれ区別して表示します。
  - 走査時にファイル ID を取得できなかった
  - 削除時にファイル ID を取得できなかった
  - 走査時と削除時のファイル ID が一致しなかった
- ネットワークプロファイル (`--profile network`、Windows の UNC /
  ネットワークドライブ) では、`--allow-delete` を指定してもファイル ID を
  収集しません。ルート・ディレクトリ・ファイル・リンクのすべてが
  `UNKNOWN` になり、削除を拒否します。追加のネットワーク往復と、
  サーバ依存で不安定な ID を避けるためです。Windows のネットワークパスは
  `--profile local` を明示しても同様です。
- Unix / macOS では、ルートがローカルFSでも配下のマウント境界を検出します。
  子の `st_dev` が親と異なる場合にそのファイルシステムを分類し、ネットワーク
  FS 配下ではルート・ディレクトリ・ファイル・リンクの ID を収集しません。
  ネットワークFS配下では、さらに内側にローカルマウントがあっても ID 収集を
  再許可しません。
- `st_dev` はマウントポイントの一意な識別子ではなく、ファイルシステム分類の
  キャッシュキーとしてのみ使います。bind mount など複数のマウントポイントが
  同じ `st_dev` を共有する場合、同じファイルシステム実体なので分類も共有します。
  同じ `st_dev` の分類は最初に確定した `FsInfo`（`class` と
  `local_only_network` の組）をスキャン中使い続けます。
- Linux は `statfs().f_type` のネットワーク一覧とローカルFSホワイトリストで
  分類します。ローカルのブロックデバイスを裏付けとする FUSE (ntfs-3g など) は
  ローカルとして扱います。sshfs / rclone などのネットワーク FUSE と autofs は
  `Unknown` として削除を拒否します。macOS は明確なネットワーク名を先に判定し、
  次に macFUSE / osxfuse を source で判定 (`/dev/*` はローカル、それ以外は
  `Unknown`)、次に `MNT_LOCAL`、最後に `Unknown` とします。種別だけでは判断
  できない FS は `Unknown` として削除を拒否します。
- マウントポイントであるディレクトリは、OS の削除 API を呼ぶ前に拒否します。
  親ディレクトリが書き込み不可でも理由が一定になります。Unix では、マウントが
  読み取り専用を報告する場合に専用の理由で削除前に拒否します。Linux は
  読み取り専用の bind mount も検出します。Windows はローカルボリュームを
  削除前に確認し、UNC / ネットワークドライブは確認せず書き込み保護のエラーを
  同じ理由に写像します。
- `--local-only` は既存のネットワーク判定を別に保持します。ネットワーク FUSE /
  9p / autofs は従来どおり除外し、ローカルのブロックデバイス上の FUSE は走査
  対象にします。ネットワーク FUSE は ID 収集では `Unknown` として扱います。
- iSCSI / NBD / Ceph RBD などのネットワーク経由のブロックデバイスは、OS から
  はローカルファイルシステムに見えます。この分類では判別できないため、
  走査も削除もローカルとして扱われます。
- ID を返さない特殊なファイルシステムでも `UNKNOWN` として扱い、削除を
  拒否します。

### 再帰削除（0.7.0）

`--allow-delete` と `--allow-recursive-delete` の両方を指定した場合、TUI で
`delete` と入力すると非空フォルダを再帰削除できます。この経路は OS 標準の
`std::fs::remove_dir_all` に委ね、上記の FileId 検証は行いません。

- Unix はマウントを越えてマウント先の内容も削除し得ます。マウントポイント
  自体の削除に失敗しても、内部データは削除済みの可能性があります。
  走査順により内容が残る場合があります。
- Windows は現在の実装で reparse point のリンク自体を削除し、ターゲットの
  内容は削除しません。
- root / 管理者権限、既存の保護パス、symlink / reparse 起点、マウントポイント
  起点、走査ルートは拒否します。Windows の管理者権限を判定できない場合は、
  非管理者として黙って扱わず、確認画面に警告を表示します。
- Linux では `statx` の mount ID でマウントポイント起点を判定し、取得できない
  場合は `st_dev` にフォールバックします。
- 読み取り専用ファイルシステム上の対象は、Unix ではマウントが報告する範囲で
  `remove_dir_all` の前に拒否します。Windows はローカルの読み取り専用
  ボリュームを拒否し、ネットワークパスは OS のエラーに委ねます。
- ネットワーク / `Unknown` とフィルタ走査は警告付きで許可します。
- Windows 11 のローカル NTFS / ReFS では、`remove_dir_all` により読み取り
  専用ファイルも削除できます。exFAT / FAT32 では、読み取り専用ファイルを
  含む再帰削除がアクセス拒否で失敗し、読み取り専用ファイルが残ることが
  あります。2026-12-17 に検証したリモート SMB の NTFS / ReFS 共有では、
  読み取り専用ファイルを含む再帰削除がアクセス拒否 (os error 5) で失敗し、
  読み取り専用ファイルとディレクトリの内容が残りました。dskr は属性を
  変更しないため、既知の制限として扱います。Windows のネットワーク共有では、
  再帰削除の確認画面がこの制限を警告し、PermissionDenied の失敗には
  SMB / 読み取り専用ファイルの補足を表示します。
- 子要素の FileId 照合は行いません。確認から実行までの間に対象が差し替わる
  可能性があります。
- 部分削除の可能性があります。進捗表示と中止は提供しません。
- 成功・失敗にかかわらず再スキャンします。再スキャン中は削除前のツリーを
  表示しません。ルートの再スキャンに失敗した場合はツリーをクリアしたままに
  し、最新として扱いません。

### Windows 11 のハンドルベース削除

Windows 11 のローカル NTFS / ReFS / exFAT / FAT32 上の通常ファイルは、
`CreateFileW` で削除用ハンドルを開き、同じハンドルで以下を検証してから
`SetFileInformationByHandle(FileDispositionInfo)` を実行します。

- 走査時と同じ取得源の FileId と一致: 128-bit `FILE_ID_INFO`
  (`WindowsFileId128`) または取得源付き 64-bit file index
  (`WindowsFileIndex64`)。ローカル ReFS は `WindowsFileId128` を必須とし、
  64-bit のみの ID は拒否します。exFAT / FAT32 は取得源付き 64-bit を使います
- ディレクトリ属性がない
- 再解析ポイント属性がない
- `FILE_ATTRIBUTE_READONLY` がない
- `nNumberOfLinks == 1`
- ファイルシステム名がローカルでは `NTFS` / `ReFS` / `exFAT` / `FAT32`。ネットワークでは
  `NTFS` のみ許可し、ネットワーク ReFS / exFAT / FAT32 共有は拒否します

ハンドルは次の条件で開きます。

- `DELETE | FILE_READ_ATTRIBUTES`
- `FILE_SHARE_READ | FILE_SHARE_WRITE`
- `FILE_FLAG_OPEN_REPARSE_POINT`
- `FILE_FLAG_BACKUP_SEMANTICS` なし
- `FILE_FLAG_DELETE_ON_CLOSE` なし

ローカルパスでは削除用ハンドルを開く前にボリュームが読み取り専用かを確認し、
読み取り専用の場合は `ReadOnlyFilesystem` で拒否します。拡張長表記のローカル
パス (`\\?\C:\...`) はボリューム確認用に通常表記へ戻し、UNC / ネットワーク
パスはローカルのボリューム確認を省略します。disposition が
`ERROR_WRITE_PROTECT` を返した場合も `ReadOnlyFilesystem` として扱います。

ハンドル取得、情報取得、検証、disposition のいずれかが失敗した場合は削除を
拒否し、path-based 削除へフォールバックしません。disposition 成功後の
`CloseHandle` 失敗は、削除指示成功・ハンドル解放状態不明として区別します。

`CloseHandle` 成功後も、対象パスを `symlink_metadata` で再確認します。
`NotFound` のときだけ削除完了とし、次の場合は `Unknown` とします。

- 同じ FileId が残っている (他のハンドルが開いている pending delete を含む)
- 別の FileId に置き換わっている
- FileId を取得できない
- 対象の種類が変わっている
- Access Denied / Sharing Violation など、状態を確定できない

これは pending delete を成功として扱わないための best-effort 確認であり、
TOCTOU を完全には排除しません。

通常ファイル経路は、ハードリンク、読み取り専用、リンク / 再解析ポイント、
ディレクトリ、非対応ファイルシステムを対象外とします。ローカル ReFS は
128-bit FileId 検証、ローカル exFAT / FAT32 は取得源付き 64-bit file index で
対応します。ネットワーク ReFS / exFAT / FAT32 は `UnsupportedFs` として拒否します。
Windows 10 は未検証です。ローカルの空ディレクトリも NTFS / ReFS / exFAT / FAT32 では
同じハンドルで削除します。それ以外のローカルファイルシステムと Windows 以外の
リンクは従来の path-based 経路を維持します。
UNC / ネットワーク NTFS 共有は `--allow-network-delete` 指定時だけ同じ
ハンドル経路で検証します（§22 参照）。

### Windows 11 のリンク / ジャンクションのハンドルベース削除

Windows 11 のローカル NTFS / ReFS 上のファイルシンボリックリンク、
ディレクトリシンボリックリンク、ジャンクションは、リンク自身の削除用
ハンドルを開き、同じハンドルで検証してから
`SetFileInformationByHandle(FileDispositionInfo)` を実行します。リンク先は
開きません。

ハンドルは次の条件で開きます。

- `DELETE | FILE_READ_ATTRIBUTES`
- `FILE_SHARE_READ | FILE_SHARE_WRITE`
- `FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS`
- `FILE_FLAG_DELETE_ON_CLOSE` なし

ローカルの読み取り専用ボリューム事前確認と `ERROR_WRITE_PROTECT` の対応付けは
リンクにも適用します。確認にはリンクの親ディレクトリを使います。

同じハンドルで以下を検証します。

- 走査時と同じ取得源の FileId と一致 (128-bit `FILE_ID_INFO` または
  取得源付き 64-bit file index。ローカル ReFS は 128-bit 必須)
- `FILE_ATTRIBUTE_REPARSE_POINT` がある
- 再解析タグと `FILE_ATTRIBUTE_DIRECTORY` の組み合わせが次のいずれか
  - `IO_REPARSE_TAG_SYMLINK` + DIRECTORY なし (ファイルシンボリックリンク)
  - `IO_REPARSE_TAG_SYMLINK` + DIRECTORY あり (ディレクトリシンボリックリンク)
  - `IO_REPARSE_TAG_MOUNT_POINT` + DIRECTORY あり (ジャンクション)
- `FILE_ATTRIBUTE_READONLY` がない
- `nNumberOfLinks == 1`
- ファイルシステム名が `NTFS` または `ReFS` (ローカルのみ。ネットワーク共有の
  リンク削除は SMB ReFS を含めて許可しません)
- `--follow-links` で `File` / `Dir` として記録されたリンクは、走査時の種別と
  `FILE_ATTRIBUTE_DIRECTORY` が一致する (`NodeKind::Other` のリンクは
  ファイルリンク / ディレクトリリンク / ジャンクションのいずれかを許可)

`IO_REPARSE_TAG_SYMLINK` / `IO_REPARSE_TAG_MOUNT_POINT` 以外のタグ、
DIRECTORY 属性が一致しない組み合わせ、ハードリンク数が 1 でないリンク、
READONLY のリンク、非対応ファイルシステム上のリンク (ネットワーク ReFS を含む)
は拒否します。OneDrive プレースホルダ等の未知の再解析ポイントも拒否します。

ハンドル取得、情報取得、検証、disposition のいずれかが失敗した場合は削除を
拒否し、`DeleteFileW` / `RemoveDirectoryW` などの path-based 削除へ
フォールバックしません。disposition 成功後の `CloseHandle` 失敗は、
削除指示成功・ハンドル解放状態不明として区別します。

リンク / ジャンクションも、`CloseHandle` 成功後に対象のリンク自身のパスを
再確認します。`NotFound` のときだけ削除完了とし、リンクが残る場合や状態を
確定できない場合は `Unknown` とします。リンク先の実データは削除しません。
この確認は best-effort であり、TOCTOU を完全には排除しません。

`IO_REPARSE_TAG_MOUNT_POINT` は DIRECTORY 属性ありのジャンクションとして
扱います。ボリューム マウント ポイントは個別に検証していません。削除するのは
再解析ポイント自身で、リンク先のボリュームや内容は削除しません。

ローカル ReFS のリンク削除（ファイル / ディレクトリ symlink、切れた symlink、
ジャンクション）は Windows 11 で検証済みです。Windows 10、FAT / exFAT は
リンク削除では未検証です。UNC / ネットワーク共有ではリンクノードを削除しません。
Windows のリンクとして記録されていない特殊ファイルは、従来の path-based 経路を
維持します。

### 通常のディレクトリ削除の範囲

`--allow-recursive-delete` を指定しない場合、通常ディレクトリの再帰削除は
行いません。削除できるのは空のディレクトリだけです。`fs::remove_dir`
(Unix の `rmdir` / Windows の `RemoveDirectoryW`) を使い、`remove_dir_all`
は使いません。

- 空でないディレクトリ、除外項目（`--exclude-hidden` など）・走査上限外の
  項目を含むディレクトリは削除しません。表示されていなくても、ファイル
  システム上に項目があれば削除は失敗し、何も削除されません。
- マウントポイントは `EBUSY` などで削除に失敗します。マウントポイントを
  含むディレクトリは非空のため削除されません。これにより、スキャン時に
  見えていないマウントや別ボリュームへ削除範囲が広がりません。
- `--follow-links` でリンク経由で到達した子孫は削除しません。リンク自身の
  削除は、既存の検証済み経路 (Windows 11 / ローカル NTFS・ReFS のリンク、
  Unix の空リンク) だけを許可します。
- OS のルート、システムディレクトリ、ホームディレクトリ本体などの保護パスは
  削除しません。保護範囲は Exact (そのパス自身) と Subtree (配下すべて) を
  区別します。

`--allow-recursive-delete` を指定した場合は、通常削除の制限ではなく、上記の
再帰削除の規則が適用されます。特に Unix ではマウントを越え、フィルタで
非表示の項目も削除されます。

### 残存する TOCTOU リスク

ファイル ID の検証と実際の削除は別の操作です。検証後、削除するまでの間に
対象が置き換わる可能性は完全には排除できません。

Windows 11 のローカル NTFS / ReFS の通常ファイルとリンク / ジャンクションでは、
`CreateFileW` で開いた同一ハンドルに対して ID 検証と
`SetFileInformationByHandle` を行うため、開いた後のパス再解決による
置き換えは防げます。ただし、走査時からハンドルを開くまでの間に FileId が
再利用された場合は、ID の一致だけでは検出できません。

Unix には移植性のある「ID を比較してから同じ対象を原子的に unlink する」
API がありません。Windows のディレクトリ・リンクとして記録されていない
特殊ファイルもパスベースです。これらは検証直後に削除することで競合窓を
最小化しています。通常削除は `remove_dir_all` を使わないため、マウント越境は
再帰削除固有のリスクです（上記参照）。

`--follow-links` のリンク祖先は、走査時の記録と削除時の祖先検査の両方で
拒否します。ただし、祖先検査と `unlink` / `rmdir` の間に対象や祖先が
置き換わる競合は完全には排除できません。通常のディレクトリ削除は空のみなので
再帰的な越境は起きませんが、ファイル削除では同じ inode へのパス差し替えを
検出できない場合があります。走査ルートのパス自体に含まれる中間リンクは、
利用者が指定したパスとして扱います。再帰削除では子要素の同一性を再検証しません。

通常削除は 1 つの対象を削除するため、複数対象の一部削除は発生しません。
再帰削除では上記のとおり部分削除が起こり得ます。状態不明は Windows の
`CloseHandle` 失敗や pending delete などで発生し得ます。

また、OS が削除直後に同じ inode / file index を再利用した場合、ID の比較だけでは
新しいファイルと元のファイルを区別できません。リンク種別やファイル種別が変わった
場合は種類チェックで拒否しますが、同じ種類のファイルへ置き換わり、かつ ID が
再利用された場合は検出できない残存リスクがあります。

ファイルシステムの分類は走査時点の `statfs` と `st_dev` に基づきます。走査中に
マウントが追加・削除・差し替えられた場合、その後の分類は走査開始時と異なる
可能性があります。通常削除ではファイル ID を再検証するため、別の実体へ
置き換わっていれば拒否されますが、再帰削除ではこの検証を行いません。
走査中のマウント変更自体を検出するものでもありません。

## 16. 深い階層の JSON / CSV 出力

JSON / CSV は再帰ではなく明示的なスタックで preorder 出力します。ノード数に
比例したメモリで動作し、階層の深さによるスタックオーバーフローは起きません。

- JSON の `tree` は親ノードの `children` 配列に子を格納します。
- `children` 配列の兄弟の並びは走査時の登録順です。テキスト / TUI の表示は
  サイズ順にソートされます。ディレクトリ内のエントリ数が一定を超えると
  途中で登録されるため、兄弟順を安定した仕様として依存しないでください。
- CSV はヘッダーに続き、ルート、子の順で 1 行 1 ノードを出力します。
- CSV の `path` はルートからのフルパスです。パス構築には再利用する 1 本の
  バッファを使い、行ごとの `join` による再確保を避けています。出力内容は
  従来と同一です。
- JSON は型付き構造体で全体を再解析し、型・親子関係・兄弟順・特殊文字・
  `incomplete` / `errors_truncated` を検証しています。10,000 階層は専用の
  64 MiB スタックで完全パースし、最深ノードへの到達も検証しています。
- CSV は行数と最深パスを検証しています。
- 深い階層では CSV の各行が長くなるため、出力サイズは
  `ノード数 × 深さ` のオーダーになり得ます。これは出力形式上の性質です。
- ファイル名が UTF-8 でない場合、JSON / CSV では `to_string_lossy` により
  置換文字を含む表現になります。パス自体は OS 上では変更しません。

## 17. 0.5.0 の変更

- TUI の削除前に、走査時のファイル ID とリンク種別を再検証するようにしました。
  置き換え・ID 取得失敗・種類変更は削除を拒否します。
- ディレクトリ削除はディレクトリ自身の ID のみを検証し、中身は削除実行時点の
  状態を削除する仕様を明記しました。
- JSON / CSV の深い階層テストを強化し、10,000 階層の JSON 再読込と
  CSV の行数・最深パスを検証しました。
- CSV のパス構築を再利用バッファに変更しました。出力内容は変わりません。
- Linux 向け tar.gz / .deb / .rpm と macOS universal2 のダウンロード配布
  パッケージを追加しました。ディストリビューションの公式リポジトリ向けでは
  ありません。
- 配布パッケージに musl libc / Rust 標準ライブラリのライセンス通知を追加しました。

## 18. 0.5.1 の変更

- ファイルシステム分類を強化し、ネットワークマウントや不明なファイルシステム上で
  ファイル識別情報を収集しないようにしました。
- Windows 11 / ローカル NTFS の通常ファイル削除を、同一ハンドルで検証してから
  `SetFileInformationByHandle(FileDispositionInfo)` を設定する方式に変更しました。
- Windows 11 / ローカル NTFS のファイルシンボリックリンク、ディレクトリ
  シンボリックリンク、ジャンクション削除も、リンク自身の同一ハンドルで検証する
  方式に変更しました。リンク先は開かず、削除しません。
- 削除対象の FileId・ボリューム・再解析タグ・DIRECTORY 属性・READONLY・
  ハードリンク数・ファイルシステムを検証し、対象を安全に確認できない場合は
  削除を拒否します。
- Windows のハンドルベース削除に失敗した場合、`DeleteFileW` /
  `RemoveDirectoryW` などの path-based 削除へフォールバックしません。
- `--follow-links` で記録された Windows のリンクノードは、リンク先ではなく
  リンク自身を削除するようにしました。
- Windows 11 / ローカル NTFS 以外の環境、Windows 10、ReFS、FAT、exFAT、
  UNC、通常ディレクトリの再帰削除、未対応の再解析ポイントは対象外です。

## 19. 0.5.2 の削除安全性強化

- 通常ディレクトリの再帰削除を停止し、空ディレクトリのみ削除するようにしました。
- Unix / Windows の通常ディレクトリで `remove_dir_all` を使わないようにしました。
- `--follow-links` のリンク経由の子孫削除を拒否するようにしました。
- OS のルート、システムディレクトリ、ホームディレクトリ本体などの保護パスを
  追加しました。ホーム配下の通常ファイルやプロジェクトは削除できます。
- 削除結果を「拒否」「失敗」「一部削除」「状態不明」に区別するようにしました。
- Windows のハンドルベース削除で、`CloseHandle` 後に pending delete を
  best-effort で検出し、削除完了を確認できない場合は `Unknown` として扱う
  ようにしました。`Unknown` ではツリーを detach せず、自動再試行しません。
- UNC / ネットワーク / Unknown の削除拒否を維持しています。
- 走査ルートがシンボリックリンク / ジャンクションの場合は `--allow-delete` を
  無効化します。
- pending delete の検出は `CloseHandle` 後の事後確認による best-effort であり、
  TOCTOU を完全には排除しません。
- 検証: ローカルの fmt / clippy / test / MSRV 1.85。Linux の tmpfs / bind mount
  を用意したテストで、マウント境界を越えないことを確認。
- Windows 11 Home 25H2 (10.0.26200) / NTFS で、非管理者・管理者の両方で
  25 PASS、0 FAIL、4 SKIP。pending delete（通常ファイル、file symlink、
  directory symlink、junction）を `Unknown` として扱い、ツリーを detach
  しないことを確認しました。
- 修正前の管理者環境では 21 PASS / 1 FAIL / 4 SKIP で pending delete を
  確認していました。
- macOS 実機検証は未実施です。
- CI: Run `46108609825` 成功 (Linux / macOS / Windows、MSRV、パッケージ、
  Linux マウントテスト)。Windows の pending delete テストも成功しました。

## 20. 0.7.7 の削除安全性（Phase 0〜2）

- 識別情報の「取得可能性」（API が値を返したか）と「信頼」（同一性の根拠に
  使ってよいか）を分離しました。値を取得できただけでは削除を許可しません。
- 能力モデルを導入し、ネットワーク / `Unknown` の削除は無効のまま維持して
  います。通常削除の入口で能力を再確認し、Unix は削除時にファイルシステムを
  再分類します。
- Windows のハンドルベース削除とパスベースのディレクトリ削除の確認は、新しい
  `FILE_READ_ATTRIBUTES` ハンドルで行います。`ERROR_FILE_NOT_FOUND` だけを
  削除完了とし、`ERROR_PATH_NOT_FOUND` は状態不明、アクセス拒否 / 共有違反 /
  ロック違反 / 同じ FileId の残存は「保留中」として扱います。成功とは表示
  しません。
- 走査時に記録した親ディレクトリの FileId を削除時に照合します。Windows は
  親をハンドルで開き、ディレクトリでない場合や再解析ポイントの場合は拒否
  します。Unix は `symlink_metadata` によるベストエフォートです。親 ID を
  取得できない場合も拒否します。
- 親の照合は検出であり、パス解決の束縛ではありません。親照合後に対象を
  再オープンするまでの置換競合は残ります。相対オープンによる束縛は今後の
  課題です。
- Windows ローカル exFAT / FAT32 の空ディレクトリ削除は VHDX で検証済みです。
  FileId が取得でき、親 ID 付き削除は成功し、通常ファイル削除は拒否されました。
  Windows 11 ローカル ReFS の VHDX（4096 bytes/cluster）でも、64-bit FileId が
  利用可能で安定し、親 ID 付き空ディレクトリ削除は成功、誤った親 ID は拒否、
  通常ファイル削除は拒否（`unsupported_fs`）、入れ子の再帰削除は成功、
  読み取り専用ファイルを含む再帰削除も成功しました。ReFS の割当サイズは OS の
  `AllocationSize` で、1 クラスタ以下は 8 バイト境界、それ以上はクラスタ境界に
  丸められます。非 NTFS の TUI 削除、SMB / NFS、ネットワーク削除は未検証
  または対象外です（§22 の ReFS SMB を除く）。
- Windows ローカル NTFS の通常ファイル / リンク削除はハンドルベースのままで、
  path-based 削除へのフォールバックは行いません。
- 検証: `cargo test` (単体 349 件 + 統合テスト)、fmt、clippy lib/bins。
  非 NTFS の VHDX 再実行は `PASS: 6 FAIL: 0 SKIP: 1` で、各ファイルシステムの
  ボリュームテスト 9 / 9、Windows ハーネスの非 SKIP 33 / 33 が成功しました。

## 21. 0.7.7 の能力スコープと対象単位 UI（Phase G）

- `--profile network` は性能設定です。ローカルルートの ID 収集や削除を
  それだけで無効にしません。実際のネットワークルート（Windows の UNC /
  ネットワークドライブ）と、Unix のボリューム単位 `FsClass` 分類で削除能力を
  決めます。
- アプリは削除時に `DeleteCapabilities::for_target` を評価し、対象単位で
  拒否します。実際のネットワークパスは `NetworkRoot`、未知 / 未検証の
  ファイルシステムは `CapabilityUnavailable` として扱います。
- セッション全体の `delete_blocked_reason` は、ルートリンクとルートの `..`
  だけに残します。ネットワークプロファイルでは使いません。
- TUI は対象単位の理由を表示し、確認操作で上書きできません。
- Tree にはまだノード単位の能力を保存していません。現状は削除時のパス
  ベース判定です。Tree 側のスコープキャッシュは、ネットワークプロファイルを
  有効化する段階まで延期します。
- ネットワーク削除は既定では無効です。明示的な opt-in は §22 を参照して
  ください。
- 検証: 単体 354 件 + 統合テスト、fmt、clippy lib/bins。

## 22. 0.7.7 のサーバー委任ネットワーク削除（Phase I）

- `--allow-network-delete`（`--allow-delete` が必要）は、Windows の UNC /
  ネットワークドライブで通常ファイル / 空フォルダ削除を明示的に許可する
  opt-in です。指定がない場合、ネットワーク削除は拒否したままにし、
  ネットワークルートの ID 収集も行いません。
- 信頼状態は `IdentityTrust::ServerEnforced` です。既存の NTFS /
  読み取り専用 / ハードリンクの検証は、開いたハンドルに対して引き続き
  行います。`LocalVerified` との違いは、読み取り専用属性を返さない共有で、
  サーバー側 ACL に従って続行できる点です。
- 削除前に対象を削除用ハンドルで開き、同一ハンドルで FileId・種別・属性・
  ハードリンク数・ファイルシステムを再検証します。そのハンドルで
  disposition を設定し、`CloseHandle` 後に改めて参照して対象が消えていることを
  確認します。path-based 削除へはフォールバックしません。
- ネットワーク共有ではリンク / reparse point のノードを削除しません。
- Windows のネットワークパスでは、FS 名を取得できる非 NTFS ファイル
  システムの通常ファイル / 空ディレクトリ削除を `UnsupportedFs` で拒否します。
  FS 名を取得できない場合は `CapabilityUnavailable` で拒否します。
  path-based 削除へのフォールバックは行いません。
- Unix のネットワークファイルシステム（NFS、SMB マウントなど）は引き続き
  拒否します。opt-in は Windows のネットワークパスだけに適用します。検証は
  SMB 共有で行い、その他の Windows リダイレクタは同じ検証を使いますが未検証
  です。
- 確認画面には、読み取り専用属性を確認できない場合があり、サーバーの権限に
  従うことを警告として表示します。
- Tree にはまだノード単位の能力を保存しておらず、削除時のパスベース判定です。
- 検証: 単体 360 件 + 統合テスト、fmt、clippy lib/bins。SMB 削除プローブ
  （`docs/verification/windows.md`）で、走査による FileId / 親 FileId の収集、
  公開削除経路の opt-in あり / なし、通常ファイル、空ディレクトリ、
  非空ディレクトリの拒否、読み取り専用の扱いを OMV / Samba / Btrfs と
  Windows NTFS の共有で確認しました。DOS 属性を公開する共有では読み取り専用
  ファイルを拒否し、公開しない Samba 共有では属性を観測できないため
  サーバー委任として扱いました。追加で SMB 3 共有すべてで共有違反が
  `handle_unavailable` で拒否され、pending delete が `PendingDelete`
  (`delete_status_unknown`) となり成功扱いされないことを確認しました。
  別ハンドルを閉じると pending delete が完了しました。さらに Samba / Btrfs
  共有で probe 一時停止フック（`docs/verification/windows.md`、main
  `e3c982e`）を使い、OMV の SMB 共有無効→有効と `smbd.service` 再起動
  （`before-verify` / `before-disposition` / `after-disposition` /
  `after-close`）を確認し、偽成功はありませんでした。`Ok(())` は復旧後に
  ファイルが消えている場合だけ成功とし、`Refused` / `Failed` / `Unknown` は
  成功扱いしませんでした。追加で Samba / Btrfs 共有の NAS 全体再起動と
  Windows NTFS 共有の SMB 共有無効→再有効を `after-close` で確認し、
  復旧後に `Ok(())` でファイルが削除されていたことを確認しました（偽成功なし、
  `docs/verification/windows.md`）。Windows NTFS 共有では、共有を無効化した
  まま削除処理を再開してから再有効化する手順も確認し、`before-verify` は
  `Refused (not_found)`、`before-disposition` は
  `Failed (disposition_failed)` でファイルが残り、`after-disposition` と
  `after-close` は `Unknown (status_check_failed)` で成功扱いせず、復旧後に
  ファイルが消えていました。即時再開の対照実行も 4 段階すべて成功しました。
  追加で ReFS のループバック SMB 管理共有を確認しました。FS 名は `ReFS` を
  返し、64-bit / 128-bit FileId は利用可能でしたが、`FileRemoteProtocolInfo` は
  利用不可（998）でした。ハンドルベースの通常ファイル / 空ディレクトリ削除、
  opt-in、走査 ID、pending-delete はすべて `UnsupportedFs` で拒否され、
  削除を成功として扱いませんでした。別ホストの SMB 共有でも確認しました。
  ReFS 共有は FS 名 `ReFS` を返し、64-bit / 128-bit FileId は利用可能、
  `FileRemoteProtocolInfo` は利用不可 (998) で、ハンドルベースの通常ファイル /
  空ディレクトリ削除（opt-in・走査 ID・pending-delete を含む）はすべて
  `UnsupportedFs` で拒否され、偽成功はありませんでした。同じホストの NTFS 共有は
  削除プローブ 11 件すべて成功しました。両共有で再帰削除の API プローブを
  行い、入れ子ディレクトリは `Ok(())` で削除されましたが、読み取り専用
  ファイルを含むディレクトリは `PermissionDenied` (os error 5) で失敗し
  内容が残りました。NAS 再起動の `after-close` 以外の段階、フェイルオーバー、
  Windows NTFS の SMB サービス再起動 / ホスト再起動、ReFS 以外の非 NTFS SMB
  共有（exFAT / FAT32 など）、DFS 紹介、Unix の SMB マウント、Windows の
  その他のネットワークリダイレクタは未検証です。

## 23. ローカル ReFS 対応（未リリース）

- Windows のファイル識別子に取得源 (`IdentitySource`) を持たせました。優先
  取得源は 128-bit `FILE_ID_INFO` FileId (`WindowsFileId128`) で、NTFS の
  ネイティブ列挙経路は取得源付き 64-bit file index (`WindowsFileIndex64`) を
  維持します。削除時は走査時と同じ取得源を同一ハンドルから再取得して照合し、
  取得源や値が一致しない場合は拒否します。`FileIdInfo` を取得できない場合だけ
  従来の 64-bit を取得源付きフォールバックとして使います。
- ハンドルベース削除の方針をパス基準で明示しました。
  - ローカルパス: 通常ファイル・空ディレクトリで `NTFS` / `ReFS` / `exFAT` /
    `FAT32` を許可する。リンク / 再解析ポイントは `NTFS` / `ReFS` のみ許可する
  - ネットワークパス: `NTFS` のみ許可する (`--allow-network-delete` 指定時)。
    ネットワーク ReFS / exFAT / FAT32 は `UnsupportedFs` / `LinkUnsupportedFs`
    で拒否を維持する
  - ローカル ReFS は `WindowsFileId128` を必須とし、64-bit のみの ID は
    `FileIdUnavailable` で拒否する。ローカル exFAT / FAT32 は取得源付き
    `WindowsFileIndex64` を使う
- ローカル ReFS のリンク: ファイル / ディレクトリ symlink、切れた symlink、
  ジャンクションをリンク自身のハンドルで検証し、リンク先を開かずに削除します。
  未知の再解析タグ、READONLY のリンク、ハードリンク数が 1 でないリンク、
  ローカル以外や非対応 FS は拒否を維持します。
- Windows 11 build 26300 のローカル ReFS ボリューム（4096 bytes/cluster）と
  ローカル NTFS での検証: `tests/windows_fs.rs` は両 FS で 22 件成功 / 0 件失敗。
  128-bit ID の安定性、通常ファイル / 空ディレクトリ削除、走査 ID からの削除、
  親 ID 照合、誤った ID / 64-bit 取得源の拒否、読み取り専用ファイル /
  ディレクトリの属性を変更しない拒否、TUI キー操作経路 (`App::on_key`) での削除、
  非空ディレクトリ拒否、symlink / 切れた symlink / ジャンクション削除とリンク先
  保持、再帰削除と読み取り専用ファイルを含む再帰削除、スパースファイルの割当と
  削除、ReFS 整合性ストリーム付きファイルの割当・削除・読み取り専用拒否、
  ボリュームルートの事前検証拒否を確認しました。さらにローカル ReFS の
  対話端末で `scripts\test-windows.ps1 -Manual` を実行し、
  `PASS: 51 FAIL: 0 SKIP: 1` でファイル / 空フォルダ / 隠し項目 / システム属性 /
  ジャンクション / 再帰削除 / 読み取り専用ファイルを含む再帰削除 / リンク先
  保持を確認しました。Windows 10、他の ReFS クラスタサイズ、ブロッククローン、
  ネットワーク ReFS 共有の再検証は今回の対象外です。
- ローカルファイルシステム名を `LocalFsKind` (`NTFS` / `ReFS` / `exFAT` /
  `FAT32` / `Other`) に分類し、割当サイズ選択、ネイティブディレクトリ列挙、
  ローカル / ネットワークのハンドル削除許可、リンク許可を共通モデルから引く
  ようにしました。ボリューム単位の FS キャッシュも種別を保持します。
- 検証: `cargo test`（単体 393 件 + 統合テスト）、fmt、clippy 全ターゲット
  (`probe` 含む)、および上記の実ボリュームテスト (`windows_fs` はローカル
  ReFS / NTFS で各 22 件)。ローカル FS 変更後の exFAT / FAT32 の VHDX 回帰も
  成功しました (`test-windows-fs.ps1 -FileSystems NTFS,exFAT,FAT32 -Force`:
  `PASS: 10 FAIL: 0 SKIP: 0`)。exFAT / FAT32 の `windows_fs` は各 22 テスト成功
  でした (通常ファイル / 空ディレクトリのハンドル削除、親 ID・走査 ID 照合、
  読み取り専用属性拒否、非空ディレクトリ拒否、誤 ID 拒否、TUI キー操作経路)。
  ボリュームルートは FileId を取得できないためルート事前検証テストは
  メッセージ付きでスキップし、リンク削除は非対応、読み取り専用ファイルを
  含む再帰削除は既知の制限として失敗します。

## 24. ローカルボリューム情報（未リリース）

- ローカルの走査ルートについて、ファイルシステム名・合計容量・空き容量を
  `platform::volume_info` で取得します。Windows は正規化した `LocalFsKind` 名と
  `GetDiskFreeSpaceExW` を使い、UNC パス / ネットワークドライブでは追加の通信を
  避けるため取得しません。Unix は `statvfs` の容量のみ取得し、FS 名は取得しません。
- JSON スキーマ 5 でルートに `volume` オブジェクト
  (`filesystem` / `total_bytes` / `available_bytes`、各値は null 可) または
  `null` を追加しました。CSV の列は不変です (`schema_version` 列も 5)。
- text / Markdown / HTML レポートにローカルのファイルシステムと空き容量 /
  合計容量を表示し、TUI ヘッダにも走査後に同じ概要を表示します。
- 検証: 単体テスト 393 件（ローカル / ネットワークのボリューム情報と
  レポート / TUI 表示を含む）。ローカル ReFS ボリュームで JSON が
  `schema_version=5`、`volume.filesystem=ReFS`、合計・空き容量が正の値で
  空き <= 合計を返すことを確認しました。ローカル NTFS のレポートで
  `Filesystem: NTFS` と空き / 合計容量を確認しました。リモート SMB ReFS
  共有では JSON が `schema_version=5`、`volume=null` で、ネットワーク
  プローブ 2 件、ReFS ネットワーク削除プローブ 14 件が成功しました
  (削除は `unsupported_fs` で拒否、偽成功なし)。`windows_fs` はローカル
  ReFS / NTFS で 22 件成功のままです。

## 25. 読み取り専用ボリューム検証（未リリース）

- `scripts/test-windows-readonly-volume.ps1` と `tests/windows_readonly.rs` を
  追加しました。ハーネスは使い捨て NTFS VHDX を作成し、通常ファイル / 空
  ディレクトリ / ジャンクションのフィクスチャを配置してから
  `Set-Partition -IsReadOnly $true` で読み取り専用に切り替え、統合テストを
  実行します。終了時は必ず属性を解除して VHDX を Teardown します。
- Windows 11 build 26300 の使い捨て読み取り専用ボリュームで検証:
  - NTFS: `windows_readonly` 1 件成功 / 0 件失敗。通常ファイル・空ディレクトリ・
    ジャンクションの削除が `Refused(read_only_filesystem)` で拒否され、対象
    (リンク先を含む) が残りました。
  - exFAT / FAT32: 各 FS で `windows_readonly` 1 件成功 / 0 件失敗。通常
    ファイル・空ディレクトリの削除が `Refused(read_only_filesystem)` で拒否され
    対象が残りました。ジャンクション作成は非対応のためメッセージ付きで
    スキップしました。
  - いずれも `cargo test exit=0`、読み取り専用属性の解除、VHDX の Teardown が
    成功しました。
- VHDX ヘルパーは明示的な `-StatePath` / `-LogPath` を保持するよう修正しました
  (以前はスクリプトスコープの初期化で上書きされていました)。
- 制限: 読み取り専用の ReFS ボリュームは未検証です。この Windows エディション
  では新しい ReFS ボリュームを作成できず、既存ボリュームは変更していません。

## 26. Windows ローカル ReFS の共有ブロック集計（未リリース）

- `--shared-blocks` は検証済みの Linux Btrfs single-device profile に加えて
  Windows 11 ローカル ReFS に対応しました。メタデータ読み取り権限だけでファイルを
  開き、`FSCTL_GET_RETRIEVAL_POINTERS_AND_REFCOUNT` を照会します。
  `(volume serial, cluster size)` の namespace で、LCN と VCN 数から作った物理
  バイト範囲を比較します。参照カウントは診断用の共有フラグにだけ使い、重複排除は
  Linux と同じ範囲の和集合で行います。
- 照会前に、ディレクトリ列挙時に記録した走査時の FileId と、ハンドルの
  FileId を 128-bit `WindowsFileId128` で照合します (走査時は ReFS の
  拡張ディレクトリレコード、ハンドルは `FILE_ID_INFO`)。不一致は
  `changed_during_scan`、どちらかが取得不能または 128-bit でない場合は
  `query_failed` とし、共有ブロック計測を採用せず baseline に戻します。
  ハンドルのスナップショット (サイズ・作成 / 最終書き込み時刻・属性) も
  走査時のメタデータと一致することを確認し、不一致は `query_failed` にします。
  照会後はチェンジタイムも含めて同じハンドルを再確認し、変化があれば
  `changed_during_scan` にします。スパースの穴 (`LCN = -1`) は無視します。
  割当サイズがクラスタ境界でない resident ファイルは照会前に
  `unsupported_extent` を返し、照会失敗や物理範囲の和集合と割当サイズの不一致も
  baseline に戻します。
- Windows ローカル NTFS とネットワークパスは `unverified_address_space` の
  baseline (`shared_blocks_exact=false`) を使います。ネットワークパスでは
  FSCTL とクラスタサイズ取得を呼び出しません。ローカル exFAT / FAT32 は共有機能
  なし (`CannotShare`) として分類し、`allocated` の合計を exact として返します。
  ローカルのハードリンク重複は共有範囲集計の前にパス順の代表へまとめます。
- Windows 11 build 26300 での検証: `cargo test --lib` 406 件成功、`cargo test`
  全ターゲット成功、fmt / clippy (`--features probe` 含む) 成功。ローカル
  ReFS / NTFS の `windows_fs` は各 28 件成功し、ReFS の block clone 1 回計上、
  部分書き換え後の 1 クラスタだけの private 化、スパースの穴、resident の
  baseline、ハードリンク 1 回計上、CLI `--metric shared-once` JSON、既存の削除 /
  整合性検証を確認しました。VHDX 回帰
  (`test-windows-fs.ps1 -FileSystems NTFS,exFAT,FAT32 -Force`) は
  `PASS: 10 FAIL: 0 SKIP: 0`、NTFS / exFAT / FAT32 の `windows_fs` は各 28 件
  成功し、exFAT / FAT32 の非共有 exact 分類も確認しました。
- 未検証: 4096 bytes/cluster 以外の ReFS クラスタサイズ、SMB ネットワークパスでの
  baseline 実行、ReFS スナップショット、走査中の同時 extent 変更。
