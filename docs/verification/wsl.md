# WSL

## 2026-12-21 - v0.7.10 loop filesystem comparison

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB
- Filesystem: 7 loop images on ext4 (`/dev/sdd`): vfat 4 KiB / 32 KiB
  (1 GiB / 3 GiB), exFAT 4 KiB / 64 KiB (1 GiB / 2 GiB), XFS 4 KiB (1 GiB),
  Btrfs 4 KiB (2 GiB), ntfs-3g 4 KiB (1 GiB); warm cache, sync before each
  pattern
- Privilege: standard user for scans; root wrapper for loop mount / format
- dskr: published v0.7.10 release artifact
  `dskr-0.7.10-linux-x86_64.tar.gz` (archive SHA-256
  `743ecd898f80231282805cc3b6ca13dc95df0de701b66a5f10f9b1165bdd1649`;
  static musl binary SHA-256
  `284c207b52c54b20c58be48722e2d2a9541b7ef1e6367685b69d16f0bafbe60f`)
- Command:
  - Temporary loop-image harness (outside the repository) mounted each image
    with the documented mount options and invoked `scripts/bench.sh` as the
    standard user for every mount × pattern combination.
  - Matrix: 7 mounts × 6 patterns (`empty`, `small`, `cluster`, `hidden`,
    `wide`, `hardlink`) × sizes 1,000 / 5,000 / 10,000 files; 3-run medians,
    1 warmup, depth 2.
  - Environment: `BENCH_FILES_PER_DIR=100` (1,000 for `wide`),
    `BENCH_REPEATS=3`, `BENCH_WARMUP=1`, `BENCH_TOOLS="gdu dua ncdu"`,
    `BENCH_DU=1`, `BENCH_SYNC=1`, `BENCH_STRICT=1`, `BENCH_COMMIT=v0.7.10`.
  - Tools: dskr, du (GNU coreutils) `9.7`, gdu `5.25.0`, dua `3.0.3`,
    ncdu `1.22`.
- Result: PASS
  - 38 mount × pattern runs completed with exit 0; all TSV rows had status 0
    and the release binary SHA-256 matched. vfat / exFAT `hardlink` (4 runs)
    were skipped because those filesystems do not support hard links.
  - Verified each mounted filesystem type and cluster size (`statfs`), and
    confirmed standard-user write access before measuring.
  - 1 KiB `small` baseline at 10,000 files (dskr / du): `fat32-4k`
    26 / 22 ms; `fat32-32k` 27 / 21 ms; `exfat-4k` 42 / 39 ms; `exfat-64k`
    43 / 41 ms; `xfs` 22 / 21 ms; `btrfs` 23 / 21 ms; `ntfs-fuse`
    347 / 1,255 ms.
  - Compared with v0.7.4 (2026-12-13): dskr on kernel filesystems improved
    from 23–47 ms to 22–43 ms; ntfs-3g improved from 752 ms to 347 ms (about
    2.2×). Across all patterns at 10,000 files, dskr was 20–43 ms on
    vfat/exFAT/XFS/Btrfs and 346–353 ms on ntfs-3g. On ntfs-3g, dskr was
    fastest (vs dua 559–598 ms, gdu 836–920 ms, du/ncdu about 1.24–1.28 s).
- Details:
  - Btrfs single-device 2 GiB image, 4096-byte sectorsize; ntfs-3g FUSE was
    used because the ntfs3 module is unavailable in this WSL kernel.
  - ExFAT cluster sizes (4 KiB / 64 KiB) and vfat cluster sizes (4 KiB /
    32 KiB) were verified from the mounted filesystem.
  - All loop mounts and loop devices were removed and the image files were
    deleted after the run; logs remain outside the repository.
- Not run:
  - cold cache, real Linux / macOS / Windows hardware, other filesystems or
    cluster-size profiles, CI. The existing Btrfs shared-block reference was
    not rerun in this entry.
- Limitations:
  - Values depend on WSL2 / kernel / warm cache / loop-on-ext4; `ntfs-3g` is
    FUSE, not in-kernel NTFS. Allocated size differs on vfat / exFAT due to
    cluster rounding; tables compare time, not size.
- Logs: not committed (`~/dskr-fs-bench-v0710/logs`; 38 TSV/summary pairs,
  outside the repository)

## 2026-12-21 - v0.7.10 release artifact benchmarks

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB
- Filesystem: ext4 (`/dev/sdd`, 4096-byte block), warm cache; Btrfs 2 GiB
  single-device loop image for the shared-block run
- Privilege: standard user; Btrfs loop mount via root
- dskr: published v0.7.10 release artifact
  `dskr-0.7.10-linux-x86_64.tar.gz` (archive SHA-256
  `743ecd898f80231282805cc3b6ca13dc95df0de701b66a5f10f9b1165bdd1649`;
  static musl binary SHA-256
  `284c207b52c54b20c58be48722e2d2a9541b7ef1e6367685b69d16f0bafbe60f`)
- Commands:
  - `scripts/bench.sh` with `<release>/dskr`:
    - `BENCH_BASE=~/dskr-bench BENCH_SIZES="10000 100000 1000000" BENCH_FILES_PER_DIR=1000 BENCH_FILE_SIZE=1024 BENCH_REPEATS=5 BENCH_WARMUP=1 BENCH_TOOLS="gdu dua ncdu" BENCH_STRICT=1 BENCH_COMMIT=v0.7.10`
    - `BENCH_BASE=~/dskr-bench-v0710-0b BENCH_SIZES=1000000 BENCH_FILES_PER_DIR=1000 BENCH_FILE_SIZE=0 BENCH_REPEATS=5 BENCH_WARMUP=1 BENCH_TOOLS="gdu dua ncdu" BENCH_CANCEL_AFTER_MS=100 BENCH_STRICT=1 BENCH_COMMIT=v0.7.10`
    - hidden 100,000 × 0 B with `BENCH_BASE=~/dskr-bench-v0710-hidden BENCH_SIZES=100000 BENCH_FILES_PER_DIR=1000 BENCH_FILE_SIZE=0 BENCH_HIDDEN_RATIO=100` (and the same repeats / tools / strict / commit as above), once with default arguments and once with `BENCH_DSKR_ARGS=--exclude-hidden`
  - `scripts/bench-shared-blocks.sh --binary <release>/dskr --commit v0.7.10`
    (the root wrapper mounts the loop image and drops to the standard user for
    the tests and measurements)
- Result: PASS (`BENCH_STRICT=1`, all measurements exit 0; medians of 5 runs,
  1,000 files per directory, default JSON output, gdu `5.25.0`, dua `3.0.3`,
  ncdu `1.22`, du (GNU coreutils) `9.7`):

  | Data | Tool | wall (ms) | max RSS (MiB) | CPU (s) |
  |---|---|---:|---:|---:|
  | 10,000 × 1 KiB | dskr | 22 | 2.7 | 0.02 |
  | | du | 21 | 2.3 | 0.00 |
  | | gdu | 42 | 8.6 | 0.02 |
  | | dua | 42 | 3.5 | 0.07 |
  | | ncdu | 21 | 2.5 | 0.00 |
  | 100,000 × 1 KiB | dskr | 49 | 8.3 | 0.17 |
  | | du | 116 | 2.4 | 0.07 |
  | | gdu | 74 | 56.4 | 0.35 |
  | | dua | 344 | 3.7 | 0.94 |
  | | ncdu | 118 | 2.5 | 0.09 |
  | 1,000,000 × 0 B | dskr | 271 | 63.5 | 1.80 |
  | | du | 1,118 | 2.6 | 1.08 |
  | | gdu | 395 | 627.6 | 3.49 |
  | | dua | 4,157 | 4.2 | 10.61 |
  | | ncdu | 1,157 | 2.6 | 1.11 |
  | 1,000,000 × 1 KiB | dskr | 341 | 63.5 | 1.74 |
  | | du | 1,032 | 2.6 | 1.01 |
  | | gdu | 401 | 622.3 | 3.66 |
  | | dua | 4,100 | 4.2 | 10.45 |
  | | ncdu | 1,116 | 2.5 | 1.07 |

  - Cancel response (1,000,000 × 0 B, SIGINT after 100 ms, single run): 4 ms.
  - Hidden 100,000 × 0 B: default 46 ms / 8.4 MiB / 0.07 s CPU;
    `--exclude-hidden` 19 ms / 2.8 MiB / 0.00 s CPU.
  - Shared blocks: Btrfs tests `4 passed; 0 failed`; preflight exact and
    allocated/logical invariance passed. small-clones (10,000 × 16 KiB, 50%
    clones): report plain 21 ms / 2.9 MiB vs `--shared-blocks` 42 ms / 5.7 MiB;
    JSON plain 23 ms / 2.8 MiB vs shared 45 ms / 5.4 MiB and shared-once
    46 ms / 5.4 MiB. large-clones (8 × 64 MiB) and partial-rewrite
    (4 × 64 MiB + 4 KiB) were 17–18 ms.
  - ext4 reference (10,000 × 16 KiB): report plain 20 ms vs shared 24 ms; JSON
    plain 22 ms vs shared / shared-once 23 ms; median RSS 2.8–2.9 MiB.
  - Reused the existing 100,000 / 1,000,000 × 1 KiB fixtures after updating
    old marker records to the current 7-field format; generated the 10,000 ×
    1 KiB, 1,000,000 × 0 B, and hidden fixtures fresh.
- Not run:
  - native Linux / macOS / Windows, cold cache, XFS reflink, other Btrfs
    profiles, Windows ReFS shared-block benchmarks, CI.
- Limitations:
  - Values depend on the WSL2 / kernel / warm-cache environment.
  - RSS is sampled every 10 ms; the 4- and 8-file shared-block scenarios report
    `0.0` MiB below resolution.
- Logs: not committed (under `<tmp>` and `~/dskr-bench*`; raw TSVs are outside
  the repository)

## 2026-12-21 - Release prep v0.7.10 Linux packages

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0; `musl-tools`, `rpm`,
  `cpio`, `dpkg-deb` installed
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: version `0.7.10` (`Cargo.toml` / `Cargo.lock` updated)
- Commands:
  - `cargo test --release --locked --offline` (glibc host)
  - `cargo test --release --locked --offline --target x86_64-unknown-linux-musl`
  - `bash scripts/gen-licenses.sh`
  - `CARGO_NET_OFFLINE=true bash scripts/build-linux.sh --all`
  - `bash scripts/verify-linux-packages.sh dist`
