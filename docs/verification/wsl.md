# WSL

## 2026-12-10 - dskr 0.7.1

- Environment: WSL2, Debian GNU/Linux 13 (trixie), kernel 6.18.58.1-microsoft-standard-WSL2, x86_64
- Filesystem: ext4 (root), tmpfs, loop 上の FAT32 (4 KiB / 32 KiB クラスタ), exFAT (4 KiB / 64 KiB), XFS, Btrfs, ntfs-3g (block device / image file), 読み取り専用 vfat
- Privilege: 通常ユーザー (マウント操作のみ sudo)
- dskr: 0.7.1 (`release/v0.7.1`)。loop ハーネスの結果は同一コードの commit `7d78b24` で取得
- Commands:
  - `cargo fmt --all -- --check` - PASS
  - `cargo clippy --all-targets -- -D warnings` - PASS
  - `cargo test --locked` - PASS (229 unit、統合テストはすべて PASS)
  - `cargo build --release --locked` - PASS (`dskr --version` = 0.7.1)
  - `cargo check --target x86_64-pc-windows-gnu --all-targets` - PASS
  - `cargo check --target aarch64-apple-darwin --all-targets` - PASS
  - `cargo +1.85.0 check --all-targets` - PASS
  - ローカル専用ハーネス: `sudo <root>/local/linux-fs/setup.sh`、`<root>/local/linux-fs/run.sh` - PASS
  - `<root>/local/linux-fs/namespace-ro.sh` - PASS (8)
  - `DSKR_FUSE_BLOCK=<block> DSKR_FUSE_IMAGE=<image> cargo test --test linux_fuse` - PASS (2)
- Result:
  - loop ハーネス: 341 PASS / 0 FAIL / 1 SKIP
  - run.sh: 51 PASS / 0 FAIL
  - user namespace の読み取り専用 bind: 8 PASS / 0 FAIL
  - ntfs-3g: block device = `Local` (ID 収集、通常 / 再帰削除)、image file = `Unknown` (ID 未収集、削除拒否)
  - FAT32 / exFAT: 1 B と 1 KiB のクラスタ丸め、0 B = 0、64 MiB の sparse probe は全量割当
  - XFS / Btrfs: sparse 8 KiB / logical 256 MiB、ハードリンク 64 KiB を 1 回だけ計上
  - 読み取り専用 vfat / bind: 通常削除と再帰削除を `read_only_filesystem` / `ReadOnlyFilesystem` で拒否
  - マウントポイント: 親ディレクトリが 0555 でも `mount_busy`
  - `-x`: 直下のマウントを Blocked
  - `--local-only`: block-backed ntfs-3g を走査し、image-backed FUSE を Blocked
  - JSON / CSV: 全 11 マウントで `statfs` magic、`allocated_collected=true`、CSV ヘッダ
- SKIP: 読み取り専用マウントの空 / 非空 / 再帰削除 1 件 (ro のため対象外)
- Not run: TUI の手動削除、ISO9660 / UDF / SquashFS、再マウント後の FileId 照合、Windows / macOS 実機、Windows の読み取り専用ボリューム実機
- Limitations: WSL2 の loop / tmpfs 上での結果で、実機 Linux の代替にはならない。Linux は `st_blocks` 経路のため Windows 非 NTFS の `AllocationSize` 修正は未検証。ntfs-3g は FUSE。iSCSI / NBD はローカル block device と区別できない。exFAT の 256 MiB `truncate` は失敗し、64 MiB では成功した (サイズ依存の可能性)。ハーネスはリポジトリ外。
- Logs: not committed (`$TMPDIR/dskr-harness`)
