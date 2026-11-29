# dskr — a fast file-size & disk-usage finder

高速なファイルサイズ・ディスク使用量ファインダー。指定ディレクトリ配下の
ファイル・フォルダがどれだけディスクを使っているかを高速に調べ、
ターミナルで確認できるツールです。Windows / macOS / Linux で動作する
単一バイナリとして配布できます。

> English: [README.md](README.md)

> 詳細な使い方・オプション・トラブルシューティング: [USAGE.ja.md](USAGE.ja.md)。
> サイズの数え方と JSON / CSV スキーマ: [ACCURACY.ja.md](ACCURACY.ja.md)。
> ビルド・パッケージ・リリース: [DEVELOPMENT.ja.md](https://github.com/QuunQuickKick/dskr/blob/main/DEVELOPMENT.ja.md)。
> ベンチマーク: [BENCHMARKS.ja.md](https://github.com/QuunQuickKick/dskr/blob/main/BENCHMARKS.ja.md)。

![dskr の TUI](https://raw.githubusercontent.com/QuunQuickKick/dskr/main/docs/tui.png)

画面を使わない概要レポートの例:

```text
dskr レポート
対象       : /usr
走査       : 30,538 項目 / 3,478 フォルダ / 1.60 秒 / 12 スレッド
合計       : 7.3 GiB (ディスク使用量) / 7.3 GiB (見かけのサイズ)
容量の大きいフォルダ: 6.8 GiB /usr/lib (93.6%)、230.2 MiB /usr/share (3.1%)
```

## dskr の特徴

- **高速**: 複数スレッドで並列に調べ、ファイルの中身は読みません。
- **正確**: ディスク使用量と見かけのサイズを 1 回の走査で計測します。
  ハードリンクは実体ごとに 1 回だけ計上し (Windows のネットワークを除く)、
  割当サイズを取得できない場合はエラー一覧に記録します。
- **既定は安全側**: `--allow-delete` を指定しない限り読み取り専用です。
  削除は fail-closed で、空のフォルダだけを削除でき、削除時にリンクは
  辿りません。
- **外部通信なし**: dskr 自身はネットワーククライアントコードを持たず、
  テレメトリも送りません。OS がマウントしたネットワークFSへのアクセスは
  OS が行います。NFS / SMB / iSCSI の扱いはプライバシー欄を参照してください。
- **スクリプト向け出力と単一バイナリ**: TUI、JSON / CSV / Markdown / HTML を
  1 つのバイナリで扱います。
- **負荷を調整できる**: スレッド数・nice・I/O 優先度・1 秒あたりの処理数を
  指定できます。

| 項目 | dskr |
|---|---|
| サイズ | ディスク使用量 + 見かけのサイズ |
| 削除 | 空フォルダのみ、fail-closed |
| 出力 | TUI、JSON、CSV、Markdown、HTML |
| 実行環境 | 単一バイナリ |
| 通信 | ネットワーククライアントコードなし |

表は dskr 単独の能力を示します。ncdu / gdu / dua は対話型ツールです。dskr は、
計測値・保守的な削除・機械可読な出力を 1 つのバイナリで扱うことを重視して
います。測定条件とツールのバージョンは
[BENCHMARKS.ja.md](https://github.com/QuunQuickKick/dskr/blob/main/BENCHMARKS.ja.md)
を参照してください。

## 使い方

### クイックスタート

お使いの OS 向けパッケージを
[Releases](https://github.com/QuunQuickKick/dskr/releases) からダウンロードして
ください。Linux / macOS のパッケージ導入は [USAGE.ja.md](USAGE.ja.md) §12 と
§13 にあります。

```sh
dskr /path                    # TUI で探索 (既定)
dskr /path --no-tui           # 概要レポートを標準出力へ
dskr /path --format tree --depth 2
dskr --help
```

既定の表示言語は英語です。日本語で表示するには `--lang ja` または
`DSKR_LANG=ja` を指定してください。環境変数で決まらない場合は macOS / Windows
の OS 設定も参照します。詳細は [USAGE.ja.md](USAGE.ja.md) §2.3 を参照して
ください。

### 画面で操作する (TUI)

上のスクリーンショットが TUI の表示例です。

| キー | 動作 |
|---|---|
| `↑↓ / j k` | 移動 |
| `Enter / l` | フォルダを開く |
| `h / BS` | 一つ上へ |
| `s` / `S` | 並び順の切替 / 反転 |
| `a` | 合計の種類 (ディスク使用量 ⇔ 見かけのサイズ) |
| `/` | 名前で絞り込み |
| `e` | 結果を保存 |
| `d` | 選択項目を削除 (`--allow-delete` 指定時のみ) |
| `?` | 全画面ヘルプ |
| `q` | 終了 |

既定は**サイズの大きい順**です。隠しファイル・システムファイルも既定で
一覧と合計に含まれます。走査中は `Space` で一時停止/再開、`Esc` で中止
します (途中までの結果は表示されたままです)。中止が完了しない場合は
`q` → `y` で強制終了できます。

### 画面を使わない出力

```sh
dskr /var --no-tui                          # 概要レポート
dskr /var --format tree --depth 2           # フォルダ構成
dskr /var --format flat --top 50            # du 風フラット一覧
dskr /var --format markdown --output report.md
dskr /var --format html --output report.html
dskr /var --no-tui --json out.json --csv out.csv
```

`--format` / `--json` / `--csv` を指定すると自動的に画面なしで出力します。
形式は `report` (既定) / `tree` / `flat` / `markdown` / `html` / `json` /
`csv` です。詳細は [USAGE.ja.md](USAGE.ja.md) §5 と
[ACCURACY.ja.md](ACCURACY.ja.md) §11 を参照してください。

### 削除の安全性 (`--allow-delete`)

既定では削除できず、TUI 専用です。`--allow-delete` は削除の意思を示すだけで、
削除を保証するものではありません。安全性の検証に失敗した対象は削除しません
(fail-closed)。

- フォルダは**空のときだけ**削除できます。再帰削除は行わず、
  `remove_dir_all` も使いません
- シンボリックリンク / ジャンクションはリンク先を辿りません。削除できるのは
  リンク自体だけで、リンク経由で到達した子孫は削除しません
- Windows のハンドルベース削除は Windows 11 / ローカル NTFS でのみ検証済み
  です。Windows 10、ReFS、FAT / exFAT、UNC / ネットワークドライブは対象外です
- 保護パス、ネットワークプロファイル、判定できないファイルシステムは拒否します
- 削除結果は成功 / 拒否 / 失敗 / 一部削除 / 状態不明を区別します。状態不明を
  成功として表示しません
- 削除は元に戻せません。重要なデータは事前にバックアップしてください

詳細な条件は [USAGE.ja.md](USAGE.ja.md) §8 を参照してください。

## 主なオプション

| オプション | 説明 |
|---|---|
| `-l, --load low\|normal\|max` | 負荷の目安 (既定 `normal`) |
| `--exclude-hidden` | 隠しファイル・システムファイルを除外 |
| `-e, --exclude GLOB` | 除外パターン (ファイル名に対する `*` / `?`) |
| `--local-only` | ネットワーク上の場所を一切走査しない |
| `-n, --no-tui` | 画面なしで出力 (既定: 概要レポート) |
| `-f, --format <format>` | 出力形式 (上記) |
| `-o, --output FILE\|-` | 出力先 (省略時は標準出力) |
| `-t, --top N` | 表示する件数 (0 で無制限) |
| `-s, --sort <field>[:asc\|desc]` | 並び順 (既定 `size:desc`) |
| `--allow-delete` | TUI で確認付きの完全削除を許可 |
| `--lang en\|ja` | 表示言語 |

OS ごとの対応状況を含む全オプションは [USAGE.ja.md](USAGE.ja.md) §2 を参照して
ください。

## プライバシーとセキュリティ

- dskr 自身はネットワーククライアントコードを持たず、テレメトリも送りません。
  アクセスするのは指定されたパスだけです。UNC パス / ネットワークドライブ、NFS、
  SMB/CIFS、WebDAV、AFP、FTP、FUSE、9p などの OS がマウントしたネットワーク
  ファイルシステムを走査すると、ネットワーク I/O は OS が行います。
  `--local-only` は dskr が判定できるネットワークFSを避けます。iSCSI / NBD /
  Ceph RBD などのネットワーク経由のブロックデバイスはローカルファイル
  システムに見えるため、dskr では判別できず、走査・削除ともローカルとして
  扱われ得ます
- 既定は読み取り専用です。`--allow-delete` を指定しない限り、削除・移動・
  属性変更は行わず、ファイルの中身も開きません
- 隠しファイル / フォルダと Windows / macOS のシステムファイルは、`du` と同様に
  既定で一覧・合計・出力に含まれます。除外は `--exclude-hidden` を指定して
  ください
- `--local-only` を指定すると、ネットワーク上の場所を走査せず、リンクも辿り
  ません
- ファイル名やエラーメッセージの制御文字は表示前に無害化します (端末制御や
  クリップボード操作を防ぐため)。Markdown / HTML はファイル名をエスケープし、
  HTML は外部参照のない単一ファイル、JSON / CSV は制御文字や表計算の数式を
  無害化します

詳細は [USAGE.ja.md](USAGE.ja.md) §10 を参照してください。

## パフォーマンス

| 日付 | 環境 | 結果 |
|---|---|---|
| 2026-11-29 | 1,000,000 空ファイル (warm cache, Linux) | dskr 0.5.3: 約 0.49 秒 / 最大 RSS 約 148 MiB / キャンセル約 6 ms |

測定条件・ツールのバージョン・`scripts/bench.sh` の使い方は
[BENCHMARKS.ja.md](https://github.com/QuunQuickKick/dskr/blob/main/BENCHMARKS.ja.md)
を参照してください。

## ドキュメント

| 文書 | 内容 |
|---|---|
| [USAGE.ja.md](USAGE.ja.md) | 詳細な使い方・オプション・OS 別の注意・トラブルシューティング |
| [ACCURACY.ja.md](ACCURACY.ja.md) | 集計仕様と JSON / CSV スキーマ |
| [DEVELOPMENT.ja.md](https://github.com/QuunQuickKick/dskr/blob/main/DEVELOPMENT.ja.md) | ビルド・パッケージ・リリース・CI |
| [BENCHMARKS.ja.md](https://github.com/QuunQuickKick/dskr/blob/main/BENCHMARKS.ja.md) | 性能データと測定方法 |
| [CHANGELOG.md](https://github.com/QuunQuickKick/dskr/blob/main/CHANGELOG.md) | 変更履歴 |

`dskr --help` は実行する OS に合わせたヘルプを表示します。開発者向け文書は
リポジトリに置き、配布パッケージには同梱しません。

## ビルド

```sh
cargo build --release
```

パッケージ作成・リリース・クロスチェック・オフラインビルドは
[DEVELOPMENT.ja.md](https://github.com/QuunQuickKick/dskr/blob/main/DEVELOPMENT.ja.md)
を参照してください。

## 開発

テスト・静的チェック・ソース構成・MSRV・通信コードの検証は
[DEVELOPMENT.ja.md](https://github.com/QuunQuickKick/dskr/blob/main/DEVELOPMENT.ja.md) を参照してください。

## ライセンス

MIT License。詳細は [LICENSE](LICENSE) を参照してください。
Copyright (c) 2026 QQK (<https://github.com/QuunQuickKick>).
