# dskr vX.Y.Z

## 対象環境

- Windows のハンドルベース削除は **Windows 11 / ローカル NTFS** のみを対象とする。
  Windows 全般で安全に削除できるものではない。
- 対象外: Windows 10、ReFS、FAT、exFAT、UNC / ネットワークドライブ、
  通常ディレクトリの再帰削除、未対応の再解析ポイント。
- Windows の削除機能に触れないリリースでも、利用者に影響する対象環境・制限を
  この節に書く。

## 改善

- 利用者に見える改善を書く。
- 削除方式・安全性・対応環境の変更は、対象環境とあわせて具体的に書く。

## 安全性・対応範囲

- 失敗時の挙動、path-based fallback の有無、拒否条件を書く。
- 対象外の環境・操作・再解析ポイントを書く。
- 既知の制限や未検証事項があれば書く。

## 検証

- 実機検証した OS / ファイルシステム / 実行条件を書く。
- CI の対象 OS と結果を書く。
- MSRV、fmt、clippy の結果を書く。
- 未検証の項目は「未検証」と明記し、PASS 扱いにしない。

## 既知の制限・未検証（該当する場合）

- 例: Windows 10、ReFS、FAT、exFAT、UNC、CloseHandle 失敗の強制検証など。

## Summary (English)

- Release notes are written in Japanese; this English summary is appended to
  make the safety-critical information available to English readers. Do not
  weaken or generalize the safety conditions in translation.
- Keep this summary short, but always include the safety-critical points below.

### Supported environment

- Windows handle-based deletion applies to **Windows 11 / local NTFS only**.
  It is not a general Windows deletion guarantee.
- Out of scope: Windows 10, ReFS, FAT, exFAT, UNC / network drives, recursive
  deletion of normal directories, and unsupported reparse points.
- Even for releases that do not touch deletion, list user-visible environment
  restrictions here.

### Safety and supported scope

- `--allow-delete` is an explicit intent to delete; it does not guarantee
  deletion. Deletion is refused when verification fails (fail-closed).
- 0.5.x does not perform recursive deletion; only empty directories can be
  deleted.
- Link targets are not deleted, and descendants reached through a link are not
  deleted.
- UNC / network / unknown filesystems are refused.
- Deletion results distinguish success / refused / failed / partially deleted /
  unknown final state. Unknown is never shown as success.

### Verification

- State the OS / filesystem / conditions verified on real hardware.
- State the CI OSes and results, plus MSRV / fmt / clippy.
- Write unverified items as "not verified"; do not treat them as PASS.
