# dskr vX.Y.Z

## 対象環境

- Windows のハンドルベース削除（通常ファイル / 空フォルダ）は
  **Windows 11 / ローカル NTFS / ReFS / exFAT / FAT32** を対象とする。ローカル
  ReFS は 128-bit FileId を必須とし、exFAT / FAT32 は取得源付き 64-bit file index
  を使う。リンク / ジャンクション削除はローカル NTFS / ReFS のみ対象。
  Windows 10 とネットワーク上の ReFS / exFAT / FAT32 はこの経路の対象外。
  Windows 全般で安全に削除できるものではない。
- Windows のネットワーク共有（UNC / ネットワークドライブ）の通常削除は
  `--allow-delete` と `--allow-network-delete` を指定した TUI 専用操作で、
  SMB 共有でのみ検証済み。読み取り専用属性を観測できる共有では拒否し、
  観測できない場合はサーバー権限に従う（ServerEnforced）。Unix の
  ネットワーク FS、非 NTFS の SMB 共有、フェイルオーバー等は未検証または対象外。
- 非空フォルダの再帰削除は TUI 専用で、`--allow-delete` と
  `--allow-recursive-delete` の両方を必要とする。
  - Unix: マウント先の内容も削除される場合がある。走査順により残る場合もある。
  - Windows: reparse point のリンク自体を削除し、リンク先は残す。
  - Windows のローカル NTFS / ReFS: 読み取り専用ファイルも削除できる。
  - Windows exFAT / FAT32: 読み取り専用ファイルを含むと
    `std::fs::remove_dir_all` がアクセス拒否で失敗し、部分削除になることが
    ある（既知の制限）。
  - Windows 10、未対応の再解析ポイントは未検証または対象外。
    ネットワーク上の再帰削除は警告付きで許可されるが、サーバー再起動・
    フェイルオーバー・共有設定変更は未検証。
- 実験的な `--shared-blocks` は Linux の検証済み Btrfs single-device profile と
  Windows 11 ローカル ReFS を exact の対象とする。Windows ローカル NTFS と
  ネットワークパスは baseline（exact ではない）、ローカル exFAT / FAT32 は
  非共有として exact。resident ファイル・範囲不一致・照会失敗は baseline に戻る。
- ヘッドレス削除は提供しない。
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

- 例: Windows 10 / ネットワーク ReFS / UNC の再帰削除、exFAT / FAT32 の読み取り専用ファイルを
  含む再帰削除、CloseHandle 失敗の強制検証など。
- exFAT / FAT32 では、読み取り専用ファイルを含む再帰削除が部分削除になる
  ことがある。dskr は読み取り専用属性を変更しない。

## Summary (English)

- Release notes are written in Japanese; this English summary is appended to
  make the safety-critical information available to English readers. Do not
  weaken or generalize the safety conditions in translation.
- Keep this summary short, but always include the safety-critical points below.

### Supported environment

- Windows handle-based deletion (regular files / empty folders) applies to
  **Windows 11 / local NTFS, ReFS, exFAT, and FAT32**. Local ReFS requires a
  128-bit FileId; exFAT / FAT32 use the tagged 64-bit file index. Link / junction
  deletion applies only to local NTFS and ReFS. Windows 10 and network
  ReFS / exFAT / FAT32 are out of scope for that path. It is not a general
  Windows deletion guarantee.
- Normal deletion on Windows SMB shares (UNC / network drives) is TUI-only and
  requires both `--allow-delete` and `--allow-network-delete`. It was verified
  on SMB shares. Read-only handling is server-enforced: read-only items are
  refused when the share exposes the attribute; otherwise server ACLs apply.
  Unix network filesystems remain refused. Non-NTFS SMB shares, failover, and
  other Windows redirectors are unverified or out of scope.
- Recursive deletion of non-empty folders is TUI-only and requires both
  `--allow-delete` and `--allow-recursive-delete`.
  - Unix: mounted contents may also be deleted; depending on traversal order,
    they may remain.
  - Windows: reparse links are removed, but their targets remain.
  - Windows local NTFS / ReFS can delete read-only files.
  - Windows exFAT / FAT32 can fail with access denied when the tree contains a
    read-only file, leaving a partial deletion (known limitation).
  - Windows 10 and unsupported reparse points are unverified or out of scope. Recursive deletion on network mounts is allowed with warnings, but
    server restart / failover / share reconfiguration are unverified.
- Experimental `--shared-blocks` is exact for the verified Linux Btrfs
  single-device profile and Windows 11 local ReFS. Windows local NTFS and
  network paths use a baseline (not exact); local exFAT / FAT32 are exact as
  non-sharing. Resident files, extent mismatches, and query failures fall back
  to baseline.
- Headless deletion is not provided.
- Even for releases that do not touch deletion, list user-visible environment
  restrictions here.

### Safety and supported scope

- `--allow-delete` is an explicit intent to delete; it does not guarantee
  deletion. Normal deletion is refused when verification fails (fail-closed).
- Normal deletion re-verifies the file ID and parent-directory ID immediately
  before deleting. Pending delete, sharing violations, lock violations, and
  other cases where the final state cannot be confirmed are not reported as
  success.
- On Windows SMB shares, normal deletion with `--allow-network-delete` uses
  handle-based verification and refuses read-only items when the share exposes
  the attribute; otherwise server ACLs apply (ServerEnforced). Unix network
  filesystems remain refused. Recursive deletion allows network / unknown
  filesystems with prominent warnings.
- Recursive deletion requires both flags and typing `delete`. It uses the OS
  standard API, does not verify child file identities, and provides no progress
  or cancellation. On failure, partial deletion is possible.
- Recursive deletion delegates read-only attribute handling to the OS. NTFS can
  delete read-only files; exFAT / FAT32 can fail and leave them behind.
- Link targets are not deleted, and descendants reached through a link are not
  deleted.
- Recursive deletion reports success, failure (possibly partial), or unknown
  final state. Unknown is never shown as success, and it always rescans after
  success or failure.

### Verification

- State the OS / filesystem / conditions verified on real hardware.
- State the CI OSes and results, plus MSRV / fmt / clippy.
- Write unverified items as "not verified"; do not treat them as PASS.