- Result:
  - PASS: glibc and static musl release tests passed after the version bump.
  - PASS: `gen-licenses.sh` output matched the committed
    `THIRD-PARTY-LICENSES.md` (hash unchanged).
  - PASS: `scripts/build-linux.sh --all` produced
    `dskr-0.7.10-linux-x86_64.tar.gz`, `dskr_0.7.10-1_amd64.deb`, and
    `dskr-0.7.10-1.x86_64.rpm`; `verify-linux-packages.sh dist` passed.
- Details:
  - Verified package names, version output, bundled docs, static musl linking,
    and all three package formats for the release version.
  - `rpmbuild` emitted the same non-fatal WSL RPM database permission warning;
    the package was still generated and verified.
- Not run:
  - Native Linux / macOS runtime checks, macOS packages, GitHub Actions CI,
    or tag / release publishing.
- Limitations:
  - Packages are generated under the WSL checkout and are not committed;
    release signing/notarization/publication was not performed.
- Logs: not committed (`<tmp>` build/test/package outputs)

## 2026-12-21 - x86_64-unknown-linux-musl static target validation

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0; target
  `x86_64-unknown-linux-musl` installed; `musl-tools`, `rpm`, `cpio`,
  `dpkg-deb` installed
- Filesystem: ext4, 4096-byte block, warm cache (Linux musl build output)
- Privilege: standard user
- dskr: branch `feature/local-locale-generated-time` (`9a0bcf4`)
- Fixture: `<temp-small-fixture>` (1 file) for smoke / timestamp check
- Commands:
  - `cargo check --locked --offline --all-targets --target x86_64-unknown-linux-musl`
  - `cargo check --locked --offline --all-targets --features probe
    --target x86_64-unknown-linux-musl`
  - `cargo test --release --locked --offline --target x86_64-unknown-linux-musl`
  - `CARGO_NET_OFFLINE=true bash scripts/build-linux.sh --all`
  - `bash scripts/verify-linux-packages.sh dist`
  - `nm <musl-binary>` network symbol check
  - `dskr <temp-small-fixture> --no-tui --format markdown --lang en
    --color never --depth 0 --top 1`
- Result:
  - PASS: `cargo check` succeeded both without and with `probe`, all targets.
  - PASS: release tests passed under static musl (lib `420`, `cli_output` `33`,
    and all other applicable integration tests; Windows-only tests excluded).
  - PASS: `scripts/build-linux.sh --all` produced static musl `tar.gz`, `.deb`,
    and `.rpm`; `verify-linux-packages.sh dist` passed for all three.
  - PASS: generated binary was statically linked (`ldd`), and `nm` found no
    `connect` / `socket` / `getaddrinfo` / `bind` / `listen` / `accept`
    symbols.
  - Markdown smoke output used local time (UTC+09:00) with musl's available C
    locale fallback: `Generated: 12/21/26 13:43:14`.
- Details:
  - Verified the new thread-local locale path (`newlocale` / `uselocale` /
    `freelocale`) and all output/scan code compile and run under static musl.
  - WSL `rpmbuild` emitted a non-fatal RPM database permission warning; the
    `.rpm` was still generated and passed package verification.
  - No repository source changes were required for musl; this confirms the
    current branch and Linux packaging path.
- Not run:
  - Native Linux or macOS runtime suites, Windows real-volume tests, or CI.
- Limitations:
  - musl's minimal locale data does not provide `en_US.UTF-8`; available C
    locale formatting is used while timezone conversion remains local. Logs
    and packages are under WSL home/workspace outside the repository and are
    not committed.
- Logs: not committed (`<tmp>` check/build/package outputs)

## 2026-12-21 - Pre-release review fixes check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: branch `feature/local-locale-generated-time`
- Fixture: `<temp-small-fixture>` and a two-directory hardlink fixture
  (64 KiB hardlinked file)
- Commands:
  - `cargo test --release --locked --offline`
  - `cargo build --release --locked --offline`
  - `dskr <hardlink-fixture> --no-tui --format json --shared-blocks
    --threads 4`
  - `dskr <temp-small-fixture> --no-tui --format markdown --lang en
    --color never --depth 0 --top 1`
- Result:
  - PASS: glibc release tests passed.
  - Hardlink fixture with `--shared-blocks --threads 4` reported root
    allocated `65536`, `shared_blocks_once` `65536`, `exact=true`,
    `baseline=false`; child allocations summed to `65536` (not doubled).
  - Localized Markdown timestamp still rendered in en_US local format
    (`12/21/2026 01:23:51 PM`).
  - Linux unit test confirmed directory open rejects regular files and FIFOs
    without blocking.
- Details:
  - Verified cross-worker hardlink shared-record collapse and per-thread
    locale formatting after the review fixes on Linux.
- Not run:
  - Linux musl runtime, native Linux / macOS runtime, Windows mounted-volume
    scenarios, or CI.
- Limitations:
  - WSL tests cover ext4 only; ReFS / mounted-volume fixes are covered by code
    review and compile checks on this host.
- Logs: not committed (`<tmp>` check outputs)

## 2026-12-21 - Localize human-readable generated timestamps check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Locale: `LANG=en_US.UTF-8`; local timezone UTC+09:00
- Fixture: `<temp-small-fixture>` (1 file)
- Commands:
  - `cargo test --release --locked --offline`
  - `cargo build --release --locked --offline`
  - `dskr <temp-small-fixture> --no-tui --format <report|markdown|html|json>
    --lang en --color never --top 1` (with `--depth 0` for Markdown / HTML)
- Result:
  - PASS: glibc release tests passed.
  - Text report, Markdown, and HTML showed local OS-locale timestamps such as
    `12/21/2026 12:43:06 PM` (en_US.UTF-8, UTC+09:00).
  - JSON `generated_at` remained UTC ISO-8601, for example
    `2026-12-21T03:43:06.390Z`.
- Details:
  - Verified per-thread locale formatting (`newlocale` / `uselocale` /
    `strftime` / `freelocale`) and local timezone conversion on Linux.
- Not run:
  - Linux musl runtime, native Linux / macOS runtime, non-en_US Unix locales,
    cold-cache benchmarks, CI.
- Limitations:
  - Unix formatting depends on installed locales; unavailable locale settings
    fall back to the process C locale or fixed local format.
- Logs: not committed (`<tmp>` check outputs)

## 2026-12-21 - Apply HTML escaping while rendering embedded trees check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: baseline binary from `perf/tree-render-scratch` (`23cda45`) vs
  `perf/tree-html-direct` (`e4c962f`)
- Fixtures: `<fixture-100k>` (100,000 files) and `<fixture-1m>` (1,000,000
  files)
- Commands:
  - `cargo test --release --locked --offline`
  - `cargo build --release --locked --offline`
  - `dskr <fixture> --no-tui --format <html|markdown> --color never
    --depth 2 --top 0 --output /dev/null` (11 interleaved runs for 100k,
    7 for 1M)
- Result:
  - PASS: glibc release tests passed.
  - `<fixture-100k>` HTML depth 2: `207.7 -> 185.3 ms` (`10.8%` faster;
    average `7.3%` faster); Markdown `163.9 -> 153.2 ms` (`6.5%` faster;
    average `5.4%` faster).
  - `<fixture-1m>` HTML depth 2: `812.2 -> 775.2 ms` (`4.6%` faster;
    average `4.4%` faster).
  - `<fixture-1m>` Markdown depth 2: high run-to-run variance under host
    load (median negative, average `4.4%` faster); not used as the primary
    WSL result.
- Details:
  - Verified render-time HTML escaping for embedded Markdown / HTML trees
    on Linux; 100k gains were consistent with skipping the second full-tree
    escape scan.
- Not run:
  - Linux musl runtime, native Linux / macOS runtime, cold-cache
    benchmarks, CI.
- Limitations:
  - Single WSL2 host, warm cache; WSL 1M runs had severe load variance.
    Logs and temporary binaries are outside the repository and not
    committed.
- Logs: not committed (`<tmp>` build/test/benchmark outputs)

## 2026-12-21 - Preallocate tree output from visible node count check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: baseline binary from `perf/escape-byte-table` (`066354e`) vs
  `perf/tree-render-scratch` (`23cda45`)
- Fixtures: `<fixture-100k>` (100,000 files) and `<fixture-1m>` (1,000,000
  files)
- Commands:
  - `cargo test --release --locked --offline`
  - `cargo build --release --locked --offline`
  - `dskr <fixture> --no-tui --format tree --color never
    --depth <0|2> --top 0 --output /dev/null` (9 interleaved runs for 1M,
    13 for 100k)
- Result:
  - PASS: glibc release tests passed.
  - `<fixture-1m>` depth 2: `303.9 -> 304.9 ms` (`-0.3%`, neutral; average
    `0.1%` faster).
  - `<fixture-100k>` depth 2: `34.0 -> 33.7 ms` (`0.6%` faster; average
    `0.4%` faster).
  - `<fixture-1m>` depth 0: `134.1 -> 133.1 ms` (`0.7%` faster; neutral
    guard).
- Details:
  - Verified output preallocation compiles and passes tests on Linux. No
    meaningful runtime gain was observed on WSL, consistent with Linux
    large-buffer reallocation avoiding the copy cost seen on Windows.
- Not run:
  - Linux musl runtime, native Linux / macOS runtime, cold-cache
    benchmarks, CI.
- Limitations:
  - Single WSL2 host, warm cache; preallocation benefit is allocator- and
    platform-dependent and was neutral here. Logs and temporary binaries
    are outside the repository and not committed.
- Logs: not committed (`<tmp>` build/test/benchmark outputs)

## 2026-12-21 - Use lookup table for Markdown code escaping check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: baseline binary from `perf/output-row-chunk` (`3a33f3c`) vs
  `perf/escape-byte-table` (`066354e`)
- Fixtures: `<fixture-100k>` (100,000 files) and `<fixture-1m>` (1,000,000
  files)
- Commands:
  - `cargo test --release --locked --offline`
  - `cargo build --release --locked --offline`
  - `dskr <fixture> --no-tui --format markdown --color never
    --depth <0|2> --top 0 --output /dev/null` (21 interleaved runs for
    100k, 7 for 1m depth 0)
  - Markdown output comparisons at 100k for depth 0 and 2
