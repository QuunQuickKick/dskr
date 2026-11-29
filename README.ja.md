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

```text
dskr レポート
対象       : /usr
種類       : ローカル
走査       : 30,538 項目 / 3,478 フォルダ / 1.60 秒 / 12 スレッド
合計       : 7.3 GiB (ディスク使用量) / 7.3 GiB (見かけのサイズ)
ファイル   : 30,538   フォルダ: 3,478   エラー: 0

容量の大きいフォルダ (10):
       6.8 GiB   93.6%       8134  /usr/lib
     230.2 MiB    3.1%       2210  /usr/share
     101.6 MiB    1.4%        412  /usr/bin
     ...
```

## 特徴

- **高速**: 複数スレッドで並列に調べ、ファイルの中身は読みません (Windows の
  ローカル ハードリンク検出時のみ属性を読みます)
- **正確**: ディスク使用量と見かけのサイズを集計し、ハードリンクは実体を1回
  だけ計上します (Windows のネットワークを除く)。割当サイズを取得できない
  場合は見かけのサイズで代替し、エラー一覧に記録します
- **既定は読み取り専用**: `--allow-delete` を指定しない限り、削除・移動・
  属性変更は行いません
- **隠し項目も既定で含む**: ドットファイルや Windows / macOS の隠し /
  システムファイルも集計に含みます (`du` と同じ項目を含みます)。除外するには
  `--exclude-hidden` を指定します
- **外部送信なし**: ネットワーク通信コードやテレメトリはありません (UNC /
  ネットワークドライブ指定時の OS の SMB アクセスのみ)
- **負荷を抑えられる**: スレッド数・nice・I/O 優先度・1秒あたりの処理数上限を
  指定できます
- **単一バイナリ**: ランタイム不要。SSH 先でも動作します
- **見やすい出力**: レポート / フォルダ構成 / `du` 風一覧 / Markdown / HTML / JSON / CSV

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

### 画面で操作する (TUI)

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
形式・既定値・オプションは [USAGE.ja.md](USAGE.ja.md) §5 を参照してください。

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
| `-f, --format <format>` | `report` / `tree` / `flat` / `markdown` / `html` / `json` / `csv` |
| `-o, --output FILE\|-` | 出力先 (省略時は標準出力) |
| `-t, --top N` | 表示する件数 (0 で無制限) |
| `-s, --sort <field>[:asc\|desc]` | 並び順 (既定 `size:desc`) |
| `--allow-delete` | TUI で確認付きの完全削除を許可 |
| `--lang en\|ja` | 表示言語 |

OS ごとの対応状況を含む全オプションは [USAGE.ja.md](USAGE.ja.md) §2 を参照して
ください。

## レポート形式

| 形式 | 内容 |
|---|---|
| `report` | 合計・容量の大きいフォルダ/ファイル・エラー (画面なしの既定) |
| `tree` | フォルダ構成 (ルート比%) |
| `flat` | `サイズ  割合  パス` の一覧 |
| `markdown` | 表と折りたたみのフォルダ構成を含む共有用 Markdown |
| `html` | クリックで並べ替えできる表を含む単一 HTML (外部参照なし) |
| `json` | ツリー全体の JSON |
| `csv` | フラットな行の CSV |

JSON / CSV は `schema_version` 2 で、`errors[]` は `path` + `code` を持ちます。
スキーマ、reason code、各フィールドの意味は [ACCURACY.ja.md](ACCURACY.ja.md)
§11 を参照してください。

## 表示言語

既定の表示言語は英語です。日本語で表示するには `--lang ja` または
`DSKR_LANG=ja` を指定してください。環境変数で決まらない場合は macOS / Windows
の OS 設定も参照します。詳細は [USAGE.ja.md](USAGE.ja.md) §2.3 を参照して
ください。

## プライバシーとセキュリティ

- インターネットへ通信しません。外部への送信やテレメトリはありません。外部
  通信が起こり得るのは、UNC パス / ネットワークドライブを指定した場合の OS の
  SMB アクセスのみです
- 既定は読み取り専用です。`--allow-delete` を指定しない限り、削除・移動・
  属性変更は行わず、ファイルの中身も開きません
- 隠しファイルと Windows / macOS のシステムファイルは既定で一覧・合計・出力に
  含まれます (`du` と同じ項目を含みます)。除外するには `--exclude-hidden` を
  指定してください
- `--local-only` を指定すると、ネットワーク上の場所を走査せず、リンクも辿り
  ません
- ファイル名やエラーメッセージの制御文字は表示前に無害化します (端末制御や
  クリップボード操作を防ぐため)。Markdown / HTML はファイル名をエスケープし、
  HTML は外部参照のない単一ファイル、JSON / CSV は制御文字や表計算の数式を
  無害化します

詳細は [USAGE.ja.md](USAGE.ja.md) §10 を参照してください。

## パフォーマンス

| 環境 | 結果 |
|---|---|
| WSL2 (ext4, 12 スレッド) | 30,538 ファイル / 1.6 秒 (`du -s`: 6.2 秒) |
| 1,000,000 空ファイル (warm cache, Linux) | 約 0.49 秒 / 最大 RSS 約 148 MiB / キャンセル約 6 ms |
| 負荷プリセット `low` | スレッドを CPU/4（最大8）に削減。ネットワークのみ 2,000 項目/秒 |

これらは参考値です。比較測定の条件と `scripts/bench.sh` の使い方は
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

MIT License。詳細は [LICENSE](LICENSE)。Copyright (c) 2026 QQK (<https://github.com/QuunQuickKick>)。
