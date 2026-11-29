# dskr ベンチマーク

性能の参考値と、再現方法をまとめます。利用者向けの使い方は
[README.ja.md](README.ja.md) と [USAGE.ja.md](USAGE.ja.md)、サイズの数え方は
[ACCURACY.ja.md](ACCURACY.ja.md) を参照してください。

> English: [BENCHMARKS.md](BENCHMARKS.md)

各測定は日付・環境・ツールのバージョンを記録します。値は環境依存です。

## 概要

| 日付 | データ | 結果 |
|---|---|---|
| 2026-11-29 | 1,000,000 空ファイル (warm cache, Linux) | dskr 0.5.3: 約 0.49 秒 / 最大 RSS 148.2 MiB / キャンセル約 6 ms、du 9.7: 1.16 秒 |
| 2026-11-29 | 100,000 隠しファイル (warm cache, Linux) | dskr 0.6.0: 95 ms / 20.7 MiB、`--exclude-hidden`: 70 ms / 4.0 MiB |

## 2026-11-29 の比較測定

日付: 2026-11-29。
条件: Linux WSL2 / Intel Core i5-11400H / `/dev/sdd` / warm cache /
3 回の中央値 / 1 ディレクトリあたり 100 または 1,000 ファイル /
深さ 2 / ハードリンクなし。
バージョン: dskr `0.5.3` (`ca58e6a`)、gdu `5.25.0`、dua `3.0.3`、
ncdu `1.22`、du (GNU coreutils) `9.7`。

| データ | ツール | wall (ms) | 最大 RSS (MiB) | CPU (s) |
|---|---|---:|---:|---:|
| 10,000 × 1 KiB | dskr | 61 | 5.5 | 0.02 |
| | du | 21 | 2.1 | 0.00 |
| | gdu | 42 | 8.7 | 0.01 |
| | dua | 42 | 3.7 | 0.08 |
| | ncdu | 21 | 2.5 | 0.00 |
| 100,000 × 1 KiB | dskr | 88 | 18.8 | 0.28 |
| | du | 120 | 2.4 | 0.09 |
| | gdu | 75 | 63.7 | 0.35 |
| | dua | 368 | 4.3 | 1.01 |
| | ncdu | 135 | 2.6 | 0.09 |
| 1,000,000 × 0 B | dskr | 491 | 148.2 | 2.73 |
| | du | 1,162 | 2.6 | 1.12 |
| | gdu | 435 | 582.7 | 3.57 |
| | dua | 4,322 | 4.2 | 10.89 |
| | ncdu | 1,168 | 2.5 | 1.14 |

dskr の中止応答 (SIGINT 送信から終了まで): 10k 4 ms / 100k 3 ms /
1M 6 ms (SIGINT は 20 ms / 30 ms / 100 ms 後に送信)。1M の JSON 出力は
478 ms、CSV 出力は 563 ms (5 回の中央値) でした。

## 隠しファイル (2026-11-29)

日付: 2026-11-29。
条件: Linux WSL2 / Intel Core i5-11400H / `/dev/sdd` / warm cache /
3 回の中央値 / 100,000 × 0 B / 1 ディレクトリあたり 1,000 ファイル /
深さ 2 / 全ファイルがドット始まり / ハードリンクなし。
バージョン: dskr `0.6.0` (`9d806d6`)。

| ケース | wall (ms) | 最大 RSS (MiB) | CPU (s) |
|---|---:|---:|---:|
| 既定 (隠しファイルを含む) | 95 | 20.7 | 0.30 |
| `--exclude-hidden` | 70 | 4.0 | 0.17 |

## ベンチマークの実行

再現可能なフィクスチャで wall time / 最大 RSS / CPU / I/O を測るスクリプトを同梱しています。

```sh
cargo build --release
scripts/bench.sh
```

既定では 10,000 / 100,000 ファイルを生成し、各ケースを3回測ります。`du -s` も比較対象として実行します。