- Result:
  - PASS: glibc release tests passed.
  - `<fixture-100k>` depth 0: `49.0 -> 48.4 ms` (`1.2%` faster; average
    `1.2%`); depth 2: `69.5 -> 68.8 ms` (`1.0%` faster; average `0.4%`).
  - `<fixture-1m>` depth 0: `525.9 -> 520.9 ms` (`0.9%` faster; average
    `0.8%`); an earlier 5-run pass measured `523.4 -> 514.0 ms` (`1.8%`
    faster).
  - Output equivalence: 100k depth 0 / 2 had equal line counts and only
    one generated-metadata line differed in each comparison.
- Details:
  - Verified the Markdown code escaping lookup table on Linux across list
    and embedded-tree output.
- Not run:
  - Linux musl runtime, native Linux / macOS runtime, stable 1M depth-2
    timings, cold-cache benchmarks, CI.
- Limitations:
  - Single WSL2 host, warm cache; WSL timings were noisy and 1M depth-2
    runs were not used due to load variance. Gains are smaller than on
    Windows. Logs and temporary binaries are outside the repository and
    not committed.
- Logs: not committed (`<tmp>` build/test/benchmark outputs)

## 2026-12-21 - Batch human-readable list rows before writing check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: baseline binary from `perf/tree-render-buffer` (`36d90f4`) vs
  `perf/output-row-chunk` (`3a33f3c`)
- Fixtures: `<fixture-100k>` (100,000 files) and `<fixture-1m>` (1,000,000
  files)
- Commands:
  - `cargo test --release --locked --offline`
  - `cargo build --release --locked --offline`
  - `dskr <fixture> --no-tui --format <flat|report|markdown|html>
    --color never --depth 0 --top 0 --output /dev/null`
    (7 interleaved runs for 1M, 11 for 100k)
- Result:
  - PASS: glibc release tests passed.
  - `<fixture-1m>` flat `554.9 -> 548.9 ms` (`1.1%` faster; average `0.7%`);
    report `535.3 -> 532.3 ms` (`0.6%`, average `0.7%`); Markdown
    `531.2 -> 528.3 ms` (`0.5%`, average `0.9%`); HTML `545.0 -> 542.7 ms`
    (`0.4%`, average `0.6%`).
  - `<fixture-100k>` flat `49.0 -> 48.6 ms` (`0.9%`, average `1.5%`);
    Markdown `48.4 -> 47.8 ms` (`1.1%`, average `0.4%`).
- Details:
  - Confirmed chunked row buffering for report / flat / Markdown / HTML on
    Linux; gains are small and consistent with lower per-row write overhead.
- Not run:
  - Linux musl runtime, native Linux / macOS runtime, cold-cache
    benchmarks, CI.
- Limitations:
  - Single WSL2 host, warm cache; small gains, single-host noise. Timings
    include process startup. Logs and temporary binaries are outside the
    repository and not committed.
- Logs: not committed (`<tmp>` build/test/benchmark outputs)

## 2026-12-21 - Reuse tree prefix buffer and reserve tree output check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: baseline binary from `perf/path-ascii-fast` (`4a1911b`) vs
  `perf/tree-render-buffer` (`36d90f4`)
- Fixtures: `<fixture-100k>` (100,000 files) and `<fixture-1m>` (1,000,000
  files)
- Commands:
  - `cargo test --release --locked --offline`
  - `cargo build --release --locked --offline`
  - `dskr <fixture> --no-tui --format tree --color never --depth <N>
    --top <N> --output /dev/null` (interleaved runs; 9 runs for 1M, 11 for
    100k)
  - Byte comparisons of tree output at depth 1 / 2 with `--top 0` and
    `--top 20`
- Result:
  - PASS: glibc release tests passed.
  - `<fixture-1m>` `--depth 2 --top 0`: median `311.5 -> 302.2 ms` (`3.0%`
    faster; average `3.2%` faster).
  - `<fixture-100k>` `--depth 2 --top 0`: `35.1 -> 34.4 ms` (`1.8%` faster;
    average `1.3%` faster).
  - `<fixture-1m>` `--depth 2 --top 7`: `133.3 -> 133.4 ms` (neutral).
  - `<fixture-100k>` `--depth 0 --top 0`: `17.4 -> 17.4 ms` (neutral).
  - Output equivalence: byte-identical for 100k depth 2 top 0
    (`3,791,755` bytes), depth 1 top 0 (`4,755` bytes), and depth 2 top 20
    (`16,663` bytes).
- Details:
  - Verified mutable tree prefix reuse, output reserve, and direct file
    count formatting on Linux.
- Not run:
  - Linux musl runtime, native Linux / macOS runtime, cold-cache
    benchmarks, CI.
- Limitations:
  - Single WSL2 host, warm cache; gains require large rendered tree output.
    Timings include process startup. Logs and temporary binaries are outside
    the repository and not committed.
- Logs: not committed (`<tmp>` build/test/benchmark outputs)

## 2026-12-21 - Fast-path ASCII OsStr lossy conversion in paths check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: baseline binary from `perf/text-root-path-cache` (`1e10ffa`) vs
  `perf/path-ascii-fast` (`4a1911b`)
- Fixture: `<fixture-100k>` (100,000 files, 100 directories x 1,000)
- Commands:
  - `cargo test --release --locked --offline`
  - `cargo build --release --locked --offline`
  - `dskr <fixture-100k> --no-tui --format <flat|report> --top 0
    --output /dev/null` and Markdown / HTML `--depth 0 --top 0`
    (15 interleaved runs each)
- Result:
  - PASS: glibc release tests passed.
  - flat median `48.2 -> 47.7 ms` (`1.0%` faster); report
    `48.2 -> 48.0 ms` (`0.3%`); Markdown `47.8 -> 47.5 ms` (`0.8%`); HTML
    `49.1 -> 49.2 ms` (`-0.1%`, neutral).
- Details:
  - Confirmed ASCII path components take the direct byte path on Linux as
    well as Windows; gains are small.
- Not run:
  - Linux musl runtime, native Linux / macOS runtime, cold-cache
    benchmarks, CI.
- Limitations:
  - Single WSL2 host, warm cache, 15 runs; timings include process startup.
    Logs and temporary binaries are outside the repository and not
    committed.
- Logs: not committed (`<tmp>` build/test/benchmark outputs)

## 2026-12-21 - Reuse sanitized root prefix for report and flat paths check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: baseline binary from `perf/output-root-path-cache` (`98c71f3`) vs
  `perf/text-root-path-cache` (`1e10ffa`)
- Fixture: `<fixture-100k>` (100,000 files, 100 directories x 1,000)
- Commands:
  - `cargo test --release --locked --offline`
  - `cargo build --release --locked --offline`
  - `dskr <fixture-100k> --no-tui --format <flat|report> --color never
    --top 0 --output /dev/null` (15 interleaved runs)
- Result:
  - PASS: glibc release tests passed.
  - flat median `51.0 -> 49.3 ms` (`3.2%` faster); report
    `50.9 -> 48.7 ms` (`4.4%` faster).
- Details:
  - Verified cached sanitized root prefix reuse on Linux for report / flat.
- Not run:
  - Linux musl runtime, native Linux / macOS runtime, cold-cache
    benchmarks, CI.
- Limitations:
  - Single WSL2 host, warm cache, 15 runs; timings include process startup.
    Logs and temporary binaries are outside the repository and not
    committed.
- Logs: not committed (`<tmp>` build/test/benchmark outputs)

## 2026-12-21 - Cache escaped root prefixes for Markdown and HTML rows check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: baseline binary from `perf/html-row-integers` (`071f4be`) vs
  `perf/output-root-path-cache` (`98c71f3`)
- Fixture: `<fixture-100k>` (100,000 files, 100 directories x 1,000)
- Commands:
  - `cargo test --release --locked --offline`
  - `cargo build --release --locked --offline`
  - `dskr <fixture-100k> --no-tui --format <markdown|html> --color never
    --depth <0|2> --top 0 --output /dev/null` (7 interleaved runs)
- Result:
  - PASS: glibc release tests passed.
  - Markdown depth 0: `51.4 -> 48.0 ms` (`6.7%` faster); depth 2:
    `72.8 -> 68.4 ms` (`6.1%`).
  - HTML depth 0: `53.2 -> 49.5 ms` (`7.0%` faster); depth 2:
    `74.3 -> 71.3 ms` (`4.1%`).
- Details:
  - Verified escaped-root prefix reuse on Linux across list-only and
    embedded-tree Markdown / HTML output.
- Not run:
  - Linux musl runtime, native Linux / macOS runtime, cold-cache
    benchmarks, CI.
- Limitations:
  - Single WSL2 host, warm cache, 7 runs; timings include process startup.
    Logs and temporary binaries are outside the repository and not
    committed.
- Logs: not committed (`<tmp>` build/test/benchmark outputs)

## 2026-12-21 - Append HTML numeric attributes without format machinery check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: baseline binary from `perf/tree-osstr-sanitize` (`f91df96`) vs
  `perf/html-row-integers` (`071f4be`)
- Fixture: `<fixture-100k>` (100,000 files, 100 directories x 1,000)
- Commands:
  - `cargo test --release --locked --offline`
  - `cargo build --release --locked --offline`
  - `dskr <fixture-100k> --no-tui --format html --color never
    --depth <0|2> --top 0 --output /dev/null` (7 interleaved runs)
- Result:
  - PASS: glibc release tests passed.
  - HTML depth 0: `53.2 -> 51.9 ms` (`2.5%` faster); depth 2:
    `75.1 -> 74.3 ms` (`1.0%` faster).
- Details:
  - Verified direct integer digit output for HTML data attributes on Linux.
- Not run:
  - Linux musl runtime, native Linux / macOS runtime, cold-cache
    benchmarks, CI.
- Limitations:
  - Single WSL2 host, warm cache, 7 runs; gains are smaller than on
    Windows. Logs and temporary binaries are outside the repository and not
    committed.
- Logs: not committed (`<tmp>` build/test/benchmark outputs)

## 2026-12-21 - Avoid lossy conversion for ASCII tree names check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: baseline binary from `perf/tree-size-cache` (`b44d99e`) vs
  `perf/tree-osstr-sanitize` (`f91df96`)
- Fixture: `<fixture-100k>` (100,000 files, 100 directories x 1,000)
- Commands:
  - `cargo test --release --locked --offline`
  - `cargo build --release --locked --offline`
  - `dskr <fixture-100k> --no-tui --format <tree|markdown|html> --color
    never --depth 2 --top 0 --output /dev/null` (7 interleaved runs)
