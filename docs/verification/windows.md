# Windows

## 2026-12-11 - dskr 0.7.1

- Environment: Windows 11 Home, build 26300, x86_64
- Filesystem: local NTFS, 4096 bytes/cluster
- Privilege: standard user
- dskr: 0.7.1
- Commands:
  - `cargo fmt --all -- --check` - PASS
  - `cargo clippy --all-targets -- -D warnings` - PASS
  - `cargo test --locked` - PASS (231 unit, 64 integration)
  - `cargo build --release --locked` - PASS (`dskr --version` = 0.7.1)
  - `scripts\test-windows.ps1 -SkipUnc` - 35 PASS / 0 FAIL / 1 SKIP
- Not run: TUI manual deletion (`-Manual`), UNC smoke test.
- Limitations: read-only volume, Windows 10, and ReFS are not verified.
- Logs: not committed (under `<temp>\dskr-harness`).
