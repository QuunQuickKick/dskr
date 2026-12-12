# dskr ベンチマーク

性能の参考値と、再現方法をまとめます。利用者向けの使い方は
[README.ja.md](README.ja.md) と [USAGE.ja.md](USAGE.ja.md)、サイズの数え方は
[ACCURACY.ja.md](ACCURACY.ja.md) を参照してください。

> English: [BENCHMARKS.md](BENCHMARKS.md)

各測定は日付・環境・ツールのバージョンを記録します。値は環境依存です。

## 概要

| 日付 | データ | 結果 |
|---|---|---|
| 2026-12-12 | 1,000,000 ファイル (0 B と 1 KiB、warm cache, Linux ext4, static musl) | dskr 0.7.4: 763〜795 ms / 最大 RSS 85 MiB / キャンセル 6 ms、gdu 0.39〜0.40 秒 / 623〜629 MiB、du 1.04〜1.15 秒、ncdu 1.09〜1.23 秒、dua 4.06〜4.36 秒、ローカル glibc ビルド: 316 ms |
| 2026-12-12 | 100,000 隠しファイル (warm cache, Linux ext4, static musl) | dskr 0.7.4: 86 ms / 10.3 MiB、`--exclude-hidden`: 19 ms / 2.6 MiB |
| 2026-12-11 | loop イメージ上の 7 ファイルシステム (1,000〜10,000 ファイル) | dskr 0.7.1: 10k で vfat/exFAT/XFS/Btrfs は 63〜75 ms、ntfs-3g は 777 ms |

## 2026-12-12 の比較測定 (v0.7.4)

条件: Linux WSL2 / カーネル `6.18.58.1-microsoft-standard-WSL2` /
Intel Core i5-11400H / 12 スレッド / 15.5 GiB / ext4 (`/dev/sdd`) /
warm cache / 5 回の中央値 / 1 ディレクトリあたり 100 または 1,000 ファイル /
深さ 2 / ハードリンクなし。配布する Linux 成果物は静的 musl
(`dskr-0.7.4-linux-x86_64.tar.gz`)。添付の `.sha256` を確認してください。
同じコミットのローカル glibc ビルドは 100,000 ファイルで 47 ms、
1,000,000 ファイルで 316 ms。ツール: gdu `5.25.0`、dua `3.0.3`、
ncdu `1.22`、du (GNU coreutils) `9.7`。

| データ | ツール | wall (ms) | 最大 RSS (MiB) | CPU (s) |
|---|---|---:|---:|---:|
| 10,000 × 1 KiB | dskr | 23 | 2.0 | 0.02 |
| | du | 22 | 2.1 | 0.00 |
| | gdu | 43 | 8.7 | 0.02 |
| | dua | 43 | 3.7 | 0.08 |
| | ncdu | 21 | 2.4 | 0.00 |
| 100,000 × 1 KiB | dskr | 105 | 9.5 | 0.27 |
| | du | 102 | 2.3 | 0.07 |
| | gdu | 75 | 59.1 | 0.34 |
| | dua | 389 | 4.3 | 1.02 |
| | ncdu | 120 | 2.6 | 0.09 |
| 1,000,000 × 0 B | dskr | 763 | 85.4 | 2.67 |
| | du | 1,043 | 2.6 | 1.00 |
| | gdu | 392 | 622.7 | 3.58 |
| | dua | 4,061 | 4.2 | 10.69 |
| | ncdu | 1,093 | 2.6 | 1.06 |
| 1,000,000 × 1 KiB | dskr | 795 | 85.1 | 2.85 |
| | du | 1,154 | 2.6 | 1.11 |
| | gdu | 404 | 628.5 | 3.50 |
| | dua | 4,359 | 4.2 | 10.75 |
| | ncdu | 1,227 | 2.6 | 1.18 |

1,000,000 ファイルでは gdu の wall time が最小ですが、ツリー全体をメモリに
保持するため最大 RSS は約 623〜629 MiB になります。dua は dskr の約 5 倍遅く、
CPU 時間が最も大きくなります (wall 4.1〜4.4 秒に対して CPU 約 10.7 秒)。
ncdu と du は近い値です。dskr は 100 MiB 未満に収まり、du より約 1.4 倍速く、
gdu より約 2 倍遅い結果です。