- Result:
  - PASS: glibc release tests passed.
  - tree depth 2: `36.5 -> 35.7 ms` (`2.2%` faster); Markdown
    `74.9 -> 75.1 ms` (`-0.2%`, neutral); HTML `76.4 -> 74.9 ms` (`2.0%`).
- Details:
  - Confirmed ASCII tree names avoid the lossy conversion path on Linux;
    gains are small and format-dependent.
- Not run:
  - Linux musl runtime, native Linux / macOS runtime, cold-cache
    benchmarks, CI.
- Limitations:
  - Single WSL2 host, warm cache, 7 runs; timings include process startup.
    Logs and temporary binaries are outside the repository and not
    committed.
- Logs: not committed (`<tmp>` build/test/benchmark outputs)

## 2026-12-21 - Reuse cached size and percent formatting in tree rows check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: baseline binary from `perf/output-size-cache` (`1d5ff50`) vs
  `perf/tree-size-cache` (`b44d99e`)
- Fixture: `<fixture-100k>` (100,000 files, 100 directories x 1,000)
- Commands:
  - `cargo test --release --locked --offline`
  - `cargo build --release --locked --offline`
  - `dskr <fixture-100k> --no-tui --format <tree|markdown|html> --color
    never --depth 2 --top 0 --output /dev/null` (7 interleaved runs)
- Result:
  - PASS: glibc release tests passed.
  - tree depth 2: `53.6 -> 36.2 ms` (`32.4%` faster); Markdown
    `92.1 -> 74.9 ms` (`18.7%` faster); HTML `93.9 -> 76.2 ms` (`18.8%`).
- Details:
  - Verified per-directory size and percent formatting caches in tree rows
    on Linux; gains were larger than on Windows.
- Not run:
  - Linux musl runtime, native Linux / macOS runtime, cold-cache
    benchmarks, CI.
- Limitations:
  - Single WSL2 host, warm cache, 7 runs; timings include process startup.
    Logs and temporary binaries are outside the repository and not
    committed.
- Logs: not committed (`<tmp>` build/test/benchmark outputs)

## 2026-12-21 - Cache formatted size values across rows check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: baseline source from `perf/output-top-prealloc` (`27d1832`) vs
  `perf/output-size-cache` (`1d5ff50`), both built locally
- Fixture: `<fixture-100k>` (100,000 files, 100 directories x 1,000)
- Commands:
  - `cargo test --release --locked --offline`
  - `cargo build --release --locked --offline`
  - `dskr <fixture-100k> --no-tui --format <flat|report> --top 0
    --output /dev/null` and Markdown / HTML `--depth 0 --top 0`
    (15 interleaved runs each)
- Result:
  - PASS: glibc release tests passed.
  - flat median `64.7 -> 51.3 ms` (`20.6%` faster); report
    `63.0 -> 50.9 ms` (`19.3%` faster); Markdown `65.1 -> 51.8 ms` (`20.4%`);
    HTML `67.3 -> 53.8 ms` (`20.0%`).
- Details:
  - Verified the size-format cache on Linux against a fresh baseline build
    from the parent commit; all four output formats showed about 20% gains.
- Not run:
  - Linux musl runtime, native Linux / macOS runtime, cold-cache
    benchmarks, CI.
- Limitations:
  - Single WSL2 host, warm cache, 15 runs; timings include process startup.
    Logs and temporary binaries are outside the repository and not
    committed.
- Logs: not committed (`<tmp>` build/test/benchmark outputs)

## 2026-12-21 - Preallocate report and Markdown/HTML top lists check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: baseline binary from `perf/output-flat-prealloc` (`26cba49`) vs
  `perf/output-top-prealloc` (`d70861e`)
- Fixture: `<fixture-100k>` (100,000 files, 100 directories x 1,000)
- Commands:
  - `cargo test --release --locked --offline`
  - `cargo build --release --locked --offline`
  - `dskr <fixture-100k> --no-tui --format <report|markdown|html>
    --color never --top 0 --output /dev/null` (15 interleaved runs)
- Result:
  - PASS: glibc release tests passed.
  - report median `63.1 -> 63.2 ms` (`-0.1%`, neutral); Markdown
    `65.2 -> 65.1 ms` (`+0.2%`); HTML `68.8 -> 67.7 ms` (`+1.6%`).
- Details:
  - Confirmed no regression on Linux; the clear median gains were observed
    in the Windows run.
- Not run:
  - Linux musl runtime, native Linux / macOS runtime, cold-cache
    benchmarks, CI.
- Limitations:
  - Single WSL2 host, warm cache, 15 runs; timings include process startup.
    Logs and temporary binaries are outside the repository and not
    committed.
- Logs: not committed (`<tmp>` build/test/benchmark outputs)

## 2026-12-21 - Preallocate flat entry vector and skip shrink copy check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: baseline binary from `perf/output-percent-cache` (`490f713`) vs
  `perf/output-flat-prealloc` (`26cba49`)
- Fixture: `<fixture-100k>` (100,000 files, 100 directories x 1,000)
- Commands:
  - `cargo test --release --locked --offline`
  - `cargo build --release --locked --offline`
  - `dskr <fixture-100k> --no-tui --format flat --color never --top 0
    --output /dev/null` (31 interleaved runs)
- Result:
  - PASS: glibc release tests passed.
  - flat median `63.9 -> 64.0 ms` (`-0.3%`, neutral); average improved
    about `2.4%`.
- Details:
  - Confirmed no regression on Linux; the clear median gain was specific to
    the Windows run.
- Not run:
  - Linux musl runtime, native Linux / macOS runtime, cold-cache
    benchmarks, CI.
- Limitations:
  - Single WSL2 host, warm cache, 31 runs; timings include process startup.
    Logs and temporary binaries are outside the repository and not
    committed.
- Logs: not committed (`<tmp>` build/test/benchmark outputs)

## 2026-12-21 - Cache formatted percentage values across rows check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: baseline binary from `perf/markdown-escape-fastpath` (`fc27bc5`) vs
  `perf/output-percent-cache` (`490f713`)
- Fixture: `<fixture-100k>` (100,000 files, 100 directories x 1,000)
- Commands:
  - `cargo test --release --locked --offline`
  - `cargo build --release --locked --offline`
  - `dskr <fixture-100k> --no-tui --format <flat|report> --top 0
    --output /dev/null` and Markdown / HTML `--depth 0 --top 0`
    (7 interleaved runs each)
- Result:
  - PASS: glibc release tests passed.
  - flat median `68.3 -> 63.2 ms` (`7.5%` faster); report
    `68.1 -> 63.8 ms` (`6.4%` faster); Markdown `68.8 -> 65.1 ms` (`5.5%`);
    HTML `74.1 -> 67.6 ms` (`8.8%`).
- Details:
  - Verified the percentage formatting cache on Linux across report / flat /
    Markdown / HTML row loops.
- Not run:
  - Linux musl runtime, native Linux / macOS runtime, cold-cache
    benchmarks, CI.
- Limitations:
  - Single WSL2 host, warm cache, 7 runs; timings include process startup.
    Logs and temporary binaries are outside the repository and not
    committed.
- Logs: not committed (`<tmp>` build/test/benchmark outputs)

## 2026-12-21 - Byte-scan Markdown code escaping check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: baseline binary from `perf/html-escape-fastpath` (`175cfcc`) vs
  `perf/markdown-escape-fastpath` (`fc27bc5`)
- Fixture: `<fixture-100k>` (100,000 files, 100 directories x 1,000)
- Commands:
  - `cargo test --release --locked --offline`
  - `cargo build --release --locked --offline`
  - `dskr <fixture-100k> --no-tui --format markdown --color never
    --depth <0|2> --top 0 --output /dev/null` (7 interleaved runs)
- Result:
  - PASS: glibc release tests passed.
  - Markdown depth 0: `70.7 -> 68.2 ms` (`3.6%` faster); depth 2:
    `110.7 -> 108.1 ms` (`2.4%` faster).
- Details:
  - Verified byte-scan Markdown escaping on Linux across list-only and
    embedded-tree output.
- Not run:
  - Linux musl runtime, native Linux / macOS runtime, cold-cache
    benchmarks, CI.
- Limitations:
  - Single WSL2 host, warm cache, 7 runs; timings include process startup.
    Logs and temporary binaries are outside the repository and not
    committed.
- Logs: not committed (`<tmp>` build/test/benchmark outputs)

## 2026-12-21 - Fast-path HTML escaping for plain text check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: baseline binary from `perf/sanitize-ascii-fastpath` (`ff4a46d`) vs
  `perf/html-escape-fastpath` (`175cfcc`)
- Fixture: `<fixture-100k>` (100,000 files, 100 directories x 1,000)
- Commands:
  - `cargo test --release --locked --offline`
  - `cargo build --release --locked --offline`
  - `dskr <fixture-100k> --no-tui --format html --color never
    --depth <0|2> --top 0 --output /dev/null` (7 interleaved runs)
- Result:
  - PASS: glibc release tests passed.
  - HTML depth 0: `79.7 -> 74.0 ms` (`7.2%` faster); depth 2:
    `118.3 -> 112.8 ms` (`4.6%` faster).
- Details:
  - Verified the plain-text HTML escape fast path on Linux for both list
    and embedded-tree output.
- Not run:
  - Linux musl runtime, native Linux / macOS runtime, cold-cache
    benchmarks, CI.
- Limitations:
  - Single WSL2 host, warm cache, 7 runs; timings include process startup.
    Logs and temporary binaries are outside the repository and not
    committed.
- Logs: not committed (`<tmp>` build/test/benchmark outputs)

## 2026-12-21 - Fast-path printable ASCII sanitization check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: baseline binary from `perf/output-path-traversal-buffer` (`cbfb2cb`)
  vs `perf/sanitize-ascii-fastpath` (`ff4a46d`)
- Fixture: `<fixture-100k>` (100,000 files, 100 directories x 1,000)
- Commands:
  - `cargo test --release --locked --offline`
  - `cargo build --release --locked --offline`
  - `dskr <fixture-100k> --no-tui --format <flat|report> --top 0
    --output /dev/null` and tree / Markdown depth 2 top 0
    (7 interleaved runs each)
- Result:
  - PASS: glibc release tests passed.
  - flat median `73.7 -> 69.3 ms` (`6.0%` faster); report
    `73.4 -> 67.1 ms` (`8.6%` faster); tree `53.0 -> 52.8 ms` (`0.5%`);
    Markdown `110.5 -> 110.4 ms` (`0.1%`).
