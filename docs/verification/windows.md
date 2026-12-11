# Windows

## 2026-12-11 - 名前 Arena の A/B ベンチマーク

- Environment: Windows 11 Home, build 26300, x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB
- Filesystem: local NTFS (4096 bytes/cluster), warm cache
- Privilege: standard user
- dskr: `perf/engine-improvements` (`11f192f`, engine code `8204d0e`) vs
  `perf/name-arena` (`a91dbb4`)
- Command:
  `scripts\bench-windows.ps1 -Bin <before>,<arena> -Label before,arena -Sizes 100000,1000000 -Repeats 5 -Warmup 1`
- Defender: real-time protection on, no exclusion (state recorded by the script)
- Result: medians of 5 runs, empty files, 1,000 files per directory

  | Files | Binary | wall (ms) | Peak RSS (MiB) | CPU (s) |
  |---:|---|---:|---:|---:|
  | 100,000 | before | 1,445 | 20.8 | 8.86 |
  | 100,000 | arena | 1,460 | 19.4 | 9.05 |
  | 1,000,000 | before | 14,402 | 115.1 | 89.73 |
  | 1,000,000 | arena | 14,351 | 96.4 | 89.11 |

  At 1,000,000 files the peak RSS drops by 18.7 MiB (-16%); wall and CPU time
  are unchanged within noise. `Node` shrinks from 88 to 80 bytes, and each name
  moves from an individual allocation to a chunked arena.

- Not run: cold cache, Defender exclusion, other Windows versions.
- Limitations: values are environment-dependent; do not compare directly with
  the Linux numbers.
- Logs: not committed (under `%TEMP%\dskr-bench`; TSV is gitignored).

## 2026-12-11 - 性能改善ブランチの A/B ベンチマーク

- Environment: Windows 11 Home, build 26300, x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB
- Filesystem: local NTFS (4096 bytes/cluster), warm cache
- Privilege: standard user
- dskr: 0.7.1 (`66cdde9`) vs `perf/engine-improvements` (`8204d0e`)
- Command:
  `scripts\bench-windows.ps1 -Bin <baseline>,<improved> -Label baseline,improved -Sizes 100000,1000000 -Repeats 5 -Warmup 1`
- Defender: real-time protection on, no exclusion (state recorded by the script)
- Result: medians of 5 runs, empty files, 1,000 files per directory

  | Files | Binary | wall (ms) | Peak RSS (MiB) | CPU (s) |
  |---:|---|---:|---:|---:|
  | 100,000 | baseline | 1,461 | 24.0 | 8.83 |
  | 100,000 | improved | 1,461 | 20.7 | 8.64 |
  | 1,000,000 | baseline | 14,255 | 136.6 | 86.92 |
  | 1,000,000 | improved | 14,178 | 115.0 | 86.75 |

  At 1,000,000 files the peak RSS drops by 21.6 MiB (-16%); wall and CPU time
  are unchanged within noise. The improved build removes the per-node child
  vector (`Node` 112 -> 88 bytes), the per-entry `Control` mutex, the 50 ms
  completion poll, and the duplicate hardlink map.

- Observation: absolute Windows times are much larger than the WSL2/ext4
  numbers (14.3 s vs 0.51 s wall at 1M). Both binaries open each file twice
  and Defender scans the opens; this is a hypothesis to test with the
  handle-merge work, not a conclusion.
- Not run: cold cache, Defender exclusion, power-plan changes, other Windows
  versions.
- Limitations: values are environment-dependent; do not compare directly with
  the Linux numbers.
- Logs: not committed (under `%TEMP%\dskr-bench`; TSV is gitignored).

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
