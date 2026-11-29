# dskr ベンチマーク

性能の参考値と、再現方法をまとめます。利用者向けの使い方は
[README.ja.md](README.ja.md) と [USAGE.ja.md](USAGE.ja.md)、サイズの数え方は
[ACCURACY.ja.md](ACCURACY.ja.md) を参照してください。

> English: [BENCHMARKS.md](BENCHMARKS.md)

結果はハードウェア、ファイルシステム、キャッシュ状態、比較対象のツールに依存します。
同一条件で測った参考値として扱い、ツール間の優劣を断定しないでください。

## 概要

| 環境 | 結果 |
|---|---|
| WSL2 (ext4, 12 スレッド) | 30,538 ファイル / 1.6 秒 (同一環境の `du -s` は 6.2 秒) |
| 1,000,000 空ファイル (warm cache, Linux) | dskr 約 0.49 秒 / 最大 RSS 約 148 MiB / キャンセル応答 約 6 ms (`du -s` は約 1.16 秒) |
| 100,000 隠しファイル (warm cache, Linux) | dskr 0.6.0 約 0.095 秒 / 最大 RSS 約 20.7 MiB、`--exclude-hidden` 約 0.070 秒 / 4.0 MiB |
| 負荷プリセット `low` | スレッドを CPU/4（最大8）に削減。レート上限はネットワークのみ 2,000 項目/秒 |

## 2026-11-29 の比較測定

条件: Linux WSL2 / Intel Core i5-11400H / `/dev/sdd` / warm cache /
3 回の中央値 / 1 ディレクトリあたり 100 または 1,000 ファイル /
深さ 2 / ハードリンクなし。測定時点の dskr は `0.5.3` (`ca58e6a`)、
gdu `5.25.0`、dua `3.0.3`、ncdu `1.22`、du (GNU coreutils) `9.7`。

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

## 隠し項目 (0.6.0)

条件: Linux WSL2 / Intel Core i5-11400H / `/dev/sdd` / warm cache /
3 回の中央値 / 100,000 × 0 B / 1 ディレクトリあたり 1,000 ファイル /
深さ 2 / 全ファイルがドット始まり / ハードリンクなし。
測定時点の dskr は `0.6.0` (`9d806d6`)。

| ケース | wall (ms) | 最大 RSS (MiB) | CPU (s) |
|---|---:|---:|---:|
| 既定 (隠し項目を含む) | 95 | 20.7 | 0.30 |
| `--exclude-hidden` | 70 | 4.0 | 0.17 |

全ファイルが隠し項目の最悪ケースです。隠し項目の計上は通常ファイルと同程度の
コストで、`--exclude-hidden` はそれらを走査しません。結果は環境依存の参考値です。

## CSV のパス構築の変更

CSV のパス構築を再利用バッファに変更した効果。変更前は `814e04f` の
`src/report.rs` を使い、それ以外は変更後と同じコードでビルドしています。
変更後は `6afd5b9` です。
WSL2 / Intel Core i5-11400H / ext4 (`/dev/sdd`) / warm cache /
`--format csv --output /dev/null` / 5 回の中央値。Rust 1.100.0、
`cargo build --release --locked` (`lto = "thin"`, `codegen-units = 1`,
`strip = "debuginfo"`)。

| データ | ディレクトリ | ファイル | CSV 行数 | 変更前 wall / 最大 RSS | 変更後 wall / 最大 RSS | 差 |
|---|---:|---:|---:|---:|---:|---:|
| 深さ 1,000 | 1,000 (root を除く) | 10,000 | 11,002 | 135.8 ms / 5.95 MiB | 124.0 ms / 5.90 MiB | -8.7% |
| フラット | 1,000 | 100,000 | 101,002 | 92.2 ms / 17.75 MiB | 90.1 ms / 17.70 MiB | -2.2% |
| フラット | 1,000 | 1,000,000 | 1,001,002 | 625.5 ms / 147.42 MiB | 589.2 ms / 147.34 MiB | -5.8% |

CSV の内容は、100,000 ファイルのフィクスチャを `--threads 1` で出力した
場合に変更前後でバイト単位で一致することを確認しています。

## ID 収集を含むスキャン性能

`--allow-delete` 相当の ID 収集を含むスキャン性能も、Phase 1 の変更を
適用した作業ツリーで比較しました。`scan::run` を `want_identity = true`、
12 スレッド、5 回の中央値で直接呼び、最大 RSS は `wait4` の `ru_maxrss` から
取得しています。ローカルFS上の全ノードで ID が取得できています。

| データ | 変更前 wall / 最大 RSS | 変更後 wall / 最大 RSS | 差 |
|---|---:|---:|---:|
| 100,000 ファイル | 57.8 ms / 18.51 MiB | 57.5 ms / 18.43 MiB | -0.4% |
| 1,000,000 ファイル | 305.9 ms / 162.88 MiB | 306.8 ms / 162.66 MiB | +0.3% |

1,000,000 ファイルの変更後は 305.8〜363.6 ms とばらつきがあり、中央値を
採用しています。追加の `statfs` はルートと新しい `st_dev` のときだけなので、
通常のローカルツリーでは測定誤差の範囲です。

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

# 隠し項目が多い木 (既定と --exclude-hidden を比較)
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

gdu / dua / ncdu は同梱せず、自動インストールもしません。利用者が導入した実行ファイルだけを任意で呼び出し、未導入ならスキップします。結果は同一条件での参考値として扱い、ツール間の優劣を断定しないでください。

## 注意

- cold cache は root 権限が必要なため未実施です。`sudo env BENCH_DROP_CACHES=1 scripts/bench.sh` で実行できます
- ツールごとに既定のサイズ計測方式が異なります。dskr は allocated と logical の両方を持ち、du / gdu / dua / ncdu の既定は割当サイズです。dua は `-A`、ncdu は `--apparent-size` で見かけのサイズになります
- ncdu はスキャンと export 生成、gdu / dua は一覧出力を含む時間です。dskr は JSON / CSV の出力を含みます。ツール間の優劣を断定せず、同一条件の参考値として扱ってください
- 0.6.0 以降、dskr は隠し項目を既定で含みます。`BENCH_HIDDEN_RATIO=100` で
  隠し項目が多い木を作り、`BENCH_DSKR_ARGS="--exclude-hidden"` で旧挙動を
  測定できます
- ネイティブ SSD 環境では並列 `stat` によりさらに高速に動作します。ボトルネックはディスクのメタデータ I/O であり、CPU ではありません
- 結果は環境依存です。比較するときは、同じハードウェア・同じファイル構成・同じキャッシュ状態で測ってください

## 関連ドキュメント

- [README.ja.md](README.ja.md): 概要とクイックスタート
- [USAGE.ja.md](USAGE.ja.md): 詳細な使い方とオプション
- [ACCURACY.ja.md](ACCURACY.ja.md): 集計仕様
- [DEVELOPMENT.ja.md](DEVELOPMENT.ja.md): ビルド・テスト・リリース
- [CHANGELOG.md](CHANGELOG.md): 変更履歴