- Details:
  - Verified the printable-ASCII fast path mainly helps flat / report
    paths on Linux; tree / Markdown were effectively unchanged there.
- Not run:
  - Linux musl runtime, native Linux / macOS runtime, cold-cache
    benchmarks, CI.
- Limitations:
  - Single WSL2 host, warm cache, 7 runs; timings include process startup.
    Logs and temporary binaries are outside the repository and not
    committed.
- Logs: not committed (`<tmp>` build/test/benchmark outputs)

## 2026-12-21 - Build list paths incrementally during traversal check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: baseline binary from `perf/html-tree-escape` (`4f922c4`) vs
  `perf/output-path-traversal-buffer` (`cbfb2cb`)
- Fixture: `<fixture-100k>` (100,000 files, 100 directories x 1,000)
- Commands:
  - `cargo test --release --locked --offline`
  - `cargo build --release --locked --offline`
  - `dskr <fixture-100k> --no-tui --format <report|flat> --top 0
    --output /dev/null` and Markdown / HTML `--depth 0 --top 0`
    (7 interleaved runs each)
- Result:
  - PASS: glibc release tests passed.
  - report median `74.0 -> 73.1 ms` (`1.2%` faster); flat
    `75.1 -> 73.7 ms` (`1.9%` faster); Markdown `71.2 -> 70.4 ms` (`1.2%`);
    HTML `81.0 -> 79.6 ms` (`1.7%`).
- Details:
  - Verified incremental path-buffer traversal on Linux; gains are modest
    but consistent across report / flat / Markdown / HTML.
- Not run:
  - Linux musl runtime, native Linux / macOS runtime, cold-cache
    benchmarks, CI.
- Limitations:
  - Single WSL2 host, warm cache, 7 runs; timings include process startup.
    Logs and temporary binaries are outside the repository and not
    committed.
- Logs: not committed (`<tmp>` build/test/benchmark outputs)

## 2026-12-21 - Fast-path escaping for embedded HTML tree blocks check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: baseline binary from `perf/output-markdown-html-rows` (`0a04750`) vs
  `perf/html-tree-escape` (`4f922c4`)
- Fixture: `<fixture-100k>` (100,000 files, 100 directories x 1,000)
- Commands:
  - `cargo test --release --locked --offline`
  - `cargo build --release --locked --offline`
  - `dskr <fixture-100k> --no-tui --format <markdown|html> --color never
    --depth 2 --top 0 --output /dev/null` (7 interleaved runs)
- Result:
  - PASS: glibc release tests passed.
  - Markdown median `117.4 -> 112.0 ms` (`4.6%` faster); HTML
    `125.8 -> 119.5 ms` (`5.1%` faster).
- Details:
  - Verified the direct-write `<pre>` fast path on Linux; output fallback
    behavior matches the previous escaping helper.
- Not run:
  - Linux musl runtime, native Linux / macOS runtime, cold-cache
    benchmarks, CI.
- Limitations:
  - Single WSL2 host, warm cache, 7 runs; timings include process startup.
    Logs and temporary binaries are outside the repository and not
    committed.
- Logs: not committed (`<tmp>` build/test/benchmark outputs)

## 2026-12-21 - Build Markdown and HTML rows without temporary strings check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: baseline binary from `perf/output-row-buffer` (`c6b7670`) vs
  `perf/output-markdown-html-rows` (`0a04750`)
- Fixture: `<fixture-100k>` (100,000 files, 100 directories x 1,000)
- Commands:
  - `cargo test --release --locked --offline`
  - `cargo build --release --locked --offline`
  - `dskr <fixture-100k> --no-tui --format <markdown|html> --color never
    --depth <0|2> --top 0 --output /dev/null` (7 interleaved runs)
- Result:
  - PASS: glibc release tests passed.
  - Markdown depth 0 `76.4 -> 72.4 ms` (`5.2%` faster); HTML depth 0
    `87.7 -> 80.6 ms` (`8.0%` faster).
  - Markdown depth 2 `121.6 -> 117.4 ms` (`3.4%` faster); HTML depth 2
    `131.7 -> 125.2 ms` (`4.9%` faster).
- Details:
  - Verified reusable row-buffer formatting and inline escaping on Linux
    across depth 0 and embedded-tree depth 2 outputs.
- Not run:
  - Linux musl runtime, native Linux / macOS runtime, cold-cache
    benchmarks, CI.
- Limitations:
  - Single WSL2 host, warm cache, 7 runs; timings include process startup.
    Logs and temporary binaries are outside the repository and not
    committed.
- Logs: not committed (`<tmp>` build/test/benchmark outputs)

## 2026-12-21 - Build report and flat rows in a reusable buffer check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: baseline binary from `perf/output-path-prealloc` (`72801ed`) vs
  `perf/output-row-buffer` (`c6b7670`)
- Fixture: `<fixture-100k>` (100,000 files, 100 directories x 1,000)
- Commands:
  - `cargo test --release --locked --offline`
  - `cargo build --release --locked --offline`
  - `dskr <fixture-100k> --no-tui --format <report|flat> --color never
    --top 0 --output /dev/null` (7 interleaved runs)
- Result:
  - PASS: glibc release tests passed.
  - report median `81.4 -> 74.0 ms` (`9.1%` faster); flat
    `82.8 -> 75.1 ms` (`9.2%` faster).
- Details:
  - Verified reusable row-buffer formatting for report / flat on Linux as
    well as Windows.
- Not run:
  - Linux musl runtime, native Linux / macOS runtime, cold-cache
    benchmarks, CI.
- Limitations:
  - Single WSL2 host, warm cache, 7 runs; timings include process startup.
    Logs and temporary binaries are outside the repository and not
    committed.
- Logs: not committed (`<tmp>` build/test/benchmark outputs)

## 2026-12-21 - Preallocate display paths for list outputs check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: baseline binary from `perf/tree-size-format` (`ea880d8`) vs
  `perf/output-path-prealloc` (`72801ed`)
- Fixture: `<fixture-100k>` (100,000 files, 100 directories x 1,000)
- Commands:
  - `cargo test --release --locked --offline`
  - `cargo build --release --locked --offline`
  - `dskr <fixture-100k> --no-tui --format <report|flat> --top 0 ...`
    and Markdown / HTML `--depth 0 --top 0 --output /dev/null`
    (7 interleaved runs each)
- Result:
  - PASS: glibc release tests passed.
  - report median `88.7 -> 81.2 ms` (`8.5%` faster); flat
    `88.0 -> 82.5 ms` (`6.3%` faster); Markdown `83.3 -> 76.7 ms`
    (`8.0%` faster); HTML `91.4 -> 85.3 ms` (`6.6%` faster).
- Details:
  - Verified the preallocated display-path builder on Linux as well as
    Windows across report / flat / Markdown / HTML.
- Not run:
  - Linux musl runtime, native Linux / macOS runtime, cold-cache
    benchmarks, CI.
- Limitations:
  - Single WSL2 host, warm cache, 7 runs; timings include process startup.
    Logs and temporary binaries are outside the repository and not
    committed.
- Logs: not committed (`<tmp>` build/test/benchmark outputs)

## 2026-12-21 - Avoid size-format allocations in tree rows check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: baseline binary from `perf/tree-render-name` (`c99f0aa`) vs
  `perf/tree-size-format` (`ea880d8`)
- Fixture: `<fixture-100k>` (100,000 files, 100 directories x 1,000)
- Commands:
  - `cargo test --release --locked --offline`
  - `cargo build --release --locked --offline`
  - `dskr <fixture-100k> --no-tui --format <tree|markdown|html> --color
    never --depth 2 --top 0 --output /dev/null` (7 interleaved runs)
- Result:
  - PASS: glibc release tests passed.
  - tree median `73.9 -> 67.9 ms` (`8.1%` faster); Markdown
    `147.9 -> 135.9 ms` (`8.1%` faster); HTML `146.7 -> 142.0 ms`
    (`3.2%` faster).
- Details:
  - Verified allocation-free size formatting in tree rows and embedded
    Markdown / HTML output on Linux as well as Windows.
- Not run:
  - Linux musl runtime, native Linux / macOS runtime, cold-cache
    benchmarks, CI.
- Limitations:
  - Single WSL2 host, warm cache, 7 runs; absolute baseline timings differ
    between runs and fixtures. Logs and temporary binaries are outside the
    repository and not committed.
- Logs: not committed (`<tmp>` build/test/benchmark outputs)

## 2026-12-21 - Write sanitized tree display names directly check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: baseline binary from `perf/tree-render-fastpath` (`5a40063`) vs
  `perf/tree-render-name` (`c99f0aa`)
- Fixture: `<fixture-100k>` (100,000 files, 100 directories x 1,000)
- Commands:
  - `cargo test --release --locked --offline`
  - `cargo build --release --locked --offline`
  - `dskr <fixture-100k> --no-tui --format <tree|markdown|html> --color
    never --depth 2 --top 0 --output /dev/null` (7 interleaved runs)
- Result:
  - PASS: glibc release tests passed.
  - tree median `61.2 -> 57.8 ms` (`5.5%` faster); Markdown
    `135.4 -> 131.6 ms` (`2.8%` faster); HTML `144.6 -> 145.4 ms` (`-0.5%`,
    neutral).
- Details:
  - Verified removal of per-row display-name allocation on Linux; HTML
    result was within run noise on this host.
- Not run:
  - Linux musl runtime, native Linux / macOS runtime, cold-cache
    benchmarks, CI.
- Limitations:
  - Single WSL2 host, warm cache, 7 runs; Windows measured positive gains
    across all three formats, while WSL HTML was neutral. Logs and temporary
    binaries are outside the repository and not committed.
- Logs: not committed (`<tmp>` build/test/benchmark outputs)

## 2026-12-21 - Streamline tree rendering allocations check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: baseline binary from `perf/output-node-name-lookup` (`ce2e95d`) vs
  `perf/tree-render-fastpath` (`5a40063`)
- Fixture: `<fixture-100k>` (100,000 files, 100 directories x 1,000)
- Commands:
  - `cargo test --release --locked --offline`
  - `cargo build --release --locked --offline`
  - `dskr <fixture-100k> --no-tui --format <tree|markdown|html> --color
    never --depth 2 --top 0 --output /dev/null` (7 interleaved runs)
- Result:
  - PASS: glibc release tests passed.
  - tree median `77.5 -> 60.9 ms` (`21.4%` faster); Markdown
    `149.2 -> 134.2 ms` (`10.1%` faster); HTML `160.1 -> 145.7 ms`
    (`9.0%` faster).