```sh
# 大規模データを測る (ディスク容量に注意)
BENCH_SIZES="1000000" BENCH_FILES_PER_DIR=1000 scripts/bench.sh

# 100ms 後に SIGINT を送り、中止までの応答時間も測る
BENCH_SIZES="1000000" BENCH_CANCEL_AFTER_MS=100 scripts/bench.sh

# gdu / dua / ncdu も比較する (事前に各自インストールしたものだけを使う)
BENCH_TOOLS="gdu dua ncdu" scripts/bench.sh

# 隠しファイルが多い木 (既定と --exclude-hidden を比較)
BENCH_SIZES="100000" BENCH_HIDDEN_RATIO=100 scripts/bench.sh
BENCH_SIZES="100000" BENCH_HIDDEN_RATIO=100 BENCH_DSKR_ARGS="--exclude-hidden" scripts/bench.sh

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
| `BENCH_KEEP` | `1` | フィクスチャを残す |
| `BENCH_DROP_CACHES` | `0` | Linux でページキャッシュを落とす (root) |
| `BENCH_DU` | `1` | `du -s` も計測する |
| `BENCH_CANCEL_AFTER_MS` | `0` | 指定ミリ秒後に SIGINT を送り、中止応答を測る |
| `BENCH_HIDDEN_RATIO` | `0` | 1 ディレクトリあたりドット始まりにするファイルの割合 (0〜100) |
| `BENCH_DSKR_ARGS` | 空 | dskr に渡す追加引数 (例: `--exclude-hidden`) |
| `BENCH_TOOLS` | 空 | 比較する外部ツール (`gdu dua ncdu`) |
| `BENCH_GDU_CMD` | `gdu -n` | gdu のコマンド |
| `BENCH_DUA_CMD` | `dua aggregate` | dua のコマンド |
| `BENCH_NCDU_CMD` | `ncdu -o` | ncdu の非対話コマンド |

出力は TSV です。先頭に `#` コメントで OS・CPU・スレッド数・メモリ・ストレージ・ファイルシステム・キャッシュ状態・フィクスチャの形 (深さ、空ファイル比率、隠しファイル比率、ハードリンク有無)・dskr のバージョンと引数・コミットを記録します。Linux では `/proc` から RSS と I/O を取得し、macOS では `ps` から RSS/CPU を取得します (I/O は未対応)。Windows は WSL など bash が動く環境で実行してください。`-cancel` 行の `wall_ms` は、SIGINT を送ってから終了するまでの時間です。

gdu / dua / ncdu は同梱せず、自動インストールもしません。利用者が導入した実行ファイルだけを任意で呼び出し、未導入ならスキップします。

## 注意

- cold cache は root 権限が必要なため未実施です。`sudo env BENCH_DROP_CACHES=1 scripts/bench.sh` で実行できます
- ツールごとに既定のサイズ計測方式が異なります。dskr は allocated と logical の両方を持ち、du / gdu / dua / ncdu の既定は割当サイズです。dua は `-A`、ncdu は `--apparent-size` で見かけのサイズになります
- ncdu はスキャンと export 生成、gdu / dua は一覧出力を含む時間です。dskr は JSON / CSV の出力を含みます
- 0.6.0 以降、dskr は隠しファイルを既定で含みます。`BENCH_HIDDEN_RATIO=100` で
  隠しファイルが多い木を作り、`BENCH_DSKR_ARGS="--exclude-hidden"` で
  隠しファイルを除外できます
- 比較するときは、同じハードウェア・同じファイル構成・同じキャッシュ状態で測ってください

## 関連ドキュメント

- [README.ja.md](README.ja.md): 概要とクイックスタート
- [USAGE.ja.md](USAGE.ja.md): 詳細な使い方とオプション
- [ACCURACY.ja.md](ACCURACY.ja.md): 集計仕様
- [DEVELOPMENT.ja.md](DEVELOPMENT.ja.md): ビルド・テスト・リリース
- [CHANGELOG.md](CHANGELOG.md): 変更履歴
