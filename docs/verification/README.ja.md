# 検証記録

各環境で実行した dskr の検証結果を、環境ごとのファイルに記録します。
このディレクトリの方針は Windows / WSL / Linux / macOS で共通です。

## 目的

- 実機 / WSL / CI の結果を、環境・日付・対象バージョンとともに共有する。
- PASS / FAIL / SKIP / 未実施を区別して残す。
- 詳細はここに置き、リリース要約は `CHANGELOG.md` に書く。

## ファイル

- 記録がある環境ごとに 1 ファイル (例: `windows.md`、`wsl.md`、`linux.md`、
  `macos.md`、`ci.md`)。
- 新しい記録は環境ファイルの先頭に追記する。
- 書式は [TEMPLATE.md](TEMPLATE.md) を使う。本文は日本語または英語でよい。

| 環境 | 記録 |
|---|---|
| Windows 11 / NTFS, ReFS, exFAT, FAT32 | [windows.md](windows.md) |
| WSL | [wsl.md](wsl.md) |
| Linux (ネイティブ) | 未記録 |
| macOS | 未記録 |
| CI (GitHub Actions) | [ci.md](ci.md) |

## 必須項目

| 項目 | 内容 |
|---|---|
| 日付 | `YYYY-MM-DD` (JST) |
| 環境 | OS 名、バージョン / ビルド、アーキテクチャ |
| ファイルシステム | NTFS、ext4、APFS など |
| 権限 | 通常ユーザー / 管理者 / root |
| dskr | バージョン (リリースタグ以外はコミット) |
| コマンド | 再現できる最小限のコマンド |
| 結果 | PASS / FAIL / SKIP の件数と要点 |
| 未実施 | 実行していない項目 |
| 制限 | 既知の制限や環境差 |

## サニタイズ

- ユーザー名、ホスト名、マシン名、IP / MAC アドレス、シリアル、ライセンス
  キーを書かない。
- 絶対パスは `<root>`、`%TEMP%`、`$TMPDIR`、`~` に置き換える。
- ログ、トランスクリプト、生のコマンド出力をコミットしない。
- 件数、結果、エラー種別だけを書く。
- 個人情報が写ったスクリーンショットを含めない。
- CI の run ID は公開情報なので記載してよい。
- 不明な値は `unknown` または「未検証」と書く。

## 追記手順

1. [TEMPLATE.md](TEMPLATE.md) をコピーする。
2. 環境ファイルの先頭に追記する。ファイルがなければ作成する。
3. 上の表を更新する。
4. `cargo test --test privacy` と `cargo test --test docs_links` を実行する。