- Details:
  - Verified the allocation reduction in tree rendering and embedded
    Markdown / HTML tree output on Linux as well as Windows.
- Not run:
  - Linux musl runtime, native Linux / macOS runtime, cold-cache
    benchmarks, CI.
- Limitations:
  - Single WSL2 host, warm cache, 7 runs; gains differ from Windows because
    of fixture / runtime differences, but all measured formats improved.
    Logs and temporary binaries are outside the repository and not
    committed.
- Logs: not committed (`<tmp>` build/test/benchmark outputs)

## 2026-12-21 - Avoid duplicate node lookup during CSV traversal check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: baseline binary from `perf/output-name-fastpath` (`1f11eb4`) vs
  `perf/output-node-name-lookup` (`ce2e95d`)
- Fixture: `<fixture-1m>` (1,000,000 files, 1,000 files/dir)
- Commands:
  - `cargo test --release --locked --offline`
  - `cargo build --release --locked --offline`
  - `dskr <fixture-1m> --no-tui --format csv --output /dev/null`
    (9 interleaved runs)
- Result:
  - PASS: glibc release tests passed.
  - 1M CSV median `172.7 -> 172.6 ms` (`0.1%`, neutral).
- Details:
  - Confirmed the `Tree::node_and_name` / CSV node-reference change does not
    regress Linux output.
- Not run:
  - Linux musl runtime, native Linux / macOS runtime, cold-cache
    benchmarks, CI.
- Limitations:
  - Single WSL2 host, warm cache, 9 runs; gain was not observed on this
    Linux run, while Windows measured a positive CSV gain. Logs and temporary
    binaries are outside the repository and not committed.
- Logs: not committed (`<tmp>` build/test/benchmark outputs)

## 2026-12-21 - Fast-path JSON / CSV name handling check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: baseline binary from `perf/output-traversal-slices` (`162b3cb`) vs
  `perf/output-name-fastpath` (`1f11eb4`)
- Fixture: `<fixture-1m>` (1,000,000 files, 1,000 files/dir)
- Commands:
  - `cargo build --release --locked --offline`
  - `cargo test --release --locked --offline`
  - `dskr <fixture-1m> --no-tui --format json --output /dev/null` and
    `--format csv` (9 interleaved runs each)
- Result:
  - PASS: glibc release tests passed.
  - 1M JSON median `177.8 -> 174.4 ms` (`1.9%` faster); CSV
    `177.1 -> 172.0 ms` (`2.9%` faster).
- Details:
  - Verified the raw-name-byte fast path on Linux; non-plain/Unicode names
    still use the existing lossy/escaping fallback.
- Not run:
  - Linux musl runtime, native Linux / macOS runtime, cold-cache
    benchmarks, CI.
- Limitations:
  - Single WSL2 host, warm cache, 9 runs; timings include process startup.
    Logs and temporary binaries are outside the repository and not
    committed.
- Logs: not committed (`<tmp>` build/test/benchmark outputs)

## 2026-12-21 - Cache child slices during JSON / CSV traversal check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: baseline `<baseline-binary>` compiled from the Linux
  scan stack (equivalent Linux code before `perf/output-traversal-slices`)
  vs `perf/output-traversal-slices` (`162b3cb`)
- Fixtures:
  - `<fixture-1m>`: 1,000,000 files (1,000 files/dir)
  - `<fixture-100k>`: 100,000 files (100 files/dir)
- Commands:
  - `cargo test --release --locked --offline` on the updated source
  - `cargo build --release --locked --offline`
  - `dskr <fixture-1m> --no-tui --format json --output /dev/null` and
    `--format csv` (7 interleaved runs each)
  - JSON / CSV comparisons on `<fixture-100k>`, normalizing `generated_at`,
    `elapsed_ms`, and `available_bytes` for JSON
- Result:
  - PASS: glibc release tests passed.
  - 1M JSON median `190.7 -> 177.7 ms` (`6.8%` faster); CSV
    `189.3 -> 177.1 ms` (`6.4%` faster).
  - 100k CSV byte-identical; JSON semantically equal after normalization.
- Details:
  - Verified the preorder stack change (holding parent child slices instead
    of re-looking up the parent through the tree children map) on Linux as
    well as Windows.
- Not run:
  - Linux musl runtime, native Linux / macOS runtime, cold-cache
    benchmarks, CI.
- Limitations:
  - Single WSL2 host and warm cache; timings include process startup.
    Logs and temporary binaries are outside the repository and not
    committed.
- Logs: not committed (`<tmp>` build/test/benchmark outputs)

## 2026-12-21 - Integrate probe phase metrics check

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: parent `perf/linux-scan-expanded` (`d8c9528`) vs integrated
  `perf/probe-phase-metrics-expanded` (`0bde0bc`)
- Fixture: `<fixture-100k>` (100,000 files, ~1 KiB, 100 files/dir)
- Commands:
  - `cargo test --release --locked --offline`
  - `cargo test --release --locked --offline --features probe`
  - `cargo build --release --locked --offline --features probe`
  - `DSKR_PROBE=1 dskr <fixture-100k> --no-tui --format report`
- Result:
  - PASS: both normal and `--features probe` release test suites passed on
    the glibc target.
  - Probe summary on Linux: `wall=79ms nodes=100101`,
    `dir_open={count=101, us=1042, max_us=53}`,
    `readdir={calls=100201, us=164759}`, `meta_us=659467`,
    `finalize_us=0`, `aggregate_us=4` (`meta=100100`).
  - The new fields are additive and the normal scan output still completed.
- Details:
  - Adapted the probe timers to the current Linux path: directory open
    wrapping, `next()` call timing for borrowed `getdents64` entries,
    `metadata_path` / `fstatat` metadata timing, and post-scan finalization.
- Not run:
  - Linux musl probe runtime build/run, native Linux or macOS runtime,
    cold-cache measurements, CI.
- Limitations:
  - Single WSL2 host with warm cache; timings are summed across workers and
    can exceed wall time. Logs are outside the repository and not committed.
- Logs: not committed (`<tmp>` probe/test outputs)

## 2026-12-20 - Linux scan stack integration (dirfd metadata / lazy paths / worker-local hardlinks)

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB / Rust 1.100.0
- Filesystem: ext4, 4096-byte block, warm cache
- Privilege: standard user
- dskr: parent `perf/windows-shared-blocks-expanded` (`8305895`) baseline vs
  integrated `perf/linux-scan-expanded` (`c634fc8`; benchmark binaries built
  from `5455764`, differing only in comments)
- Fixtures:
  - `<fixture-100k>`: 100,000 files (~1 KiB, 100 files/dir)
  - `<fixture-1m>`: 1,000,000 files (1,000 files/dir)
  - `<fixture-hardlinks>`: 200,000 files with 50% hardlinks
- Commands:
  - `cargo test --release --locked --offline` (glibc target, all tests)
  - `cargo build --release --locked --offline --target x86_64-unknown-linux-musl`
  - `dskr <fixture> --no-tui --format report` (interleaved, 1 warm-up
    excluded, 7 runs; 9 runs for `<fixture-hardlinks>`)
  - output comparisons on `<fixture-100k>` (`tree --depth 2`, `csv`, `json`)
    and `<fixture-hardlinks>` (`json`), normalizing `generated_at`,
    `elapsed_ms`, and `available_bytes` for JSON
- Result:
  - PASS: `cargo test --release --locked --offline` glibc all executed tests
    passed (lib `401`, bin `5`, `cli_output` `33`, `config_cli` `9`,
    `delete_mount` `6`, `docs` `1`, `docs_links` `4`, `i18n_audit` `4`,
    `linux_fuse` `2`, `privacy` `4`, `recursive_delete` `2`, `scan` `21`,
    `shared_blocks` `3`; Btrfs `4` ignored). Linux-only
    `entry_metadata_matches_std_metadata` passed.
  - glibc report medians, baseline -> integrated:
    1M `155.2 -> 145.0 ms` (`6.6%` faster);
    100k `18.7 -> 17.5 ms` (`6.3%` faster);
    hardlinks 200k `108.7 -> 83.1 ms` (`23.5%` faster).
  - musl report medians, baseline -> integrated:
    1M `198.2 -> 153.7 ms` (`22.4%` faster);
    hardlinks 200k `141.8 -> 113.9 ms` (`19.7%` faster).
  - Output equivalence: 100k `tree --depth 2` and `csv` byte-identical;
    100k and hardlinks-200k JSON semantically equal after normalization.
  - Linux test fixture Btrfs-only tests were skipped (no mounted Btrfs).
- Details:
  - Integrated `dirfd`-relative `fstatat` metadata on Linux (using a compact
    `EntryMetadata` instead of path-based `symlink_metadata`), lazy child
    path construction on Unix, and worker-local Unix hardlink accounting
    merged after scanning.
  - Reconciled with the current stack: preserved `u128` hardlink keys for
    ReFS-compatible maps, `Box<PendingShared>`, Windows native enumeration,
    and `PendingProgress`; passed both progress and worker hardlink buffers
    to `add_file`.
- Not run:
  - Native Linux (non-WSL) runtime tests, macOS runtime tests, cold-cache
    benchmarks, Btrfs shared-block runtime tests, CI.
- Limitations:
  - One WSL2 host / ext4 fixture with warm cache; timings are
    environment-dependent. Linux paths use borrowed `getdents64` names and
    `fstatat` relative to the directory fd; non-Linux Unix/macOS keeps the
    existing std reader and `Metadata` path.
- Logs: not committed (`<tmp>/dskr-linux-test.log` and benchmark scripts)

## 2026-12-13 - `--shared-blocks` Btrfs 2 GiB loop ベンチマーク

- Environment: WSL2 / Linux / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 threads / 15.5 GiB
- Filesystem: Btrfs 2 GiB loop image (`/dev/loop0`)、single-device、
  data profile single、mixed block group なし、sectorsize 4096、圧縮なし。
  mount options は `rw,relatime,ssd,discard=async,space_cache=v2`
- Privilege: root で loop mount、テストと計測は標準ユーザー
- dskr: 0.7.6 static musl release
  (SHA-256 `a56c5064499235248d6dd29bf3a4a7a83e2c67f391ef3ddbed6c8fc307f8387d`)