0 B のフィクスチャはメタデータ処理のオーバーヘッドを分離し、1 KiB の
フィクスチャはデータブロックを追加します。0 B から 1 KiB にすると各ツールは
およそ 3〜12 % 遅くなりますが、順位は変わりません。
[ベンチマークの実行](#ベンチマークの実行) に両方のコマンドを示します。

dskr の中止応答 (SIGINT 送信から終了まで): 10k 1 ms / 100k 1 ms /
1M 6 ms (SIGINT は 20 ms / 30 ms / 100 ms 後に送信)。

隠しファイル: 100,000 × 0 B、1 ディレクトリあたり 1,000 ファイル、
すべてドット始まり。

| ケース | wall (ms) | 最大 RSS (MiB) | CPU (s) |
|---|---:|---:|---:|
| 既定 (隠しファイルを含む) | 86 | 10.3 | 0.25 |
| `--exclude-hidden` | 19 | 2.6 | 0.00 |

## 2026-12-11 のファイルシステム比較 (v0.7.1、WSL2 loop)

条件: 上記と同じホストと dskr `0.7.1` Release / loop イメージは ext4 上 /
warm cache / 3 回の中央値 / 1,000・5,000・10,000 × 1 KiB /
1 ディレクトリあたり 100 ファイル / 深さ 2 / ハードリンクなし。
マウントオプションは `uid=` と `gid=` を省略。この節は 0.7.4 では
再測定していません。履歴として残します。

| マウント | fstype | クラスタ | イメージ | 主なマウントオプション |
|---|---|---:|---:|---|
| `fat32-4k` | vfat | 4 KiB | 1 GiB | `fmask=0022,dmask=0022,iocharset=utf8` |
| `fat32-32k` | vfat | 32 KiB | 3 GiB | 上と同じ |
| `exfat-4k` | exFAT | 4 KiB | 1 GiB | `fmask=0022,dmask=0022,iocharset=utf8` |
| `exfat-64k` | exFAT | 64 KiB | 2 GiB | 上と同じ |
| `xfs` | XFS | 4 KiB | 1 GiB | `inode64,logbufs=8,logbsize=32k,noquota` |
| `btrfs` | Btrfs | 4 KiB | 2 GiB | `discard=async,space_cache=v2` |
| `ntfs-fuse` | ntfs-3g (FUSE) | 4 KiB | 1 GiB | `default_permissions,allow_other,blksize=4096` |

| マウント | dskr 1k | dskr 5k | dskr 10k | du 1k | du 5k | du 10k | 10k RSS (MiB) | 10k CPU (s) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `fat32-4k` | 66 | 68 | 70 | 22 | 22 | 22 | 2.3 | 0.24 |
| `fat32-32k` | 64 | 70 | 70 | 22 | 22 | 22 | 2.3 | 0.23 |
| `exfat-4k` | 64 | 72 | 73 | 22 | 43 | 40 | 2.3 | 0.30 |
| `exfat-64k` | 67 | 73 | 75 | 22 | 43 | 42 | 2.3 | 0.31 |
| `xfs` | 64 | 69 | 70 | 17 | 18 | 22 | 2.3 | 0.23 |
| `btrfs` | 63 | 65 | 68 | 17 | 19 | 22 | 2.3 | 0.24 |
| `ntfs-fuse` | 118 | 420 | 777 | 101 | 439 | 1,262 | 2.4 | 0.25 |

この規模では dskr の wall time は起動と syscall のオーバーヘッドが支配的で、
vfat・exFAT・XFS・Btrfs は近い値になった。ntfs-3g (FUSE) は明確に遅く、
10,000 ファイルでは `du -s` の方が dskr より遅い。割当サイズは vfat/exFAT の
クラスタ丸めで異なるため、この表は時間の比較でありサイズの比較ではない。

## ベンチマークの実行

再現可能なフィクスチャで wall time / 最大 RSS / CPU / I/O を測るスクリプトを同梱しています。

```sh
cargo build --release
scripts/bench.sh
```

既定では 10,000 / 100,000 ファイルを生成し、各ケースを3回測ります。`du -s` も実行し、導入済みの gdu / dua / ncdu があれば比較対象に加えます。TSV 行の後に、ケースごとの中央値サマリを stderr へ出力します。

```sh
# 大規模データをツール比較付きで測る (ディスク容量に注意)
BENCH_SIZES="1000000" BENCH_FILES_PER_DIR=1000 BENCH_FILE_SIZE=0 \
    BENCH_TOOLS="gdu dua ncdu" scripts/bench.sh

# 空ファイルではなくデータを持つ 1M の木 (約 1 GiB)
BENCH_SIZES="1000000" BENCH_FILES_PER_DIR=1000 BENCH_FILE_SIZE=1024 \
    BENCH_TOOLS="gdu dua ncdu" scripts/bench.sh

# 100ms 後に SIGINT を送り、中止までの応答時間も測る
BENCH_SIZES="1000000" BENCH_FILES_PER_DIR=1000 BENCH_FILE_SIZE=0 \
    BENCH_CANCEL_AFTER_MS=100 scripts/bench.sh

# dskr と du だけを比較する (既定では導入済みの gdu / dua / ncdu も比較)
BENCH_TOOLS="" scripts/bench.sh

# ツール欠落や測定失敗をスキップせずエラーにする
BENCH_STRICT=1 BENCH_TOOLS="gdu dua ncdu" scripts/bench.sh

# 別の dskr 出力形式を測る
BENCH_DSKR_FORMAT=csv scripts/bench.sh

# 隠しファイルが多い木 (既定と --exclude-hidden を比較)
BENCH_SIZES="100000" BENCH_FILE_SIZE=0 BENCH_HIDDEN_RATIO=100 scripts/bench.sh
BENCH_SIZES="100000" BENCH_FILE_SIZE=0 BENCH_HIDDEN_RATIO=100 \
    BENCH_DSKR_ARGS="--exclude-hidden" scripts/bench.sh

# フィクスチャを消す / コールドキャッシュで測る
BENCH_KEEP=0 scripts/bench.sh
sudo env BENCH_DROP_CACHES=1 scripts/bench.sh
```

主な環境変数:

| 変数 | 既定値 | 意味 |
|---|---|---|
| `BENCH_SIZES` | `10000 100000` | ファイル数の一覧 |
| `BENCH_FILES_PER_DIR` | `100` | 1フォルダあたりのファイル数 |
| `BENCH_FILE_SIZE` | `1024` | 各ファイルのサイズ (バイト) |
| `BENCH_REPEATS` | `3` | 計測回数 |
| `BENCH_WARMUP` | `1` | ウォームアップ回数 |
| `BENCH_BASE` | `$TMPDIR/dskr-bench` | フィクスチャ置き場 |
| `BENCH_DISPLAY_BASE` | `BENCH_BASE` から導出 | メタデータに出すパス (マウントでは `<mount>/dskr-bench`) |
| `BENCH_KEEP` | `1` | フィクスチャを残す |
| `BENCH_DROP_CACHES` | `0` | Linux でページキャッシュを落とす (root) |
| `BENCH_DU` | `1` | `du -s` も計測する |
| `BENCH_CANCEL_AFTER_MS` | `0` | 指定ミリ秒後に SIGINT を送り、中止応答を測る |
| `BENCH_HIDDEN_RATIO` | `0` | 1 ディレクトリあたりドット始まりにするファイルの割合 (0〜100) |
| `BENCH_DSKR_ARGS` | 空 | dskr に渡す追加引数 (例: `--exclude-hidden`) |
| `BENCH_DSKR_FORMAT` | `json` | dskr の出力形式 (`report`、`tree`、`flat`、`markdown`、`html`、`json`、`csv`) |
| `BENCH_TOOLS` | `gdu dua ncdu` | 比較する外部ツール。未導入のものはスキップ。空にすると dskr / du だけを比較 |
| `BENCH_GDU_CMD` | `gdu -n` | gdu のコマンド |
| `BENCH_DUA_CMD` | `dua aggregate` | dua のコマンド |
| `BENCH_NCDU_CMD` | `ncdu -o` | ncdu の非対話コマンド |
| `BENCH_COMMIT` | `target/` のビルドは自動、それ以外は unknown | メタデータに記録するコミットまたはタグ。Release 成果物や別ディレクトリのバイナリを測るときに指定する |
| `BENCH_BIN_SHA256` | 自動計算 | バイナリの SHA-256 の上書き (`sha256sum` または `shasum` で計算) |
| `BENCH_STRICT` | `0` | 要求したツールの欠落や status != 0 の測定をエラーにする |
| `BENCH_SUMMARY` | `1` | 計測後に中央値サマリを stderr へ出す |

出力は TSV です。先頭に `#` コメントで OS・CPU・スレッド数・メモリ・ストレージ・ファイルシステム・キャッシュ状態・フィクスチャの形 (深さ、空ファイル比率、隠しファイル比率、ハードリンク有無)・dskr のバージョン、出力形式、引数、コミット、SHA-256 を記録します。Linux では `/proc` から RSS と I/O を取得し、macOS では `ps` から RSS/CPU を取得します (I/O は未対応)。Windows は WSL など bash が動く環境で実行できます。Windows ネイティブの計測は
`scripts\bench-windows.ps1` を使います。`-cancel` 行の `wall_ms` は、SIGINT を送ってから終了するまでの時間です。

サマリにはケースごとの wall time・最大 RSS・CPU 時間の中央値を出します。ウォームアップ行は除外し、status != 0 のケースには失敗件数を付けます。生の TSV だけが必要なときは `BENCH_SUMMARY=0` にします。`BENCH_STRICT=1` にすると、ツールの欠落や測定失敗をエラーにできます。結果を記録する前の確認に向いています。Release 成果物を測るときは `BENCH_COMMIT` を指定し、現在のチェックアウトのコミットとして記録されないようにしてください。

特定のマウントで測る場合は、`BENCH_LABEL`、`BENCH_FSTYPE`、`BENCH_CLUSTER_BYTES`、`BENCH_IMAGE_BYTES`、`BENCH_MOUNT_OPTIONS`、`BENCH_SOURCE`、`BENCH_REDACT_ROOT` でメタデータを補足できます。`BENCH_BIN_SHA256` は自動計算した SHA-256 を上書きします。出力では `uid=` / `gid=` の値と loop デバイス名をプレースホルダに置き換えます。ローカルの loop ファイルシステム用ハーネス (`local/linux-fs/`) がこれらを使います。このハーネスはパッケージには含まれません。

gdu / dua / ncdu は同梱せず、自動インストールもしません。既定では利用者が導入した実行ファイルを呼び出し、未導入ならスキップします (`BENCH_STRICT=1` ではエラー)。比較を無効にする場合は `BENCH_TOOLS=` を指定します。1,000,000 以上のサイズを `BENCH_TOOLS` 空で測る場合はヒントを表示し、大規模データの結果だけ他ツール比較が欠けるのを防ぎます。

## Windows (PowerShell)

Windows ネイティブでは `scripts\bench-windows.ps1` を使います。空ファイルの
フィクスチャを作り、wall time / 最大ワーキングセット / CPU 時間を測ります。

```powershell
cargo build --release --locked
scripts\bench-windows.ps1 -CreateOnly -Sizes 100000,1000000
scripts\bench-windows.ps1 -Bin <baseline>.exe,<improved>.exe `
    -Label baseline,improved -Sizes 100000,1000000
```

`-Bin` を複数指定すると、同じ回の中で順番に実行します (A/B を交互に測る)。
出力は TSV で、OS・CPU・スレッド数・メモリ・ファイルシステム・Defender の
状態・dskr のバージョンと SHA-256 を `#` コメントに記録します。絶対パスは
出力しません。ウォームアップの後に指定回数 (既定 5) 測り、中央値を表示します。
cold cache と Defender の除外は自動化しません。

## 注意

- cold cache は root 権限が必要なため未実施です。`sudo env BENCH_DROP_CACHES=1 scripts/bench.sh` で実行できます
- ツールごとに既定のサイズ計測方式が異なります。dskr は allocated と logical の両方を持ち、du / gdu / dua / ncdu の既定は割当サイズです。dua は `-A`、ncdu は `--apparent-size` で見かけのサイズになります
- ncdu はスキャンと export 生成、gdu / dua は一覧出力を含む時間です。dskr は JSON / CSV の出力を含みます
- `BENCH_TOOLS` の既定は `gdu dua ncdu` で、導入済みのツールを比較し、未導入のものはスキップします。報告する各サイズで明示し、dskr / du だけを意図する場合以外は空にしないでください
- `BENCH_FILE_SIZE=0` は空ファイルでメタデータ処理のオーバーヘッドを測ります。データを持つ木を測る場合は既定の `1024` など 0 以外のサイズを使い、比較時はファイルサイズと構成を揃えてください
- 1,000,000 ファイルでは外部ツールのリソース特性が異なります。gdu はツリー全体をメモリに保持し (0 B の測定で最大 RSS 約 623 MiB)、ncdu は一時ディレクトリへ export ファイルを書き、dua は複数スレッドで多くの CPU を使います (wall 4.06 秒に対して CPU 約 10.7 秒)。wall time だけでなく最大 RSS と CPU も並べて記録してください
- dskr は隠しファイルを既定で含みます。`BENCH_HIDDEN_RATIO=100` で
  隠しファイルが多い木を作り、`BENCH_DSKR_ARGS="--exclude-hidden"` で
  隠しファイルを除外できます
- 比較するときは、同じハードウェア・同じファイル構成・同じキャッシュ状態で測ってください

## 関連ドキュメント

- [README.ja.md](README.ja.md): 概要とクイックスタート
- [USAGE.ja.md](USAGE.ja.md): 詳細な使い方とオプション
- [ACCURACY.ja.md](ACCURACY.ja.md): 集計仕様
- [DEVELOPMENT.ja.md](DEVELOPMENT.ja.md): ビルド・テスト・リリース
- [CHANGELOG.md](CHANGELOG.md): 変更履歴