- Command: `sudo bash scripts/bench-shared-blocks.sh --binary <dskr> --commit v0.7.6`
- Result: PASS
  - Btrfs tests 4 件 PASS (full clone / partial rewrite / subvolume / CLI metric)
  - preflight: exact=true、baseline=false、shared_once < allocated、
    root の per-node 合計一致、plain と shared の allocated / logical 不変
  - small-clones (10,000 × 16 KiB、50% clone): report は plain 24 ms /
    1.9 MiB から shared 45 ms / 2.1 MiB、CPU 0.03 s から 0.07 s。
    JSON は plain 24 ms から shared / shared-once 47 ms
  - large-clones (8 × 64 MiB) と partial-rewrite (4 × 64 MiB + 4 KiB) は
    18〜19 ms。8/4 ファイルでは 10 ms 間隔の RSS サンプリング分解能以下で、
    性能差は判定しない (正しさの確認が目的)
  - ext4 参考 (10,000 × 16 KiB): plain / shared / shared-once は
    23 ms / 1.9 MiB
- Not run: 実機 Linux / macOS / Windows、XFS reflink、16 KiB sectorsize、
  multi-device / RAID、zoned、走査中の Btrfs balance / 外部 dedupe
- Limitations: ext4 上の loop image、WSL2 kernel、warm cache。ログと生 TSV は
  リポジトリ外に置き、コミットしない
- Logs: not committed

## 2026-12-13 - `--shared-blocks` Btrfs single-device 実機検証

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64
- Filesystem: Btrfs 1 GiB loop image、single-device、data profile single、
  mixed block group なし。sectorsize はログ未記録 (既定値)
- Privilege: root で loop mount、テスト本体は標準ユーザー
- dskr: `feat/shared-blocks` (`f50668f`)
- Command: `sudo bash scripts/test-shared-blocks.sh`
- Result: PASS (3 tests)
  - full clone 1 MiB: `shared_once < allocated`、両ファイルが
    `shared_nodes` に記録され、per-node `shared_once` の合計が全体値と一致
  - partial rewrite 4 KiB: 共有部分だけが1回計上され、書き換え部分は
    個別に残る
  - subvolume 間 reflink: Btrfs FSID で同一 namespace に束ねられ、
    1回だけ計上される
  - `shared_blocks_exact=false` の検証ゲートは維持
- Not run: snapshot、16 KiB sectorsize、multi-device / RAID、他の kernel、
  CI、macOS / Windows 実機
- Limitations: この WSL2 ホスト / kernel / single-device profile 固有。
  当時の検証ゲートにより `shared_blocks_exact=false` のまま
- Logs: not committed (`/tmp/dskr-btrfs-test.log`)
- Follow-up: 2026-12-13 に profile 別ゲートへ変更し、この profile では
  `shared_blocks_exact=true` を公開する。CI の Btrfs ジョブで再検証した
  (ci.md 参照)

## 2026-12-12 - Linux musl 走査の pure Rust 高速化

- Environment: WSL2 / Debian GNU/Linux 13 (trixie) / kernel
  `6.18.58.1-microsoft-standard-WSL2` / x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB
- Filesystem: ext4 (`/dev/sdd`), 4096 bytes block, warm cache
- Privilege: 標準ユーザー
- dskr: `perf/pure-rust-reader` (`3569274`)、Linux musl release build。
  ベンチマーク用バイナリの SHA256
  `e203ccc8bb66fc76afbac8a5082fddd97ecce3380926c7d0ddffc2995c59c703`
- Command: `RUSTUP_TOOLCHAIN=1.100.1 cargo build --release --locked --target x86_64-unknown-linux-musl`
  で作成したバイナリを `scripts/bench.sh` で 5 回中央値 (warmup 1)。
  100,000 ファイル (100 files/dir, 1 KiB)、
  1,000,000 空ファイル (1,000 files/dir)、隠し 100,000 個
  (1,000 files/dir, すべてドット始まり)
- Result: PASS

  | 段階 | 100k wall | 1M wall | 隠し 100k | 100k CPU | 1M CPU |
  |---|---:|---:|---:|---:|---:|
  | baseline musl (std) | 367 ms | 3,305 ms | 363 ms | 2.23 s | 20.31 s |
  | Phase 1: getdents64 | 262 ms | 2,180 ms | 242 ms | 1.28 s | 11.00 s |
  | Phase 2: PathBuf 再利用 | 209 ms | 1,428 ms | 172 ms | 0.60 s | 4.85 s |
  | Phase 3: 借用名 + arena + batch 再利用 | 144 ms | 1,138 ms | 127 ms | 0.32 s | 3.08 s |
  | Phase 4: Tree のノード・子リスト予約 | 128 ms | 1,124 ms | 125 ms | 0.31 s | 3.05 s |
  | Phase 5: JSON 出力のバッファリング | 105 ms | 762 ms | 86 ms | 0.28 s | 2.67 s |
  | glibc reference (Phase 5) | 47 ms | 316 ms | 48 ms | 0.19 s | 1.87 s |

  - 隠しファイル `--exclude-hidden`: musl 19 ms / glibc 20 ms。
  - 最大 RSS: 100k 10.3 MiB、1M 85.9 MiB (glibc 12.7 / 88.3 MiB)。
  - スレッドスケーリング (100k, musl): `-j 1` 215 ms / `-j 4` 104 ms /
    `-j 12` 105 ms。
  - `getdents64` 回数 (100k): 2,002 (glibc と同じ)。`lstat` は 101,000。
  - JSON 出力の内訳 (1M, 3 回中央値): musl の `report` は約 0.57 s、
    `json` は約 0.72〜0.76 s。glibc は `report` 約 0.30 s、`json` 約 0.29〜0.32 s。
    JSON ライタのバッファリングで musl の JSON は約 1.12 s → 0.76 s に
    短縮した。
  - 比較用の mimalloc ブランチ (`perf/musl-mimalloc`) は JSON ライタ改善前の
    100k 130 ms / 1M 1,116 ms / 隠し 100k 130 ms、RSS 11.3 / 88.8 MiB。
    同一条件での再比較は未実施。
  - 検証: `cargo test` (host / musl)、`cargo clippy --all-targets`
    (host / musl)、`cargo +1.85.0 check` (host / musl)、
    `cargo fmt --check`、`scripts/build-linux.sh --all`、
    `scripts/verify-linux-packages.sh` - PASS
- Not run: Linux ネイティブ / macOS / Windows 実機、CI、cold cache、
  sudo が必要な mount / FUSE 実機テスト
- Limitations: WSL2 / ext4 のこのホスト固有。custom reader は Linux musl
  のみで、glibc / macOS / Windows は std 経路。glibc との差は残る
  (100k 105 vs 47 ms、1M 0.76 vs 0.32 s)。残差は musl libc と allocator、
  Tree の確保・ロックによる。JSON 出力は改善したが、まだ glibc より
  出力コストが高い。
- Logs: not committed (`<tmp>/dskr-harness/phase1-*`、`phase1b-*`、`phase2a-*`、
  `phase3-*`、`phase3b-*`、`phase3c-*`、`phase3d-*`、`phase4-*`、
  `phase4b-*`、`phase4c-*`、`phase5-json-*`、`phase5-scale-*`)

## 2026-12-12 - 0.7.3 スクリーンショット更新

- Environment: WSL2, Debian GNU/Linux 13 (trixie), Xvfb + xterm
- Privilege: 標準ユーザー
- dskr: `release/v0.7.3` (`fde3469`)
- Command: `scripts/screenshot.sh --all`
- Result: 5枚を再生成。ヘッダが `dskr v0.7.3` であることを確認。
- Not run: Linux ネイティブ / macOS / Windows 実機、CI
- Logs: not committed

## 2026-12-12 - 保存フォームのキー案内更新

- Environment: WSL2, Debian GNU/Linux 13 (trixie), Xvfb + xterm
- Privilege: 標準ユーザー
- dskr: `fix/tui-glyph-width-compat` (`6ea469e`)
- Command: `scripts/screenshot.sh --only export`
- Result: `docs/tui-export.png` を再生成。キー案内が
  `[Tab/Up/Down] Move` / `[Left/Right] Change` であることを確認。
- Not run: Linux ネイティブ / macOS / Windows 実機、CI
- Logs: not committed

## 2026-12-12 - 絞り込み一致件数計算の高速化 (fix/tui-glyph-width-compat)

- Environment: WSL2, Debian GNU/Linux 13 (trixie), kernel
  6.18.58.1-microsoft-standard-WSL2, x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB
- Filesystem: ext4 (root, `/dev/sdd`), 4096 bytes block, warm cache
- Privilege: 標準ユーザー
- dskr: 0.7.2 `fix/tui-glyph-width-compat`、改善前 `fe063c9`、改善後 `dc7855d`
- Command: 一時的な `examples/filter_bench.rs` (コミットせず削除) を release
  ビルドし、`cargo run --release --quiet --example filter_bench -- 200000` を
  各コミット 3 回実行
- 方法: `/tmp` をルートとするインメモリの合成ツリーに `file-000000-data`
  形式の子ノードを 20 万件登録。`/` で絞り込みを開始し、`123456` を 1 文字ずつ
  入力、Backspace 1 回、Enter で適用。値は 3 回の中央値 (ms)。
- Result: PASS

  | Commit | enter_filter | typing_total | backspace | enter_apply |
  |---|---:|---:|---:|---:|
  | `fe063c9` | 2.191 | 48.132 | 8.650 | 8.395 |
  | `dc7855d` | 3.963 | 11.515 | 6.433 | 6.380 |

  - `typing_total` は 48.132 ms → 11.515 ms (-76.1%、約 4.2 倍高速)。
  - `backspace` (全件再評価の worst case) は 8.650 ms → 6.433 ms (-25.6%)。
  - `enter_apply` は 8.395 ms → 6.380 ms (-24.0%)。
  - `enter_filter` は 2.191 ms → 3.963 ms (+80.9%)。絞り込み開始時に候補
    キャッシュを作る一回限りのコストで、主目的の入力中コストは下がっている。
  - 各プレフィックスの一致件数は改善前後で一致: 開始時 200,000、
    `1` = 140,951、`12` = 17,641、`123` = 1,599、`1234` = 140、
    `12345` = 12、`123456` = 1、Backspace 後 = 12、適用後 listing = 12。
  - `cargo test` - PASS (単体 287、統合 72、0 failed)
  - `cargo clippy --all-targets -- -D warnings` - PASS
  - `cargo fmt --all -- --check` - PASS
- Not run: 実ファイルシステム I/O、TUI 描画、実端末での目視、Unicode 名の
  絞り込み、Windows / macOS / Linux ネイティブ実機
- Limitations: インメモリの合成ツリーで、実ファイルシステム I/O や TUI 描画は
  含まない。名前に ASCII 以外を含むケースと Backspace 以外のカーソル移動は
  この計測の対象外。数値はこの環境に依存する。
- Logs: not committed (`<tmp>/dskr-filter-bench`)

## 2026-12-12 - TUI スクリーンショット更新 (fix/tui-glyph-width-compat)

- Environment: WSL2, Debian GNU/Linux 13 (trixie), kernel
  6.18.58.1-microsoft-standard-WSL2, x86_64, Xvfb + xterm
- Filesystem: ext4 (root)、フィクスチャは `<tmp>/dskr-demo`
- Privilege: 標準ユーザー
- dskr: 0.7.2 `fix/tui-glyph-width-compat` (`fe063c9`、スクリーンショット
  更新は本コミット)
- Commands:
  - `cargo build --release` - PASS
  - `scripts/screenshot.sh --all` - PASS (5 枚)
  - `cargo test` - PASS (単体 285、統合 72、0 failed)
  - `cargo clippy --all-targets -- -D warnings` - PASS
  - `cargo fmt --all -- --check` - PASS
- Result:
  - `docs/tui.png`: 選択行の背景色と文字色を確認。フッタに `[j/k]↑↓`、
    `[h/l]←→`、`[S]Desc`、`[U]IEC` を確認。`--allow-delete` なしのため
    `[d]Delete` は非表示。右端の更新日時まで表示され、切れなし。
  - `docs/tui-filter.png`: `[Filter: s (14/25)]: [Esc/q]Clear` と
    `Filter: "s" (14 shown)` を確認。一覧が 14 件に絞り込まれている。
  - `docs/tui-export.png`: 形式 JSON / `.json`、件数、深さ、保存先を確認。
    130x30 の広い画面用レイアウトで、右側に `(0 = unlimited)` などの
    ヒントが桁揃えで表示される。
  - `docs/tui-errors.png`: タイトル `[Esc/q] Close` を確認。選択中エラーの
    パスとメッセージ全文が一覧の下に表示され、選択行を判別できる。
  - `docs/tui-delete.png`: 対象パス、安全注意、`Type yes to confirm` の
    入力欄を確認。入力欄のカーソルを判別できる。
  - 全画像 1430x690、英語 UI (`--lang en`)。写っているパスは
    `<tmp>/dskr-demo` 配下の汎用名のみ。
- Not run: 狭幅レイアウトの実機目視、Linux ネイティブ / macOS / Windows 実機
- Limitations: スクリーンショットは 130x30 の英語 UI。Xvfb + xterm 上の
  描画で、実端末のフォント・テーマ差や狭幅レイアウトは未検証。CI の
  Linux / macOS / Windows 実行結果は本記録では確認していない。
- Logs: not committed

## 2026-12-12 - probe 計測と Phase 5 の判断

- Environment: WSL2, kernel 6.18.58.1-microsoft-standard-WSL2, x86_64 /
  12 logical processors / Intel Core i5-11400H / 15.5 GiB
- Filesystem: ext4 (`/dev/sdd`, root), 4096 bytes block, warm cache
- Privilege: standard user
- dskr: 0.7.1 at `3db8ff4` (main), built with `--features probe`
- Command:
  `DSKR_PROBE=1 target/release/dskr --no-tui --format report <root>`
- Result: medians of 3 runs (warmup 1), empty files

  | Case | wall (ms) | Tree lock count | avg (us) | max (us) | batch max | pending max | meta | aggregate (us) |
  |---|---:|---:|---:|---:|---:|---:|---:|---:|
  | 100k / 1,000 | 23 | 200 | 59 | 1,863 | 1,000 | 101 | 100,100 | 1,212 |
  | 1M / 1,000 | 196 | 2,000 | 29 | 3,329 | 1,000 | 986 | 1,001,000 | 12,958 |
  | 1M / 10 | 1,321 | 200,000 | 3 | 2,294 | 10 | 65 | 1,100,000 | 24,146 |

- Worker balance at 1M: max/min 1.05-1.13. In the 1M / 10 case, one worker
  enumerates the 100,000 directories under the root (about 100,000 entries)
  and the other 11 handle about 90,000 each.
- Conclusion: **Phase 5 (Tree Mutex batching, bounded queue, adaptive
  parallelism) is not adopted.** The average Tree lock wait is 3-59 us,
  the maximum is 1.5-4.9 ms, and the summed wait is about 4% of wall in the
  1M / 10 case. Pending depth stays shallow (65-986) and worker balance is
  good. The 6.7x wall increase from 1M / 1,000 to 1M / 10 is driven by
  per-directory syscalls (100,000 `readdir` opens and directory metadata),
  not by lock contention.
- Note: `probe` measures lock *wait*, not hold time. Lock operations still
  scale with directory count (two per directory), but removing the wait
  alone cannot explain the wall difference.
- Not run: cold cache, lock hold-time instrumentation.
- Limitations: WSL2 / ext4 only. Values are environment-dependent.
- Logs: not committed (probe logs under `<tmp>`).

## 2026-12-11 - 名前 Arena の A/B ベンチマーク

- Environment: WSL2, kernel 6.18.58.1-microsoft-standard-WSL2, x86_64 /
  12 logical processors / Intel Core i5-11400H / 15.5 GiB
- Filesystem: ext4 (`/dev/sdd`, root), 4096 bytes block, warm cache
- Privilege: standard user
- dskr: `66cdde9` (main), `11f192f` (before, engine `8204d0e`),
  `d63e338` (arena, engine `a91dbb4`)
- Command:
  `BENCH_REPEATS=5 BENCH_SIZES="100000 1000000" BENCH_FILES_PER_DIR=1000 DSKR_BIN=<bin> scripts/bench.sh`
- Result: medians of 5 runs (warmup 1), empty files, 1,000 files per directory

  | Files | Revision | wall (ms) | Peak RSS (MiB) | CPU (s) |
  |---:|---|---:|---:|---:|
  | 100,000 | main | 87 | 20.7 | 0.26 |
  | 100,000 | before | 61 | 18.0 | 0.20 |
  | 100,000 | arena | 54 | 14.9 | 0.20 |
  | 1,000,000 | main | 501 | 148.3 | 2.61 |
  | 1,000,000 | before | 427 | 124.6 | 2.09 |
  | 1,000,000 | arena | 416 | 90.7 | 2.05 |

- Deltas at 1,000,000 files:
  - main -> before: wall -14.8%, peak RSS -16.0%, CPU -19.9%
  - before -> arena: wall -2.6%, peak RSS -27.2%, CPU -1.9%
  - main -> arena: wall -17.0%, peak RSS -38.8%, CPU -21.5%
- Notes:
  - `scripts/bench.sh` writes `# commit=` from the repository that runs the
    script, so every TSV shows `d63e338`. The measured revisions are the table
    above.
  - Wall time varies between sessions by roughly 8%: the same `before`
    revision measured 462 ms in the previous entry. Peak RSS is stable; use
    the same-session A/B for conclusions.
  - Outliers: `before` 100,000 run 5 (52 ms) and `arena` 1,000,000 run 4
    (2.29 s CPU). The medians are unaffected.
  - `cargo test --locked` on the arena revision passed (313 tests, 0 failed)
    on Linux.
  - `-cancel` was not measured. Its `wall_ms` would be process-exit time,
    not cooperative cancellation.
- Limitations: WSL2 / ext4 only. Windows NTFS numbers use a different output
  format and OS, so they are not directly comparable.
- Logs: not committed (TSV under `<home>`, gitignored).

## 2026-12-11 - 性能改善ブランチの A/B ベンチマーク

- Environment: WSL2, kernel 6.18.58.1-microsoft-standard-WSL2, x86_64 /
  12 logical processors / Intel Core i5-11400H / 15.5 GiB
- Filesystem: ext4 (`/dev/sdd`, root), 4096 bytes block, warm cache
- Privilege: standard user
- dskr: 0.7.1 (`66cdde9`) vs `perf/engine-improvements` (`485d277`)
- Command:
  `BENCH_REPEATS=5 BENCH_SIZES="100000 1000000" BENCH_FILES_PER_DIR=1000 DSKR_BIN=<bin> scripts/bench.sh`
- Result: medians of 5 runs (warmup 1), empty files, 1,000 files per directory

  | Files | Binary | wall (ms) | Peak RSS (MiB) | CPU (s) |
  |---:|---|---:|---:|---:|
  | 100,000 | baseline | 87 | 20.8 | 0.28 |
  | 100,000 | improved | 65 | 18.2 | 0.23 |
  | 1,000,000 | baseline | 498 | 148.1 | 2.72 |
  | 1,000,000 | improved | 462 | 124.8 | 2.42 |

- Deltas (baseline -> improved):
  - 100,000: wall -25.3%, peak RSS -2.64 MiB (-12.7%), CPU -0.05 s
  - 1,000,000: wall -7.2%, peak RSS -23.3 MiB (-15.7%), CPU -0.30 s
- Notes:
  - `scripts/bench.sh` writes `# commit=` from the repository that runs the
    script, so the baseline TSV also shows `485d277`. The baseline binary was
    built at `66cdde9` in a separate worktree.
  - One improved 100,000 run sampled `cpu_s=0` (the last tick was missed);
    the median is unaffected.
  - The baseline 1,000,000 peak RSS (148.1 MiB) matches the existing
    `BENCHMARKS` record for 0.7.1. The baseline 100,000 peak is 20.8 MiB
    versus 18.6 MiB in that record; the fixture shape or environment may
    differ, so use the same-run A/B for comparisons.
  - The wall gain at 100,000 is consistent with removing the completion
    poll (up to 50 ms); the 1,000,000 gain is consistent with removing the
    per-entry `Control` mutex. Both are hypotheses, not isolated
    measurements.
  - `-cancel` was not measured. Its `wall_ms` would be process-exit time,
    not cooperative cancellation.
- Limitations: WSL2 / ext4 only. Windows NTFS numbers use a different output
  format and OS, so they are not directly comparable.
- Logs: not committed (TSV under `<home>`, gitignored).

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
  - ローカル専用ハーネス (リポジトリ外): setup / run - PASS
  - ローカル専用ハーネス (リポジトリ外): namespace-ro - PASS (8)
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
