# Windows

## 2026-12-21 - Release prep v0.7.11

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; Rust 1.100.0
- Filesystem: local ReFS (4096 bytes/cluster) and local NTFS
- Privilege: standard user
- dskr: version `0.7.11` (`Cargo.toml` / `Cargo.lock` updated)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (and with `--features probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (and with `--features probe`)
  - `$env:DSKR_TEST_ROOT = "<temp-refs-root>"; $env:DSKR_TEST_FS = "ReFS"; cargo test --release --locked --test windows_fs`
  - `$env:DSKR_TEST_ROOT = "<temp-refs-root>"; $env:DSKR_TEST_FS = "ReFS"; $env:DSKR_NO_MERGED_HANDLE = "1"; cargo test --release --locked --test windows_fs refs_block_clone_is_counted_once_on_test_volume`
  - `$env:DSKR_TEST_ROOT = "<temp-ntfs-root>"; $env:DSKR_TEST_FS = "NTFS"; cargo test --release --locked --test windows_fs shared_blocks_`
  - `cargo test --release --locked --test privacy --test docs_links --test docs --test i18n_audit`
  - `bash scripts/gen-licenses.sh` and `git diff --exit-code THIRD-PARTY-LICENSES.md`
  - `cargo tree --locked --edges normal` (checked for network client crates)
  - `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\build-windows.ps1 -Zip`
  - `dist\dskr.exe --version`, zip SHA-256 / `SHA256SUMS.txt` check, and
    `dumpbin /imports dist\dskr.exe`
- Result:
  - PASS: release tests both without and with `probe` (lib `443`, bin `6`,
    `cli_output` `31`, `config_cli` `9`, `docs` `1`, `docs_links` `4`,
    `i18n_audit` `4`, `network_probe` `2`, `privacy` `4`,
    `recursive_delete` `3`, `scan` `18`, `shared_blocks` `2`,
    `windows_readonly` `1`, and other integration targets).
  - PASS: clippy both feature sets and fmt.
  - PASS: Linux and macOS target checks, both without and with `probe`.
  - PASS: ReFS real-volume `windows_fs` 33 passed, including FileId mismatch
    (`changed_during_scan`), missing scan-time FileId (`query_failed`), and
    baseline fallback tests; `DSKR_NO_MERGED_HANDLE=1` block-clone test passed.
  - PASS: NTFS `windows_fs shared_blocks_` 6 tests passed (ReFS-only cases
    skipped on NTFS).
  - PASS: privacy / docs / docs_links / i18n tests; license list regenerated
    with 99 entries and no diff; no network-capable crate in the dependency
    tree.
  - PASS: Windows zip built at
    `dist\dskr-0.7.11-windows-x86_64.zip` (SHA-256
    `90db9085f7cc02636fc6abd94d54b68403a69d47c4e3873d9f21de236d11ce91`);
    archive-hash file and `SHA256SUMS.txt` matched (`dskr.exe` SHA-256
    `cc48052bbb90cbc2132ae620111cd6f594fffd947c9a3e9dafeb1798cef9884f`).
    Extracted zip had one versioned folder and 12 files (binary, six bundled
    docs, licenses, third-party notices, checksums); extracted `dskr --version`
    reported `dskr 0.7.11`.
  - PASS: Windows binary imports contain no network-related APIs.
- Details:
  - Updated `Cargo.toml`, `Cargo.lock`, `ACCURACY`, `USAGE`, `DEVELOPMENT`,
    and `docs/recursive-delete.md` version references; added the `0.7.11`
    CHANGELOG section and prepared release notes outside the repository.
  - The v0.7.11 change is limited to the ReFS shared-block FileId revalidation
    from `e37c849`; recursive deletion, normal deletion safety, scanner design,
    performance paths, CLI, and JSON / CSV schema were unchanged.
- Not run:
  - Actual Linux / macOS test execution and Linux / macOS package generation;
    full GitHub Actions CI matrix; SMB network-path ReFS baseline; ReFS
    `--follow-links` shared-block measurement; ReFS cluster sizes other than
    4096 bytes; deterministic concurrent replacement injection during a full
    scan; attached exFAT / FAT32 regression in this run.
- Limitations:
  - Replacement and missing-ID checks exercise the collection entry point
    directly with real ReFS files; concurrent replacement during a full scan
    is not deterministically injected.
- Logs: not committed (`%TEMP%` outputs and temporary test roots removed)

## 2026-12-21 - ReFS shared-block scan FileId revalidation

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory
- Filesystem: local ReFS (4096 bytes/cluster) and local NTFS
- Privilege: standard user
- Fixture: temporary directories under the local ReFS / NTFS test roots
- Commands:
  - `cargo test --locked`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `$env:DSKR_TEST_ROOT = "<temp-refs-root>"; $env:DSKR_TEST_FS = "ReFS"; cargo test --locked --test windows_fs`
  - `$env:DSKR_TEST_ROOT = "<temp-refs-root>"; $env:DSKR_TEST_FS = "ReFS"; $env:DSKR_NO_MERGED_HANDLE = "1"; cargo test --locked --test windows_fs refs_block_clone_is_counted_once_on_test_volume`
  - `$env:DSKR_TEST_ROOT = "<temp-refs-root>"; $env:DSKR_TEST_FS = "ReFS"; $env:DSKR_NO_MERGED_HANDLE = "1"; cargo test --locked --test windows_fs shared_blocks_classification_on_test_volume`
  - `$env:DSKR_TEST_ROOT = "<temp-ntfs-root>"; $env:DSKR_TEST_FS = "NTFS"; cargo test --locked --test windows_fs shared_blocks_`
- Result:
  - PASS: `cargo test --locked` (lib `443`, bin `6`, `cli_output` `31`,
    `config_cli` `9`, `scan` `18`, `shared_blocks` `2`, `windows_fs` `33`
    when run on the ReFS root, and all other integration / doc tests).
  - PASS: clippy (default and `probe`), fmt.
  - PASS: local ReFS `windows_fs` 33 passed, including the new replacement
    with identical metadata (`changed_during_scan`), missing scan-time FileId
    (`query_failed`), and non-ReFS classification tests.
  - PASS: ReFS fallback handle path (`DSKR_NO_MERGED_HANDLE=1`) for block-clone
    and classification tests; NTFS `shared_blocks_` tests passed.
- Details:
  - Windows ReFS shared-block measurement now carries the 128-bit FileId
    captured by native directory enumeration into the collection path and
    compares it with the open handle's `FILE_ID_INFO` FileId before querying.
  - Mismatched FileIds return `changed_during_scan`; missing or non-128-bit
    FileIds return `query_failed`; both use the existing baseline fallback.
- Not run:
  - Full Windows / Linux / macOS CI matrix, SMB network-path baseline runs,
    ReFS `--follow-links` shared-block measurement, or FileId 64-bit source
    rejection on attached exFAT / FAT32 volumes in this run.
- Limitations:
  - Replacement and missing-ID checks exercise the collection entry point
    directly with real ReFS files; concurrent replacement during a full scan
    is not deterministically injected.
- Logs: not committed (`%TEMP%` outputs and temporary test roots removed)

## 2026-12-21 - v0.7.10 release artifact benchmarks

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory
- Filesystem: local NTFS, 4096 bytes/cluster, warm cache; Defender real-time
  protection on, no exclusion
- Privilege: standard user
- dskr: published v0.7.10 release artifact `dskr-0.7.10-windows-x86_64.zip`
  (archive SHA-256
  `8f842ce2d6115cade78a74338d4f7f9c3dcae6ec817bc814f14966a14739febe`;
  binary SHA-256
  `11c07d1bb297d95e7887b9c6f6852941dbd95f7e0db9bb7f631701705d4730b7`)
- Commands:
  - `scripts\bench-windows.ps1 -Bin <release>\dskr.exe -Label v0.7.10 -Sizes 100000,1000000 -Repeats 5 -Warmup 1 -Tools gdu,dua -Strict -Commit v0.7.10 -Out <temp>\bench-0.7.10.tsv`
  - `scripts\bench-windows.ps1 -CreateOnly -Sizes 100000,1000000 -FileSize 1024 -Base <temp>\dskr-bench-v0710-1k`
  - `scripts\bench-windows.ps1 -Bin <release>\dskr.exe -Label v0.7.10 -Sizes 100000,1000000 -FileSize 1024 -Repeats 5 -Warmup 1 -Tools gdu,dua -Strict -Commit v0.7.10 -Base <temp>\dskr-bench-v0710-1k -Out <temp>\bench-0.7.10-1k.tsv`
- Result: PASS (`-Strict`, all measurements exit 0; medians of 5 runs,
  1,000 files per directory, gdu `6.0.0`, dua `3.1.1`):

  | Data | Tool | wall (ms) | Peak working set (MiB) | CPU (s) |
  |---|---|---:|---:|---:|
  | 100,000 × 0 B | dskr | 46 | 4.5 | 0.03 |
  | | gdu | 91 | 29.6 | 0.20 |
  | | dua | 46 | 16.3 | 0.11 |
  | 100,000 × 1 KiB | dskr | 45 | 20.3 | 0.02 |
  | | gdu | 92 | 29.2 | 0.20 |
  | | dua | 46 | 16.0 | 0.16 |
  | 1,000,000 × 0 B | dskr | 93 | 80.7 | 0.53 |
  | | gdu | 261 | 34.3 | 1.45 |
  | | dua | 139 | 70.5 | 0.94 |
  | 1,000,000 × 1 KiB | dskr | 141 | 92.2 | 0.47 |
  | | gdu | 261 | 34.2 | 1.50 |
  | | dua | 125 | 70.6 | 1.05 |

  - Compared with v0.7.5: 1,000,000 × 0 B improved from 409 ms / 99.1 MiB
    to 93 ms / 80.7 MiB; 1,000,000 × 1 KiB improved from 442 ms / 122.2 MiB
    to 141 ms / 92.2 MiB.
  - At 100,000 × 0 B the Peak working set median was 4.5 MiB across runs
    ranging from 3.9 to 19.4 MiB; the raw variation is kept in the TSV.
- Not run:
  - cold cache, Defender exclusions, other Windows versions or filesystems.
- Limitations:
  - Values are environment-dependent; do not compare directly with Linux.
  - The 1,000,000 × 1 KiB fixture uses data-bearing files; the benchmark does
    not cover sparse/compressed files or hard links.
- Logs: not committed (under `<temp>\dskr-bench*`; raw TSV is gitignored)

## 2026-12-21 - Release prep v0.7.10

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; Rust 1.100.0
- Filesystem: NTFS
- Privilege: standard user
- dskr: version `0.7.10` (`Cargo.toml` / `Cargo.lock` updated)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo test --release --locked --test privacy --test docs_links --test docs`
  - `cargo build --release --locked`
  - `target\release\dskr.exe --version`
  - `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\build-windows.ps1 -Zip`
- Result:
  - PASS: release tests succeeded both without and with `probe` (lib `441`,
    bin `6`, `cli_output` `31`, `windows_fs` `30`, `scan` `18`, etc.).
  - PASS: clippy (both feature sets), fmt, privacy / docs_links / docs tests.
  - `dskr --version` reported `dskr 0.7.10`.
  - `scripts\build-windows.ps1 -Zip` succeeded; created
    `dist\dskr-0.7.10-windows-x86_64.zip` (and `.exe` / `.sha256`) with the
    expected runtime and bundled documentation files.
- Details:
  - Updated `Cargo.toml`, `Cargo.lock`, `USAGE`, `DEVELOPMENT`, `ACCURACY`,
    and `docs/recursive-delete.md` version references; added the `0.7.10`
    CHANGELOG section and prepared release notes outside the repository.
  - Updated `THIRD-PARTY-LICENSES.md` generation check; output unchanged.
- Not run:
  - Actual tag push / GitHub Release creation, macOS package build, or real
    mounted-volume hardware tests.
- Limitations:
  - Release artifacts are local under `dist/` and are gitignored; no tag or
    remote push was performed.
- Logs: not committed (`%TEMP%` and `dist/` outputs)

## 2026-12-21 - Pre-release review fixes

- Environment: Windows 11 build 26300, x86_64; user locale ja-JP; local timezone
  UTC+09:00
- Filesystem: NTFS
- Fixture / cache (warm): `<temp-small-fixture>` (1 file) for timestamp checks;
  embedded unit/integration tests for parser and accounting fixes
- Privilege: standard user
- dskr: branch `feature/local-locale-generated-time`
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <temp-small-fixture> --no-tui --format <report|markdown|html|json>
    --color never --top 1`
- Result:
  - Tests passed both without and with `probe` (lib `441`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests). Clippy (both feature sets), fmt, and Linux / macOS
    target checks passed.
  - Local timestamp rendering still uses the ja-JP regional format and UTC+09:00
    local time; JSON `generated_at` remains UTC ISO-8601.
- Details:
  - Collapsed duplicate shared-block records for hardlink groups on all
    platforms so cross-worker Unix hardlinks cannot be counted twice in
    `shared_blocks_once`; added a deterministic collapse regression test.
  - Removed drive-letter filesystem classification caching on Windows; shared
    block classification now uses the open file handle's actual volume, fixing
    directory-mounted volumes and drive-letter reuse. The old zero-serial NTFS
    early baseline was removed as part of this change.
  - Validated full directory-record struct size before creating unsafe Windows
    record references and used the extended record minimum size for ReFS final
    records; added ReFS short-record and truncated-header tests.
  - Unified ReFS hardlink keys on the 64-bit `FILE_ID_INFO` volume serial and
    128-bit FileId index on the merged-handle path; added a helper unit test
    for the ReFS / non-ReFS key selection.
  - Added `O_DIRECTORY | O_NONBLOCK | O_CLOEXEC` on Linux directory opens and
    tests for regular files and FIFOs.
  - Hardened Windows locale buffer-length checks; sanitized localized timestamps
    in text/Markdown reports and switched Unix locale formatting to per-thread
    `newlocale`/`uselocale`/`freelocale`.
- Not run:
  - Real directory-mounted ReFS/exFAT/FAT32 volumes or removable drive-letter
    swaps on Windows (requires external test volumes), non-ja-JP Windows
    regional formats, or Linux musl / macOS runtime locale checks.
- Limitations:
  - Verified by code review, unit tests, and available local platform tests;
    Windows mounted-volume scenarios still need hardware/VHDX verification.
- Logs: not committed (`%TEMP%` checks)

## 2026-12-21 - Localize human-readable generated timestamps

- Environment: Windows 11 build 26300, x86_64; user locale ja-JP; local timezone
  UTC+09:00
- Filesystem: NTFS
- Fixture / cache (warm): `<temp-small-fixture>` (1 file) for format checks
- Privilege: standard user
- dskr: branch `feature/local-locale-generated-time`
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <temp-small-fixture> --no-tui --format <report|markdown|html|json>
    --color never --top 1` (with `--depth 0` for Markdown / HTML)
- Result:
  - Text report, Markdown, and HTML showed local OS-locale timestamps such as
    `2026/12/21 12:39:25` (ja-JP regional format, UTC+09:00).
  - JSON `generated_at` remained UTC ISO-8601, for example
    `2026-12-21T03:39:25.474Z`.
  - Tests passed both without and with `probe` (lib `435`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests). Clippy (both feature sets), fmt, and Linux / macOS
    target checks passed.
- Details:
  - Added `ReportMeta::generated_at_local`; text / Markdown / HTML use it,
    while JSON continues to use `generated_at` (UTC ISO-8601).
  - `timefmt::locale_datetime` formats local time with the OS regional short
    date and time (`GetDateFormatW` / `GetTimeFormatW` on Windows with buffer
    length validation; per-thread `newlocale` / `uselocale` / `strftime` on
    Unix). It falls back to local fixed format and then UTC; localized values
    are sanitized/escaped in text and Markdown output.
  - TUI export filenames (`timestamp_slug`) now use local time; added tests
    for local rendering, JSON preservation, timestamp shape, and `build_meta`
    population.
- Not run:
  - Non-ja-JP Windows regional formats, Linux musl / macOS runtime locale
    checks, or cold-cache measurements.
- Limitations:
  - Display format follows the OS regional settings independently of `--lang`;
    JSON / CSV machine-readable timestamps remain UTC.
- Logs: not committed (`%TEMP%` checks)

## 2026-12-21 - Apply HTML escaping while rendering embedded trees

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Filesystem: NTFS
- Fixtures / cache (warm): `<fixture-100k>` (100,000 files, 100
  directories x 1,000) and `<fixture-1m>` (1,000,000 files, 1,000
  directories x 1,000)
- Privilege: standard user
- dskr: parent `perf/tree-render-scratch` (`046e251`) baseline vs integrated
  `perf/tree-html-direct` (`e4c962f`)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <fixture> --no-tui --format <html|markdown> --color never
    --depth 2 --top 0 --output NUL` (11-15 interleaved runs)
  - HTML / Markdown / tree output comparisons at 100k
- Result:
  - `<fixture-1m>` HTML `--depth 2 --top 0`: `353.56 -> 317.06 ms`
    (`10.3%` faster; average `10.6%` faster).
  - `<fixture-1m>` Markdown `--depth 2 --top 0`: `346.51 -> 304.55 ms`
    (`12.1%` faster; average `11.8%` faster).
  - `<fixture-100k>` HTML `--depth 2 --top 0`: `49.51 -> 45.83 ms`
    (`7.4%` faster; average `6.7%` faster).
  - `<fixture-100k>` Markdown `--depth 2 --top 0`: `48.56 -> 44.67 ms`
    (`8.0%` faster; average `7.4%` faster).
  - Plain tree guard (`1M --depth 2`): `109.79 -> 110.04 ms` (`-0.2%`
    median, `-0.9%` average; neutral within warm-cache noise).
  - Output equivalence: 100k tree byte-identical; HTML differed only in 2
    metadata lines and Markdown only in 4 metadata lines; escaped rows and
    embedded tree content matched.
  - Tests passed both without and with `probe` (lib `432`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests). Clippy (both feature sets), fmt, and Linux / macOS
    target checks passed.
- Details:
  - Markdown / HTML `<pre>` blocks now use `render_tree_html_escaped`
    instead of generating a plain tree string and scanning the whole string
    again with `write_html_escape_pre`.
  - `render_tree_inner` takes an `escape_html` flag: it escapes the
    sanitized root label with `push_html_escape` and node names through
    `push_sanitized_os_str_html`. Printable ASCII names without
    `& < > " '` take a direct byte path; other names are sanitized first and
    then escaped. Fixed tree punctuation, glyphs, sizes, and percentages
    need no escaping.
  - Retained `write_html_escape_pre` / `html_escape_pre` as test-only
    reference helpers and added `escaped_tree_render_matches_html_pre_escape`
    covering `<script>|x` and `a&b"c'd` names.
- Not run:
  - Cold-cache measurements, SMB / exFAT / FAT32, or macOS runtime
    benchmarks.
- Limitations:
  - Improvement applies only when Markdown / HTML embed a tree
    (`--depth > 0`); list-only output is unchanged. Plain tree rendering
    remains within warm-cache measurement noise. Single-host measurements
    include process startup.
- Logs: not committed (`%TEMP%` benchmark and comparison outputs)

## 2026-12-21 - Preallocate tree output from visible node count

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Filesystem: NTFS
- Fixtures / cache (warm): `<fixture-100k>` (100,000 files, 100
  directories x 1,000), `<fixture-1m>` (1,000,000 files, 1,000 directories
  x 1,000), and `<fixture-dirs1000>` (1,000 empty directories)
- Privilege: standard user
- dskr: parent `perf/escape-byte-table` (`699c004`) baseline vs integrated
  `perf/tree-render-scratch` (`23cda45`)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <fixture> --no-tui --format tree --color never --depth <N>
    --top 0 --output NUL` (interleaved 3-way cycles with the parent binary,
    13 runs for 1M, 17 for 100k, 21 for directories)
  - Tree output comparisons for depth 1 / 2 / 3, `--top 0`, `--top 20`,
    and `--ascii`
- Result:
  - `<fixture-1m>` `--depth 2 --top 0`: median `124.30 -> 110.25 ms`
    (`11.3%` faster; average `124.63 -> 110.59 ms`, `11.3%` faster).
  - `<fixture-100k>` `--depth 2 --top 0`: median `26.17 -> 24.29 ms`
    (`7.2%` faster; average `26.31 -> 24.39 ms`, `7.3%` faster).
  - `<fixture-dirs1000>` depth 1 / 3: neutral within run noise.
  - Output equivalence: all compared tree outputs were byte-identical,
    including the 45,054,090-byte 1M output, ASCII and top-truncated
    variants.
  - Tests passed both without and with `probe` (lib `431`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests). Clippy (both feature sets), fmt, and Linux / macOS
    target checks passed.
- Details:
  - When `--depth > 0` and `--top 0`, `render_tree` now walks only directory
    nodes up to the requested depth to count visible child rows, then
    preallocates the output `String` at `lines * 64` bytes (capped at
    64 MiB).
  - This avoids repeated `String` reallocations and copies on Windows for
    large tree output; per-level reservation remains for top-limited or
    unusually long trees.
- Not run:
  - Cold-cache measurements, SMB / exFAT / FAT32, or macOS runtime
    benchmarks.
- Limitations:
  - Preallocation is skipped when `--top` limits output, so those runs rely
    on the previous incremental reservation. Single-host warm-cache
    measurements include process startup.
- Logs: not committed (`%TEMP%` benchmark and comparison outputs)

## 2026-12-21 - Use lookup table for Markdown code escaping

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Filesystem: NTFS
- Fixtures / cache (warm): `<fixture-100k>` (100,000 files, 100
  directories x 1,000) and `<fixture-1m>` (1,000,000 files, 1,000
  directories x 1,000)
- Privilege: standard user
- dskr: parent `perf/output-row-chunk` (`df3ba86`) baseline vs integrated
  `perf/escape-byte-table` (`066354e`)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <fixture> --no-tui --format markdown --color never
    --depth <0|2> --top 0 --output NUL` (9-13 interleaved runs)
  - Markdown output comparisons at 100k for depth 0 and 2
- Result:
  - `<fixture-1m>` `--depth 0 --top 0`: `268.47 -> 259.42 ms` (`3.4%`
    faster; average `3.3%`); a focused recheck measured
    `270.54 -> 256.87 ms` (`5.1%` faster; average `4.9%`).
  - `<fixture-1m>` `--depth 2 --top 0`: `369.27 -> 355.19 ms` (`3.8%`
    faster; average `3.4%`).
  - `<fixture-100k>` `--depth 0 --top 0`: `40.52 -> 39.64 ms` (`2.2%`
    faster; average `1.8%`); depth 2 `52.12 -> 50.36 ms` (`3.4%` faster;
    average `3.6%`).
  - Output equivalence: 100k Markdown depth 0 / 2 differed only in
    generated-time / free-space / elapsed-scan metadata lines; all escaped
    rows and embedded tree content matched.
  - Tests passed both without and with `probe` (lib `431`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests). Clippy (both feature sets), fmt, and Linux / macOS
    target checks passed.
- Details:
  - Replaced the per-byte `match` in `push_md_code_content` with a
    256-entry `MD_CODE_REPLACEMENT` lookup table. Control bytes
    (`0x00..=0x1f`, `0x7f`) map to a space, HTML / Markdown-special ASCII
    bytes map to their existing entity strings, and all other bytes map to
    an empty string (copy through).
  - Kept the existing C1 control lookahead (`0xc2` + `0x80..=0x9f`) and
    run-copy behavior, so output is unchanged.
  - Extended `markdown_escaping_handles_syntax` with explicit expected
    output for every special ASCII character, control bytes, and a C1
    control.
  - A comparable lookup-table variant for HTML escaping was tested and
    discarded because it did not consistently improve HTML list output;
    only the Markdown table was kept.
- Not run:
  - Cold-cache measurements, SMB / exFAT / FAT32, or macOS runtime
    benchmarks.
- Limitations:
  - Improvement is specific to Markdown code escaping; escaping-heavy
    Markdown rows and embedded trees benefit most, while scan-dominated
    output remains mostly unchanged. Single-host warm-cache measurements
    include process startup.
- Logs: not committed (`%TEMP%` benchmark and comparison outputs)

## 2026-12-21 - Batch human-readable list rows before writing

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Filesystem: NTFS
- Fixtures / cache (warm): `<fixture-100k>` (100,000 files, 100
  directories x 1,000) and `<fixture-1m>` (1,000,000 files, 1,000
  directories x 1,000)
- Privilege: standard user
- dskr: parent `perf/tree-render-buffer` (`42e0da9`) baseline vs integrated
  `perf/output-row-chunk` (`3a33f3c`)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <fixture> --no-tui --format <flat|report|markdown|html>
    --color never --depth <0|2> --top 0 --output NUL`
    (11-13 interleaved runs for 1M, 11 for 100k)
  - Output comparisons for flat / report / Markdown / HTML at 100k and
    flat at 1M
- Result:
  - `<fixture-1m>` `--depth 0 --top 0` (13 runs, focused recheck):
    - flat median `218.71 -> 215.82 ms` (`1.3%` faster; average `1.7%`)
    - report median `244.85 -> 242.07 ms` (`1.1%` faster; average `1.0%`)
    - Markdown median `270.08 -> 265.43 ms` (`1.7%` faster; average `1.6%`)
    - HTML median `268.48 -> 266.54 ms` (`0.7%` faster; average `1.0%`)
    - An earlier 11-run pass reached `3.1%` faster for flat and `2.5%` for
      HTML, while Markdown was neutral in that pass; treat single-run deltas
      as warm-cache noise around a small consistent gain.
  - `<fixture-100k>` `--depth 0 --top 0`: flat `36.84 -> 36.25 ms` (`1.6%`
    faster, average `2.0%`); report `38.85 -> 38.21 ms` (`1.7%` faster);
    Markdown / HTML list output was neutral to small.
  - Output equivalence: 1M flat output was byte-identical (`101,090,084`
    bytes); 100k flat byte-identical; report / Markdown / HTML differed only
    in generated-time / free-space / elapsed-scan metadata lines.
  - Tests passed both without and with `probe` (lib `431`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests). Clippy (both feature sets), fmt, and Linux / macOS
    target checks passed.
- Details:
  - Added a shared `ROW_WRITE_CHUNK` (256 KiB) in `output/mod.rs`.
  - Report / flat / Markdown / HTML list loops now append rows directly into
    a reusable chunk `String` and flush when it reaches the chunk threshold
    (and at the end of each table/list section), avoiding per-row
    `write_all` calls through `&mut dyn Write` and BufWriter.
  - Added `large_list_output_crosses_write_chunk_without_loss` covering all
    four formats with 5,000 entries, asserting output exceeds the chunk size
    and boundary rows remain present exactly once (flat also verifies line
    count).
- Not run:
  - Cold-cache measurements, SMB / exFAT / FAT32, or macOS runtime
    benchmarks.
- Limitations:
  - Gains are modest and require large list output; small trees and
    scan-dominated runs are neutral. Tree rendering and JSON / CSV are
    unchanged in this step. Single-host warm-cache measurements include
    process startup.
- Logs: not committed (`%TEMP%` benchmark and comparison outputs)

## 2026-12-21 - Reuse tree prefix buffer and reserve tree output

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Filesystem: NTFS
- Fixtures / cache (warm): `<fixture-100k>` (100,000 files, 100
  directories x 1,000), `<fixture-1m>` (1,000,000 files, 1,000 directories
  x 1,000), `<fixture-dirs1000>` (1,000 empty directories)
- Privilege: standard user
- dskr: parent `perf/path-ascii-fast` (`527985e`) baseline vs integrated
  `perf/tree-render-buffer` (`36d90f4`)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <fixture> --no-tui --format tree --color never --depth <N>
    --top <N> --output NUL` (interleaved runs; warm-up + 11 runs for 1M,
    15 for directories, 11 for 100k)
  - Tree output comparisons at depth 0 / 1 / 2 with `--top 0`, `--top 20`,
    `--top 3`, `--ascii`, `--sort name:asc`, and `--color always`
- Result:
  - `<fixture-1m>` `--depth 2 --top 0`: median `244.95 -> 231.12 ms`
    (`5.7%` faster; average `5.5%` faster).
  - `<fixture-100k>` `--depth 2 --top 0`: median `26.82 -> 26.81 ms`
    (neutral; average `0.7%` faster).
  - `<fixture-dirs1000>` `--depth 1 --top 0`: median `24.72 -> 24.60 ms`
    (`0.5%` faster; average `1.2%` faster).
  - Output equivalence: all compared tree outputs were byte-identical
    (including 45,054,090-byte 1M output, `--top` truncation, ASCII and
    color variants).
  - Tests passed both without and with `probe` (lib `430`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests). Clippy (both feature sets), fmt, and Linux / macOS
    target checks passed.
- Details:
  - Replaced recursive tree prefix `format!` allocation with one mutable
    prefix buffer that appends branch glyphs before recursion and truncates
    after it.
  - Reserve an estimated line count (`shown_rows * 64`, capped at 1 MiB per
    level) before rendering children, reducing reallocations for large tree
    output.
  - Use `Tree::node_and_name` to avoid duplicate node lookup, and append
    directory file counts with `push_human_count` / `push_u64` instead of
    `write!`.
- Not run:
  - Cold-cache measurements, SMB / exFAT / FAT32, or macOS runtime
    benchmarks.
- Limitations:
  - The gain is concentrated in large, deep tree output; scans and trees
    truncated by `--top` are dominated by scanning and remain neutral to
    small. Single-host warm-cache measurements include process startup.
- Logs: not committed (`%TEMP%` benchmark and comparison outputs)

## 2026-12-21 - Fast-path ASCII OsStr lossy conversion in paths

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Filesystem: NTFS
- Fixture / cache (warm): `<fixture-100k>` (100,000 files, 100
  directories x 1,000)
- Privilege: standard user
- dskr: parent `perf/text-root-path-cache` (`b73adec`) baseline vs
  integrated `perf/path-ascii-fast` (`4a1911b`)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <fixture-100k> --no-tui --format <flat|report> --color never
    --top 0 --output NUL` and Markdown / HTML `--depth 0 --top 0`
    (15 interleaved runs each)
  - flat output comparison
- Result:
  - `flat --top 0`: median `36.69 -> 36.48 ms` (`0.6%` faster).
  - `report --top 0`: `38.42 -> 37.96 ms` (`1.2%` faster).
  - Markdown `--depth 0 --top 0`: `41.03 -> 40.32 ms` (`1.7%` faster).
  - HTML `--depth 0 --top 0`: `40.86 -> 40.72 ms` (`0.3%` faster).
  - Flat output byte-identical.
  - Tests passed both without and with `probe` (lib `430`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests). Clippy (both feature sets), fmt, and Linux / macOS
    target checks passed.
- Details:
  - Added `format::push_os_str_lossy`: when `OsStr::as_encoded_bytes()` is
    ASCII it appends the bytes as `&str` directly; non-ASCII paths keep the
    existing `to_string_lossy` fallback. Used in incremental path traversal
    and `display_path` / `push_display_path`.
  - Added a unit test comparing ASCII and Unicode paths against
    `to_string_lossy`.
- Not run:
  - Cold-cache measurements, SMB / exFAT / FAT32, or macOS runtime
    benchmarks.
- Limitations:
  - Improvement is small and mostly helps list path construction; scans
    and non-ASCII-heavy trees are unchanged. Single-host warm-cache
    measurements include process startup.
- Logs: not committed (`%TEMP%` benchmark and comparison outputs)

## 2026-12-21 - Reuse sanitized root prefix for report and flat paths

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Filesystem: NTFS
- Fixture / cache (warm): `<fixture-100k>` (100,000 files, 100
  directories x 1,000)
- Privilege: standard user
- dskr: parent `perf/output-root-path-cache` (`09db182`) baseline vs
  integrated `perf/text-root-path-cache` (`1e10ffa`)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <fixture-100k> --no-tui --format <flat|report> --color never
    --top 0 --output NUL` (15 interleaved runs)
  - flat / report output comparisons
- Result:
  - `flat --top 0`: median `39.15 -> 36.74 ms` (`6.2%` faster).
  - `report --top 0`: `41.07 -> 38.69 ms` (`5.8%` faster; average `6.2%`
    faster).
  - Output equivalence: flat byte-identical; report differed only in its
    generated-timestamp line.
  - Tests passed both without and with `probe` (lib `429`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests). Clippy (both feature sets), fmt, and Linux / macOS
    target checks passed.
- Details:
  - Report / flat row loops now compute the sanitized root prefix once and
    use `push_sanitized_path`: when a row path begins with the root prefix,
    append the cached sanitized root plus the sanitized suffix; otherwise
    fall back to sanitizing the full path.
  - Sanitization is character-wise, so concatenating sanitized prefix and
    suffix preserves the exact previous output.
- Not run:
  - Cold-cache measurements, SMB / exFAT / FAT32, or macOS runtime
    benchmarks.
- Limitations:
  - Improvement applies to sanitized path columns in report / flat output.
    Trees, JSON / CSV, and Markdown / HTML already had separate path
    handling. Single-host warm-cache measurements include process startup.
- Logs: not committed (`%TEMP%` benchmark and comparison outputs)

## 2026-12-21 - Cache escaped root prefixes for Markdown and HTML rows

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Filesystem: NTFS
- Fixture / cache (warm): `<fixture-100k>` (100,000 files, 100
  directories x 1,000)
- Privilege: standard user
- dskr: parent `perf/html-row-integers` (`2239cba`) baseline vs integrated
  `perf/output-root-path-cache` (`98c71f3`)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <fixture-100k> --no-tui --format <markdown|html> --color never
    --depth <0|2> --top 0 --output NUL` (7 interleaved runs)
  - Markdown / HTML output comparisons at depth 0 and 2
- Result:
  - Markdown `--depth 0 --top 0`: median `52.51 -> 41.90 ms` (`20.2%`
    faster).
  - Markdown `--depth 2 --top 0`: `63.49 -> 51.86 ms` (`18.3%` faster).
  - HTML `--depth 0 --top 0`: `45.38 -> 41.23 ms` (`9.1%` faster).
  - HTML `--depth 2 --top 0`: `55.77 -> 51.58 ms` (`7.5%` faster).
  - Output equivalence: only generated-timestamp / scan-metadata lines
    differed; all rows and embedded tree content matched.
  - Tests passed both without and with `probe` (lib `429`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests). Clippy (both feature sets), fmt, and Linux / macOS
    target checks passed.
- Details:
  - Split Markdown code escaping into `push_md_code_content` (no wrapping
    `<code>` tags); Markdown and HTML list rows now compute the escaped
    root path once and, when a row path starts with it, emit the cached
    prefix plus the escaped suffix only.
  - Fallback to escaping the full path is preserved for paths that do not
    match the root prefix; row `<code>` tags, HTML attributes, and newlines
    are unchanged.
- Not run:
  - Cold-cache measurements, SMB / exFAT / FAT32, or macOS runtime
    benchmarks.
- Limitations:
  - Improvement applies to Markdown / HTML top-list paths; tree rendering
    and report / flat paths are unchanged in this step. Measurements are
    single-host warm cache including process startup.
- Logs: not committed (`%TEMP%` benchmark and comparison outputs)

## 2026-12-21 - Append HTML numeric attributes without format machinery

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Filesystem: NTFS
- Fixture / cache (warm): `<fixture-100k>` (100,000 files, 100
  directories x 1,000)
- Privilege: standard user
- dskr: parent `perf/tree-osstr-sanitize` (`3a95ef9`) baseline vs integrated
  `perf/html-row-integers` (`071f4be`)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <fixture-100k> --no-tui --format html --color never
    --depth <0|2> --top 0 --output NUL` (7 interleaved runs)
  - HTML output comparisons at depth 0 and 2
- Result:
  - HTML `--depth 0 --top 0`: median `49.61 -> 46.20 ms` (`6.9%` faster).
  - HTML `--depth 2 --top 0`: `59.95 -> 56.12 ms` (`6.4%` faster).
  - Output equivalence: only generated-timestamp / scan-metadata lines
    differed; all attributes, tables, and tree content matched.
  - Tests passed both without and with `probe` (lib `429`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests). Clippy (both feature sets), fmt, and Linux / macOS
    target checks passed.
- Details:
  - Added `format::push_u64` to write decimal digits directly into a
    `String`; HTML row generation now uses it for raw `data-value`
    attributes (size and file count) instead of `write!` integer formatting.
  - Added a unit test matching `push_u64` against `format!` across boundary
    values.
- Not run:
  - Cold-cache measurements, SMB / exFAT / FAT32, or macOS runtime
    benchmarks.
- Limitations:
  - Improvement is specific to HTML row numeric attributes; other formats
    already used direct formatting helpers. Single-host warm-cache
    measurements include process startup.
- Logs: not committed (`%TEMP%` benchmark and comparison outputs)

## 2026-12-21 - Avoid lossy conversion for ASCII tree names

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Filesystem: NTFS
- Fixture / cache (warm): `<fixture-100k>` (100,000 files, 100
  directories x 1,000)
- Privilege: standard user
- dskr: parent `perf/tree-size-cache` (`13925d8`) baseline vs integrated
  `perf/tree-osstr-sanitize` (`f91df96`)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <fixture-100k> --no-tui --format <tree|markdown|html> --color
    never --depth 2 --top 0 --output NUL` (7 interleaved runs)
  - output comparisons for tree / Markdown / HTML depth 2
- Result:
  - `tree --depth 2 --top 0`: median `27.78 -> 27.48 ms` (`1.1%` faster).
  - Markdown `--depth 2 --top 0`: `66.32 -> 63.61 ms` (`4.1%` faster).
  - HTML `--depth 2 --top 0`: `61.42 -> 60.12 ms` (`2.1%` faster).
  - Output equivalence: tree byte-identical; Markdown / HTML differed only
    in generated-timestamp / metadata lines.
  - Tests passed both without and with `probe` (lib `428`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests). Clippy (both feature sets), fmt, and Linux / macOS
    target checks passed.
- Details:
  - Added `push_sanitized_os_str`: printable ASCII names are copied
    directly from `OsStr::as_encoded_bytes()` without a UTF-8
    `to_string_lossy` conversion, while other names keep the existing lossy
    + character sanitization path.
  - Tree display names use the new helper. Added a unit test verifying ASCII
    / Unicode / control / bidi outputs match `sanitize_display`.
- Not run:
  - Cold-cache measurements, SMB / exFAT / FAT32, or macOS runtime
    benchmarks.
- Limitations:
  - Improvement is confined to tree name rendering; overall gain is modest
    (Windows tree ~1%, embedded Markdown / HTML ~2-4%). Single-host
    warm-cache measurements include process startup.
- Logs: not committed (`%TEMP%` benchmark and comparison outputs)

## 2026-12-21 - Reuse cached size and percent formatting in tree rows

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Filesystem: NTFS
- Fixture / cache (warm): `<fixture-100k>` (100,000 files, 100
  directories x 1,000)
- Privilege: standard user
- dskr: parent `perf/output-size-cache` (`ac64b75`) baseline vs integrated
  `perf/tree-size-cache` (`b44d99e`)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <fixture-100k> --no-tui --format <tree|markdown|html> --color
    never --depth 2 --top 0 --output NUL` (7 interleaved runs)
  - output comparisons for tree / Markdown / HTML depth 2
- Result:
  - `tree --depth 2 --top 0`: median `33.53 -> 28.50 ms` (`15.0%` faster).
  - Markdown `--depth 2 --top 0`: `70.79 -> 66.60 ms` (`5.9%` faster).
  - HTML `--depth 2 --top 0`: `64.93 -> 60.32 ms` (`7.1%` faster).
  - Output equivalence: tree byte-identical; Markdown / HTML differed only
    in generated-timestamp / scan-metadata lines.
  - Tests passed both without and with `probe` (lib `427`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests). Clippy (both feature sets), fmt, and Linux / macOS
    target checks passed.
- Details:
  - `render_children` now uses `SizeFormatCache` and `PercentFormatCache`
    per directory, preserving width alignment and decimal formatting while
    avoiding repeated float/integer formatting for rows sharing sizes or
    percentages.
- Not run:
  - Cold-cache measurements, mixed-size deep trees, SMB / exFAT / FAT32, or
    macOS runtime benchmarks.
- Limitations:
  - Tree rendering only; flat / report / Markdown / HTML list rows already
    used shared formatting caches. Single-host warm-cache measurements
    include process startup.
- Logs: not committed (`%TEMP%` benchmark and comparison outputs)

## 2026-12-21 - Cache formatted size values across rows

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Filesystem: NTFS
- Fixture / cache (warm): `<fixture-100k>` (100,000 files, 100
  directories x 1,000)
- Privilege: standard user
- dskr: parent `perf/output-top-prealloc` (`27d1832`) baseline vs
  integrated `perf/output-size-cache` (`1d5ff50`)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <fixture-100k> --no-tui --format <flat|report> --color never
    --top 0 --output NUL` and Markdown / HTML `--depth 0 --top 0`
    (15 interleaved runs each)
  - output comparisons for flat / report / Markdown / HTML
- Result:
  - `flat --top 0`: median `40.88 -> 38.99 ms` (`4.6%` faster).
  - `report --top 0`: `42.47 -> 40.90 ms` (`3.7%` faster).
  - Markdown `--depth 0 --top 0`: `52.60 -> 52.67 ms` (`-0.1%`, neutral).
  - HTML `--depth 0 --top 0`: `48.00 -> 47.56 ms` (`0.9%` faster).
  - Output equivalence: flat byte-identical; report / Markdown / HTML
    differed only in generated-timestamp / metadata lines.
  - Tests passed both without and with `probe` (lib `427`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests). Clippy (both feature sets), fmt, and Linux / macOS
    target checks passed.
- Details:
  - Added `SizeFormatCache`, a one-entry cache keyed by byte count and
    `SizeFormat`, reusing the last formatted size string across consecutive
    rows. Report / flat / Markdown / HTML row loops use it with manual
    padding for alignment.
  - Added a unit test comparing cached size formatting against `format!`
    across unit systems, fixed/auto display modes, and boundary sizes.
- Not run:
  - Cold-cache measurements, mixed-size real-world workloads, SMB / exFAT /
    FAT32, or macOS runtime benchmarks.
- Limitations:
  - Gains depend on consecutive rows sharing sizes; mixed-size lists fall
    back to formatting each changed row. Windows gains were modest; WSL2
    showed much larger gains (about 19-21% across formats). Measurements
    include process startup.
- Logs: not committed (`%TEMP%` benchmark and comparison outputs)

## 2026-12-21 - Preallocate report and Markdown/HTML top lists

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Filesystem: NTFS
- Fixture / cache (warm): `<fixture-100k>` (100,000 files, 100
  directories x 1,000)
- Privilege: standard user
- dskr: parent `perf/output-flat-prealloc` (`6803dd1`) baseline vs
  integrated `perf/output-top-prealloc` (`d70861e`)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <fixture-100k> --no-tui --format <report|markdown|html>
    --color never --top 0 --output NUL` (15 interleaved runs)
  - `report --top 10` regression check
  - output comparisons for report / Markdown / HTML
- Result:
  - report `--top 0`: median `45.04 -> 43.64 ms` (`3.1%` faster).
  - Markdown `--depth 0 --top 0`: `54.50 -> 52.86 ms` (`3.0%` faster).
  - HTML `--depth 0 --top 0`: `49.65 -> 48.17 ms` (`3.0%` faster).
  - `report --top 10`: `20.88 -> 20.76 ms` (`0.6%`, neutral).
  - Output equivalence: only generated-timestamp / scan-metadata lines
    differed.
  - Tests passed both without and with `probe` (lib `426`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests). Clippy (both feature sets), fmt, and Linux / macOS
    target checks passed.
- Details:
  - When top is unlimited, `collect_top_dirs_and_files` now preallocates
    `unlimited_dirs` / `unlimited_files` using the root node's aggregated
    `dir_count` / `file_count`. Limited top lists still start empty and use
    the existing bounded heaps, avoiding over-allocation for `--top N`.
- Not run:
  - Cold-cache measurements, SMB / exFAT / FAT32, or macOS runtime
    benchmarks.
- Limitations:
  - Improvement applies to unlimited top lists in report / Markdown / HTML;
    WSL2 measured neutral results (report `-0.1%`, Markdown `+0.2%`, HTML
    `+1.6%`). Measurements include process startup.
- Logs: not committed (`%TEMP%` benchmark and comparison outputs)

## 2026-12-21 - Preallocate flat entry vector and skip shrink copy

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Filesystem: NTFS
- Fixture / cache (warm): `<fixture-100k>` (100,000 files, 100
  directories x 1,000)
- Privilege: standard user
- dskr: parent `perf/output-percent-cache` (`6a35cd0`) baseline vs
  integrated `perf/output-flat-prealloc` (`26cba49`)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <fixture-100k> --no-tui --format flat --color never --top 0
    --output NUL` (31 interleaved runs)
  - flat output byte comparison
- Result:
  - `flat --top 0`: median `42.67 -> 40.57 ms` (`4.9%` faster; average
    `42.87 -> 40.68 ms`, `5.1%` faster).
  - Flat output byte-identical.
  - Tests passed both without and with `probe` (lib `426`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests). Clippy (both feature sets), fmt, and Linux / macOS
    target checks passed.
- Details:
  - `collect_all` traverses every tree node, so it now allocates its
    `Vec<Entry>` with `tree.nodes.len()` capacity up front instead of
    growing geometrically.
  - Removed `entries.shrink_to_fit()` from `write_flat`, avoiding a full
    vector reallocation/copy immediately before row output.
- Not run:
  - Cold-cache measurements, SMB / exFAT / FAT32, or macOS runtime
    benchmarks.
- Limitations:
  - Improvement is specific to flat list output. WSL2 measured neutral
    median (`63.9 -> 64.0 ms`) with a small average improvement, so the
    gain is allocator/platform-dependent. Measurements include process
    startup.
- Logs: not committed (`%TEMP%` benchmark and comparison outputs)

## 2026-12-21 - Cache formatted percentage values across rows

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Filesystem: NTFS
- Fixture / cache (warm): `<fixture-100k>` (100,000 files, 100
  directories x 1,000)
- Privilege: standard user
- dskr: parent `perf/markdown-escape-fastpath` (`19e0e2b`) baseline vs
  integrated `perf/output-percent-cache` (`490f713`)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <fixture-100k> --no-tui --format <flat|report> --color never
    --top 0 --output NUL` and Markdown / HTML `--depth 0 --top 0`
    (7 interleaved runs each)
  - output comparisons for flat / report / Markdown / HTML
- Result:
  - `flat --top 0`: median `47.22 -> 43.86 ms` (`7.1%` faster).
  - `report --top 0`: `48.19 -> 44.08 ms` (`8.5%` faster).
  - Markdown `--depth 0 --top 0`: `58.47 -> 56.61 ms` (`3.2%` faster).
  - HTML `--depth 0 --top 0`: `55.08 -> 51.36 ms` (`6.8%` faster).
  - Output equivalence: flat byte-identical; report / Markdown / HTML
    differed only in generated-timestamp / scan-metadata lines.
  - Tests passed both without and with `probe` (lib `426`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests). Clippy (both feature sets), fmt, and Linux / macOS
    target checks passed.
- Details:
  - Added `PercentFormatCache`, a one-entry cache keyed by the percentage's
    `f64` bits and precision, reusing the last formatted decimal string
    across consecutive rows. Report / flat / Markdown / HTML row loops use
    it for 1-decimal and HTML's 4-decimal values, with manual padding for
    width alignment.
  - Added a unit test matching cached formatting against `format!` for
    several values at width/precision combinations.
- Not run:
  - Cold-cache measurements, varying-percentage real-world mixes, SMB /
    exFAT / FAT32, or macOS runtime benchmarks.
- Limitations:
  - Gains are largest when adjacent rows share a percentage (common on
    uniform fixtures); varying percentages fall back to normal formatting
    with a small cache check. Single-host warm-cache measurements include
    process startup.
- Logs: not committed (`%TEMP%` benchmark and comparison outputs)

## 2026-12-21 - Byte-scan Markdown code escaping

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Filesystem: NTFS
- Fixture / cache (warm): `<fixture-100k>` (100,000 files, 100
  directories x 1,000)
- Privilege: standard user
- dskr: parent `perf/html-escape-fastpath` (`42677c7`) baseline vs
  integrated `perf/markdown-escape-fastpath` (`fc27bc5`)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <fixture-100k> --no-tui --format markdown --color never
    --depth <0|2> --top 0 --output NUL` (7 interleaved runs)
  - Markdown output comparisons at depth 0 and 2
- Result:
  - Markdown `--depth 0 --top 0`: median `60.30 -> 58.26 ms` (`3.4%`
    faster).
  - Markdown `--depth 2 --top 0`: `77.76 -> 74.86 ms` (`3.7%` faster).
  - Output equivalence: only generated-timestamp lines differed; all table
    and tree lines matched.
  - Tests passed both without and with `probe` (lib `425`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests). Clippy (both feature sets), fmt, and Linux / macOS
    target checks passed.
- Details:
  - `push_md_code` now scans raw UTF-8 bytes, copies unescaped runs with
    `push_str`, and emits the same Markdown escape sequences for ASCII
    syntax characters, control bytes/DEL, and C1 controls. Non-ASCII text
    remains byte-identical.
  - Added a unit test comparing the byte-scan path against the shared
    `md_code` helper for plain, Windows path, syntax-heavy, control/C1, and
    Unicode inputs.
- Not run:
  - Cold-cache measurements, SMB / exFAT / FAT32, or macOS runtime
    benchmarks.
- Limitations:
  - Improvement applies to Markdown inline-code path escaping; HTML / JSON
    / CSV paths are unchanged in this step. Measurements are single-host
    warm cache including process startup.
- Logs: not committed (`%TEMP%` benchmark and comparison outputs)

## 2026-12-21 - Fast-path HTML escaping for plain text

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Filesystem: NTFS
- Fixture / cache (warm): `<fixture-100k>` (100,000 files, 100
  directories x 1,000)
- Privilege: standard user
- dskr: parent `perf/sanitize-ascii-fastpath` (`e41dae4`) baseline vs
  integrated `perf/html-escape-fastpath` (`175cfcc`)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <fixture-100k> --no-tui --format html --color never
    --depth <0|2> --top 0 --output NUL` (7 interleaved runs)
  - HTML output comparisons at depth 0 and 2
- Result:
  - HTML `--depth 0 --top 0`: median `62.38 -> 56.29 ms` (`9.8%` faster).
  - HTML `--depth 2 --top 0`: `79.74 -> 73.24 ms` (`8.2%` faster).
  - Output equivalence: only generated-timestamp / free-space / scan
    metadata lines differed; all table and tree content matched.
  - Tests passed both without and with `probe` (lib `424`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests). Clippy (both feature sets), fmt, and Linux / macOS
    target checks passed.
- Details:
  - `push_html_escape` now scans raw bytes for HTML specials, control bytes,
    DEL, and UTF-8 C1 controls; when none are present it appends the input
    unchanged instead of iterating chars and matching each char. Strings
    needing escaping keep the existing character-based path.
  - Added a unit test comparing fast-path and helper output for plain,
    special-character, control, C1-control, and Unicode inputs.
- Not run:
  - Cold-cache measurements, SMB / exFAT / FAT32, or macOS runtime
    benchmarks.
- Limitations:
  - Improvement applies to HTML escaping call sites; Markdown / other
    formats are unchanged in this step. Measurements are single-host warm
    cache including process startup.
- Logs: not committed (`%TEMP%` benchmark and comparison outputs)

## 2026-12-21 - Fast-path printable ASCII sanitization

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Filesystem: NTFS
- Fixture / cache (warm): `<fixture-100k>` (100,000 files, 100
  directories x 1,000)
- Privilege: standard user
- dskr: parent `perf/output-path-traversal-buffer` (`2ac9eae`) baseline vs
  integrated `perf/sanitize-ascii-fastpath` (`ff4a46d`)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <fixture-100k> --no-tui --format <flat|report> --color never
    --top 0 --output NUL`, plus tree / Markdown depth 2 top 0
    (7 interleaved runs each)
  - output comparisons for flat / report / tree / Markdown / HTML
- Result:
  - `flat --top 0`: median `54.85 -> 47.07 ms` (`14.2%` faster).
  - `report --top 0`: `57.96 -> 48.11 ms` (`17.0%` faster).
  - `tree --depth 2 --top 0`: `35.60 -> 33.18 ms` (`6.8%` faster).
  - Markdown `--depth 2 --top 0`: `79.06 -> 76.54 ms` (`3.2%` faster).
  - Output equivalence: flat / tree byte-identical; report / Markdown /
    HTML differed only in generated-timestamp / free-space / scan-metadata
    lines.
  - Tests passed both without and with `probe` (lib `423`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests). Clippy (both feature sets), fmt, and Linux / macOS
    target checks passed.
- Details:
  - `push_sanitized_display` now checks whether all bytes are printable
    ASCII (`0x20..0x7e`); if so it appends the string directly. Control
    characters, DEL, bidi controls, and Unicode still take the existing
    character sanitization path.
  - This benefits flat / report path output, tree name rendering, and
    `sanitize_display` users without changing sanitization semantics.
- Not run:
  - Cold-cache measurements, SMB / exFAT / FAT32, or macOS runtime
    benchmarks.
- Limitations:
  - Largest gains are on Windows text list output; WSL measured smaller
    gains for some formats. Single-host warm-cache measurements include
    process startup.
- Logs: not committed (`%TEMP%` benchmark and comparison outputs)

## 2026-12-21 - Build list paths incrementally during traversal

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Filesystem: NTFS
- Fixture / cache (warm): `<fixture-100k>` (100,000 files, 100
  directories x 1,000)
- Privilege: standard user
- dskr: parent `perf/html-tree-escape` (`79dc759`) baseline vs integrated
  `perf/output-path-traversal-buffer` (`cbfb2cb`)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <fixture-100k> --no-tui --format <report|flat> --color never
    --top 0 --output NUL` (31 interleaved runs for report / flat)
  - Markdown / HTML depth 0 top 0 checks (7 interleaved runs)
  - output comparisons for report / flat / Markdown / HTML
- Result:
  - `report --top 0`: median `58.33 -> 57.57 ms` (`1.3%` faster; average
    `1.3%` faster).
  - `flat --top 0`: `56.29 -> 54.61 ms` (`3.0%` faster; average `3.1%`
    faster).
  - Markdown depth 0 top 0 (7-run): `61.47 -> 59.90 ms` (`2.6%` faster);
    HTML `63.27 -> 62.71 ms` (`0.9%` faster).
  - Output equivalence: flat byte-identical; report / Markdown / HTML
    differed only in generated-timestamp / free-space or scan-metadata
    lines.
  - Tests passed both without and with `probe` (lib `423`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests). Clippy (both feature sets), fmt, and Linux / macOS
    target checks passed.
- Details:
  - List traversals previously kept path components in `parts` and rebuilt
    each display path from all ancestors via `display_path`, repeatedly
    converting ancestor names with `to_string_lossy`.
  - `collect_top_dirs_and_files` and `collect_all` now keep one incremental
    path buffer; stack frames store the parent path length, and each popped
    node truncates to its parent and appends its own separator + name once.
    Root trailing separators are preserved by using the trimmed root length
    for root children.
- Not run:
  - Cold-cache measurements, SMB / exFAT / FAT32, or macOS runtime
    benchmarks.
- Limitations:
  - Improvement applies to list-building traversals (report, flat,
    Markdown, HTML); JSON / CSV tree traversal and tree rendering use their
    existing paths. Single-host warm-cache measurements include process
    startup.
- Logs: not committed (`%TEMP%` benchmark and comparison outputs)

## 2026-12-21 - Fast-path escaping for embedded HTML tree blocks

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Filesystem: NTFS
- Fixture / cache (warm): `<fixture-100k>` (100,000 files, 100
  directories x 1,000)
- Privilege: standard user
- dskr: parent `perf/output-markdown-html-rows` (`eae9513`) baseline vs
  integrated `perf/html-tree-escape` (`4f922c4`)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <fixture-100k> --no-tui --format <markdown|html> --color never
    --depth 2 --top 0 --output NUL` (7 interleaved runs)
  - output comparisons for Markdown / HTML depth-2 tree blocks
- Result:
  - Markdown `--depth 2 --top 0`: median `86.90 -> 82.88 ms` (`4.6%`
    faster).
  - HTML `--depth 2 --top 0`: `89.39 -> 82.73 ms` (`7.5%` faster).
  - Output equivalence: Markdown / HTML differed only in generated-timestamp
    / scan-metadata header lines; embedded tree and all rows matched.
  - Tests passed both without and with `probe` (lib `423`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests). Clippy (both feature sets), fmt, and Linux / macOS
    target checks passed.
- Details:
  - Added `write_html_escape_pre`: it scans raw UTF-8 bytes for HTML
    specials, control bytes, and UTF-8 C1 controls; when none are present
    it writes the tree String directly to the destination. Otherwise it
    falls back to the existing `html_escape_pre` implementation.
  - Markdown / HTML now stream the `<pre>` tree block through this writer
    instead of allocating a second escaped String. Added a unit test
    comparing fast-path and fallback output across plain, multibyte,
    special-character, control, and C1-control inputs.
- Not run:
  - Cold-cache measurements, SMB / exFAT / FAT32, or macOS runtime
    benchmarks.
- Limitations:
  - Improvement targets Markdown / HTML embedded tree escaping (and avoids
    a second allocation); fallback escaping behavior is unchanged.
    Measurements are single-host warm cache including process startup.
- Logs: not committed (`%TEMP%` benchmark and comparison outputs)

## 2026-12-21 - Build Markdown and HTML rows without temporary strings

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Filesystem: NTFS
- Fixture / cache (warm): `<fixture-100k>` (100,000 files, 100
  directories x 1,000)
- Privilege: standard user
- dskr: parent `perf/output-row-buffer` (`6158a27`) baseline vs integrated
  `perf/output-markdown-html-rows` (`0a04750`)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <fixture-100k> --no-tui --format <markdown|html> --color never
    --depth <0|2> --top 0 --output NUL` (7 interleaved runs)
  - output comparisons for Markdown / HTML at depth 0 and 2
- Result:
  - Markdown `--depth 0 --top 0`: median `80.09 -> 61.98 ms` (`22.6%`
    faster); HTML `74.39 -> 65.18 ms` (`12.4%` faster).
  - Markdown `--depth 2 --top 0`: `103.61 -> 86.84 ms` (`16.2%` faster);
    HTML `98.88 -> 89.35 ms` (`9.6%` faster).
  - Output equivalence: for all depth 0/2 runs, only the generated
    timestamp (and HTML scan-metadata) line differed; all table/tree rows
    matched exactly.
  - Tests passed both without and with `probe` (lib `422`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests). Clippy (both feature sets), fmt, and Linux / macOS
    target checks passed.
- Details:
  - Added `push_html_escape` and `push_md_code` so escaped path text is
    appended directly into a reusable row buffer instead of allocating a
    String per path.
  - Markdown and HTML top-list loops now format size (`SizeFormat::push_to`),
    count (`push_human_count`), percentages, attributes, and tags into one
    reusable line String and issue one `write_all` per row, preserving exact
    table markup and newlines.
- Not run:
  - Cold-cache measurements, SMB / exFAT / FAT32, or macOS runtime
    benchmarks.
- Limitations:
  - Improvement applies to Markdown / HTML list rows; tree embedding,
    JSON / CSV, and report / flat paths are unchanged in this step.
    Measurements are single-host warm cache including process startup.
- Logs: not committed (`%TEMP%` benchmark and comparison outputs)

## 2026-12-21 - Build report and flat rows in a reusable buffer

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Filesystem: NTFS
- Fixture / cache (warm): `<fixture-100k>` (100,000 files, 100
  directories x 1,000)
- Privilege: standard user
- dskr: parent `perf/output-path-prealloc` (`71ad320`) baseline vs
  integrated `perf/output-row-buffer` (`c6b7670`)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <fixture-100k> --no-tui --format <report|flat> --color
    <never|always> --top <0|10> --output NUL` (7 interleaved runs for
    `--top 0`)
  - output comparisons for report / flat with color never and always
- Result:
  - `report --top 0`: median `72.22 -> 59.04 ms` (`18.3%` faster);
    `--top 10` `20.39 -> 20.14 ms` (`1.2%`).
  - `flat --top 0`: `69.83 -> 56.34 ms` (`19.3%` faster); `--top 10`
    `19.92 -> 19.57 ms` (`1.8%`).
  - Output equivalence: flat output byte-identical for both color modes;
    report output differed only in generated-timestamp / scan-elapsed header
    lines.
  - Tests passed both without and with `probe` (lib `422`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests). Clippy (both feature sets), fmt, and Linux / macOS
    target checks passed.
- Details:
  - Report directory/file lists and flat rows now format each line into a
    reusable `String` buffer, using `SizeFormat::push_to`,
    `push_human_count`, and `push_sanitized_display` instead of allocating
    temporary Strings for size, count, sanitized path, and ANSI wrapping.
  - One `write_all` per row replaces multiple formatted writes while
    preserving spacing, right alignment, path suffix rules, and ANSI color
    placement.
- Not run:
  - Cold-cache measurements, Markdown / HTML row buffering, SMB / exFAT /
    FAT32, or macOS runtime benchmarks.
- Limitations:
  - Improvement applies to report and flat text row rendering; tree,
    Markdown, HTML, JSON, and CSV output paths are unchanged. Measurements
    are single-host warm cache including process startup.
- Logs: not committed (`%TEMP%` benchmark and comparison outputs)

## 2026-12-21 - Preallocate display paths for list outputs

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Filesystem: NTFS
- Fixture / cache (warm): `<fixture-100k>` (100,000 files, 100
  directories x 1,000)
- Privilege: standard user
- dskr: parent `perf/tree-size-format` (`5d28a10`) baseline vs integrated
  `perf/output-path-prealloc` (`72801ed`)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <fixture-100k> --no-tui --format <report|flat> --top 0 ...`
    and Markdown / HTML `--depth 0 --top 0` (7 interleaved runs each)
  - output comparisons for report, flat, Markdown, and HTML
- Result:
  - `report --top 0`: median `79.35 -> 72.68 ms` (`8.4%` faster).
  - `flat --top 0`: `76.82 -> 70.33 ms` (`8.5%` faster).
  - Markdown `--depth 0 --top 0`: `87.78 -> 81.09 ms` (`7.6%` faster).
  - HTML `--depth 0 --top 0`: `81.61 -> 73.13 ms` (`10.4%` faster).
  - Output equivalence: flat output byte-identical; report and Markdown
    differed only in generated-timestamp lines; HTML differed only in
    timestamp / scan-metadata line.
  - Tests passed both without and with `probe` (lib `422`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests). Clippy (both feature sets), fmt, and Linux / macOS
    target checks passed.
- Details:
  - `display_path` previously started from an empty `String` and appended the
    root then each path component, causing per-path growth/reallocation for
    long roots.
  - It now computes the required capacity from the trimmed root and
    component lengths up front, writes the root once, and preserves the
    exact same separators and output text.
- Not run:
  - Cold-cache measurements, SMB / exFAT / FAT32, or macOS runtime
    benchmarks.
- Limitations:
  - Improvement applies to list outputs that build full display paths
    (report, flat, Markdown, HTML); JSON / CSV tree traversal does not use
    this path builder. Values are single-host warm cache including process
    startup.
- Logs: not committed (`%TEMP%` benchmark and comparison outputs)

## 2026-12-21 - Avoid size-format allocations in tree rows

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Filesystem: NTFS
- Fixture / cache (warm): `<fixture-100k>` (100,000 files, 100
  directories x 1,000)
- Privilege: standard user
- dskr: parent `perf/tree-render-name` (`2e5451f`) baseline vs integrated
  `perf/tree-size-format` (`ea880d8`)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <fixture-100k> --no-tui --format <tree|markdown|html> --color
    never --depth 2 --top 0 --output NUL` (7 interleaved runs)
  - output comparisons for tree, Markdown, and HTML
- Result:
  - `tree --depth 2 --top 0`: median `43.76 -> 35.84 ms` (`18.1%` faster).
  - Markdown `--depth 2 --top 0`: `120.45 -> 112.35 ms` (`6.7%` faster).
  - HTML `--depth 2 --top 0`: `114.16 -> 105.62 ms` (`7.5%` faster).
  - Output equivalence: tree byte-identical; Markdown and HTML each
    differed only in the generated-timestamp line.
  - Tests passed both without and with `probe` (lib `422`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests). Clippy (both feature sets), fmt, and Linux / macOS
    target checks passed.
- Details:
  - Added `SizeFormat::push_to` to append the same human-readable size
    representation directly into an existing `String`; added a reusable
    per-directory size buffer in tree rendering and width-padded it manually
    to preserve the `{:>10}` alignment.
  - Replaced `human_count`'s temporary string allocation with a stack-digit
    helper shared by both APIs. Added `push_to_matches_format` covering
    auto / fixed unit systems and boundary values.
- Not run:
  - Cold-cache measurements, `--color always` benchmarks, SMB / exFAT /
    FAT32, or macOS runtime benchmarks.
- Limitations:
  - Improvement applies to tree rendering with depth > 0 and embedded tree
    output in Markdown / HTML; flat lists and other formats retain their
    existing size formatting path. Values are single-host warm cache
    including process startup.
- Logs: not committed (`%TEMP%` benchmark and comparison outputs)

## 2026-12-21 - Write sanitized tree display names directly

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Filesystem: NTFS
- Fixture / cache (warm): `<fixture-100k>` (100,000 files, 100
  directories x 1,000)
- Privilege: standard user
- dskr: parent `perf/tree-render-fastpath` (`1303543`) baseline vs
  integrated `perf/tree-render-name` (`c99f0aa`)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <fixture-100k> --no-tui --format <tree|markdown|html> --color
    never --depth 2 --top 0 --output NUL` (7 interleaved runs)
  - byte / line comparisons of tree, Markdown, and HTML outputs
- Result:
  - `tree --depth 2 --top 0`: median `47.26 -> 44.01 ms` (`6.9%` faster).
  - Markdown `--depth 2 --top 0`: `124.14 -> 120.29 ms` (`3.1%` faster).
  - HTML `--depth 2 --top 0`: `116.87 -> 113.31 ms` (`3.0%` faster).
  - Output equivalence: tree byte-identical; Markdown differed only in its
    generated-timestamp line; HTML differed only in timestamp and free-space
    metadata lines.
  - Tests passed both without and with `probe` (lib `421`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests). Clippy (both feature sets), fmt, and Linux / macOS
    target checks passed.
- Details:
  - Added `format::push_sanitized_display` and reused it from
    `sanitize_display`; tree rendering now writes sanitized names directly
    into the output `String` instead of allocating a `String` through
    `to_string_lossy` + `sanitize` per row. ANSI wrapping and suffixes are
    emitted in the same order, preserving colored and non-colored output.
- Not run:
  - Cold-cache measurements, `--color always` benchmarks, SMB / exFAT /
    FAT32, or macOS runtime benchmarks.
- Limitations:
  - Improvement applies to tree rendering with depth > 0 and embedded tree
    output in Markdown / HTML; flat/CSV/JSON and depth-0 tree paths are
    unchanged. Measurements are single-host warm cache including process
    startup.
- Logs: not committed (`%TEMP%` benchmark and comparison outputs)

## 2026-12-21 - Streamline tree rendering allocations

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Filesystem: NTFS
- Fixture / cache (warm): `<fixture-100k>` (100,000 files, 100
  directories x 1,000)
- Privilege: standard user
- dskr: parent `perf/output-node-name-lookup` (`d1ff7c9`) baseline vs
  integrated `perf/tree-render-fastpath` (`5a40063`)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <fixture-100k> --no-tui --format tree --color never --depth 2
    --top 0 --output NUL` (7 interleaved runs)
  - the same for `--format markdown` and `--format html`
  - byte comparisons of tree / Markdown / HTML outputs on the fixture
- Result:
  - `tree --depth 2 --top 0` median `83.30 -> 47.02 ms` (`43.5%` faster).
  - Markdown `--depth 2 --top 0` median `159.11 -> 124.57 ms` (`21.7%`
    faster); HTML `151.99 -> 116.30 ms` (`23.5%` faster).
  - `tree --depth 0` was neutral (`19.65 -> 19.62 ms`).
  - Output equivalence: tree output byte-identical; Markdown and HTML
    differed only in their generated-timestamp lines.
  - Tests passed both without and with `probe` (lib `421`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests). Clippy (both feature sets), fmt, and Linux / macOS
    target checks passed.
- Details:
  - `render_children` previously allocated a child-prefix `String` for every
    entry (including files and leaves), built an `extra` `String` per row,
    and formatted each line into a temporary `String` before appending.
  - Prefix allocation now happens only when recursively rendering a
    directory below the depth limit; directory extras and line output are
    written directly into the output `String` via `std::fmt::Write`,
    preserving the exact formatting.
- Not run:
  - Cold-cache measurements, `--color always`, SMB / exFAT / FAT32, or
    macOS runtime benchmarks.
- Limitations:
  - Gains apply to tree rendering with depth > 0 and to Markdown / HTML
    outputs that embed the tree; flat list and default depth-0 tree output
    are unchanged. Measurements are single-host warm cache including
    process startup.
- Logs: not committed (`%TEMP%` benchmark and comparison outputs)

## 2026-12-21 - Avoid duplicate node lookup during CSV traversal

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Filesystem: NTFS
- Fixtures / cache (warm):
  - 1,000,000 empty files (1,000 directories x 1,000)
  - 100,000 one-byte files (100 directories x 1,000)
- Privilege: standard user
- dskr: parent `perf/output-name-fastpath` (`d269b97`) baseline vs
  integrated `perf/output-node-name-lookup` (`ce2e95d`)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <fixture> --no-tui --format csv --color never --output NUL`
    (51 interleaved runs on 1M; 31 on 100k one-byte)
  - CSV byte-for-byte comparison on the 100k one-byte fixture
- Result:
  - 1M CSV median `93.12 -> 88.22 ms` (`5.3%` faster); 100k one-byte
    median `26.10 -> 25.66 ms` (`1.7%` faster).
  - 100k one-byte CSV output was byte-identical.
  - Tests passed both without and with `probe` (lib `421`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests). Clippy (both feature sets), fmt, and Linux / macOS
    target checks passed.
- Details:
  - Added `Tree::node_and_name`, which reads the node once from the chunked
    `NodeStore` and returns both the node and its arena name.
  - CSV traversal now uses that pair and passes the already-fetched `Node`
    to `append_csv_row`, removing duplicate `NodeStore` indexing for each
    emitted file and directory. JSON / other output paths are unchanged.
- Not run:
  - Cold-cache measurements, SMB / exFAT / FAT32, or macOS runtime
    benchmarks.
- Limitations:
  - Improvement is specific to CSV output on Windows in these measurements;
    WSL2 showed a neutral result. Values are single-host warm cache including
    process startup.
- Logs: not committed (`%TEMP%` benchmark and comparison outputs)

## 2026-12-21 - Fast-path JSON / CSV name handling without lossy conversion

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Filesystem: NTFS
- Fixtures / cache (warm):
  - 1,000,000 empty files (1,000 directories x 1,000)
  - 100,000 one-byte files (100 directories x 1,000)
  - temporary mixed fixture with ASCII, comma, and Unicode path components
- Privilege: standard user
- dskr: parent `perf/output-traversal-slices` (`cb55c12`) baseline vs
  integrated `perf/output-name-fastpath` (`1f11eb4`)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <fixture> --no-tui --format json --color never --output NUL`
    and `--format csv` (31 interleaved runs on 1M; 31 on 100k one-byte)
  - JSON / CSV comparisons on the mixed fixture and 100k one-byte fixture
- Result:
  - 1M JSON median `93.97 -> 87.55 ms` (`6.8%` faster); CSV
    `100.53 -> 93.01 ms` (`7.5%` faster; average `7.1%` faster).
  - 100k one-byte JSON median `26.97 -> 26.09 ms` (`3.3%` faster); CSV
    `27.21 -> 26.49 ms` (`2.6%` faster).
  - Output equivalence: mixed Unicode / comma fixture and 100k one-byte
    fixture produced byte-identical CSV and semantically equal JSON after
    normalizing generated/elapsed/free-space fields; existing JSON/CSV
    escaping tests passed.
  - Tests passed both without and with `probe` (lib `421`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests). Clippy (both feature sets), fmt, and Linux / macOS
    target checks passed.
- Details:
  - JSON file fast path now checks `OsStr::as_encoded_bytes()` directly with
    the printable-ASCII predicate instead of calling `to_str()` first and
    then scanning the UTF-8 string again. The fallback path still uses the
    existing lossy JSON escaping.
  - CSV traversal likewise checks raw name bytes before `to_string_lossy`;
    safe ASCII names are pushed directly into the reusable path buffer,
    while everything else keeps the lossy/escaped path.
- Not run:
  - Cold-cache measurements, SMB / exFAT / FAT32, or macOS runtime
    benchmarks.
- Limitations:
  - Improvement is limited to JSON / CSV output traversal and is larger on
    large trees; measurements are single-host warm cache including process
    startup.
- Logs: not committed (`%TEMP%` benchmark and comparison outputs)

## 2026-12-21 - Cache child slices during JSON / CSV traversal

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Filesystem: NTFS
- Fixtures / cache (warm):
  - 1,000,000 empty files (1,000 directories x 1,000)
  - 100,000 one-byte files (100 directories x 1,000)
  - 100,000 empty files
- Privilege: standard user
- dskr: parent `perf/windows-hardlink-sort-fastpath` (`08b08ff`) baseline
  vs integrated `perf/output-traversal-slices` (`162b3cb`)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <fixture> --no-tui --format json --color never --output NUL`
    and `--format csv` (interleaved; 21 runs on 1M, 31 runs on 100k)
  - JSON / CSV output comparisons on the 100k one-byte fixture
- Result:
  - 1M JSON median `106.64 -> 95.10 ms` (`10.8%` faster); CSV median
    `109.97 -> 99.27 ms` (`9.7%` faster).
  - 100k one-byte JSON median `27.14 -> 25.79 ms` (`5.0%` faster); CSV
    `27.74 -> 26.57 ms` (`4.2%` faster).
  - 100k empty JSON median `23.30 -> 22.03 ms` (`5.5%` faster); CSV
    `23.96 -> 22.69 ms` (`5.3%` faster).
  - Output equivalence: 100k one-byte CSV byte-identical; JSON semantically
    equal after normalizing `generated_at`, `stats.elapsed_ms`, and
    `volume.available_bytes`.
  - Tests passed both without and with `probe` (lib `421`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests). Clippy (both feature sets), fmt, and Linux / macOS
    target checks passed.
- Details:
  - JSON and CSV preorder traversal previously stored only the current node
    index and called `Tree::children` (a `HashMap` lookup) for every child
    visited, including files.
  - Stack frames now hold the parent's `&[u32]` child slice directly:
    JSON stores `(children, next)`, CSV stores
    `(children, next, saved_path_len, saved_safe)`. This removes one HashMap
    lookup per emitted child while preserving preorder, separators, and CSV
    path restoration.
- Not run:
  - Cold-cache measurements, `tree` / `report` / `markdown` / `html` output
    benchmarks, SMB / exFAT / FAT32, or macOS runtime benchmarks.
- Limitations:
  - Improvement is limited to headless JSON / CSV output traversal; scan and
    other output formats are unchanged. Values are single-host warm-cache
    measurements including process startup.
- Logs: not committed (`%TEMP%` benchmark and comparison outputs)

## 2026-12-21 - Fast-path single-volume Windows hardlink candidate sorting

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS and local ReFS volumes
- Filesystem: NTFS, ReFS
- Fixtures / cache (warm):
  - NTFS: 100,000 one-byte files (100 directories x 1,000)
  - NTFS: 1,000,000 empty files (1,000 directories x 1,000; no hardlink
    candidates)
  - local ReFS: temporary 20,000 one-byte files (50 directories x 400)
- Privilege: standard user
- dskr: parent `perf/probe-phase-metrics-expanded` (`df8a124`) baseline vs
  stacked branch `perf/windows-hardlink-sort-fastpath` (`a6450fd`)
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `dskr <fixture> --no-tui --format tree --depth 0` (interleaved;
    201 runs for NTFS 100k nonzero, 31 for NTFS 1M empty, 51 for ReFS 20k)
  - `tree --depth 2`, `csv`, and `json` output comparisons on NTFS 100k
    nonzero; `tree --depth 2` comparison on ReFS 20k
- Result:
  - NTFS 100k one-byte tree median `22.24 -> 21.82 ms` (`1.9%` faster;
    average `22.49 -> 21.98 ms`, `2.3%` faster; p25 `22.05 -> 21.55 ms`,
    p75 `22.62 -> 22.16 ms`).
  - NTFS 1M empty-file tree median `61.51 -> 61.39 ms` (neutral; no
    hardlink candidates collected).
  - ReFS 20k one-byte tree median `14.64 -> 14.65 ms` (neutral on this
    fixture).
  - Output equivalence: NTFS 100k `tree` and `csv` byte-identical; JSON
    semantically equal after normalizing `generated_at`, `stats.elapsed_ms`,
    and `volume.available_bytes`. ReFS 20k `tree` byte-identical.
  - Tests passed both without and with `probe` (lib `421`, bin `6`,
    `cli_output` `31`, `windows_fs` `30`, `scan` `18`, and all other
    integration tests), including the new single/multi-volume candidate
    sorting test. Clippy (both feature sets), fmt, and Linux / macOS target
    checks passed.
- Details:
  - Windows hardlink candidates previously always sorted by
    `(volume, file_id)`. `hardlink_groups_from_candidates` now detects a
    uniform volume once and sorts by `file_id` only; the mixed-volume path
    keeps the original ordering. The 128-bit ReFS candidate path uses the
    same single-volume shortcut on `(file_id_hi, file_id_lo)`.
  - Added a Windows unit test covering single-volume and multi-volume
    grouping for both 64-bit and 128-bit candidate types.
- Not run:
  - 1,000,000-file nonzero fixture, hardlink-heavy fixture, cold-cache
    measurements, network / exFAT / FAT32 benchmarks, or Linux / macOS
    runtime benchmarks (Windows-only sort path; target compilation checked).
- Limitations:
  - Gain is localized to Windows scans with many nonzero files requiring
    hardlink candidate sorting; empty-file scans are unchanged. Measurements
    are from one host with warm cache and include process startup.
- Logs: not committed (`%TEMP%` benchmark and comparison outputs)

## 2026-12-21 - Integrate probe directory / metadata / finalize timings

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS and local ReFS volumes
- Filesystem: NTFS, ReFS
- Fixtures / cache (warm):
  - NTFS fixture: 100,000 empty files (`<fixture-100k>`)
  - ReFS fixture: temporary 100 directories x 100 empty files under
    `<refs-fixture>` (4096-byte cluster)
- Privilege: standard user
- dskr: parent `perf/linux-scan-expanded` (`d8c9528`) baseline vs integrated
  `perf/probe-phase-metrics-expanded` (`0bde0bc`), built with
  `--features probe`
- Commands:
  - `cargo test --release --locked`
  - `cargo test --release --locked --features probe`
  - `cargo clippy --all-targets --locked -- -D warnings`
  - `cargo clippy --all-targets --locked --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
    (with and without `probe`)
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
    (with and without `probe`)
  - `cargo build --release --locked --features probe`
  - `DSKR_PROBE=1 dskr <fixture> --no-tui --format report`
  - `DSKR_PROBE=1 dskr <refs-fixture> --shared-blocks --no-tui --format report`
- Result:
  - PASS: host tests passed both without and with `probe` (lib `420`,
    bin `6`, `cli_output` `31`, `config_cli` `9`, `network_probe` `2`,
    `windows_fs` `30`, `scan` `18`, and all other integration tests).
  - Both clippy configurations, `fmt --check`, and Linux / macOS target
    checks passed with both feature sets.
  - New additive probe fields were reported: `dir_open={count, us, max_us}`,
    `readdir={calls, us}`, `meta_us`, and `finalize_us`; existing probe
    fields remained present.
  - NTFS 100k normal scan summary: `wall=8ms nodes=100101`,
    `dir_open={count=101, us=22518, max_us=497}`,
    `readdir={calls=100201, us=18329}`, `meta_us=0`, `finalize_us=14`,
    `aggregate_us=1`. Native fast-path file candidates skip per-file
    metadata, so `meta_us` is 0 on this path.
  - ReFS 10k normal scan summary: `wall=2ms nodes=10101`,
    `dir_open={count=101, us=9272, max_us=344}`,
    `readdir={calls=10201, us=1704}`, `meta_us=0`, `finalize_us=6`,
    `aggregate_us=0`.
  - ReFS 10k `--shared-blocks` summary: `wall=42ms nodes=10101`,
    `dir_open={count=101, us=9608, max_us=364}`,
    `readdir={calls=10201, us=2390}`, `meta_us=438792`,
    `finalize_us=70`, `aggregate_us=0` (`meta=10000`).
  - Successful directory opens only are counted; per-worker counters are
    accumulated in thread-local cells and flushed at worker exit.
- Details:
  - Integrated the probe phase timings on top of the current scan stack:
    wrapped `DirReader` open, each `readdir` call, entry metadata and
    `file_size_info` paths, and post-scan hardlink / shared-block
    finalization; added `probe::flush_worker()` at worker exit.
  - Preserved current behavior in conflict resolution: lazy child paths on
    Unix, `metadata_path` handling, `PendingProgress` + worker-local
    hardlink buffers in `add_file`, and Windows `file_size_info_with_open`.
- Not run:
  - Cold-cache or probe-overhead comparison against a non-probe build;
    network / SMB, exFAT, FAT32 probe runs; native macOS runtime tests.
- Limitations:
  - Probe builds intentionally add timer and atomic/thread-local overhead;
    timings are only enabled in `--features probe` with `DSKR_PROBE=1`.
  - `us` values are summed across worker threads and can exceed wall time.
    Measurements are from one host with warm cache and are
    environment-dependent.
- Logs: not committed (`%TEMP%` benchmark/test outputs)

## 2026-12-20 - Linux scan stack integration host regression checks

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory
- Privilege: standard user
- dskr: branch `perf/linux-scan-expanded` (`c634fc8`)
- Commands:
  - `cargo test --release --locked`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo clippy --all-targets --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets --target x86_64-unknown-linux-gnu`
  - `cargo check --locked --all-targets --target x86_64-apple-darwin`
- Result:
  - Host tests passed: lib `420`, bin `6`, `cli_output` `31`,
    `config_cli` `9`, `network_probe` `2`, `windows_fs` `30`, `scan` `18`,
    and all other integration tests.
  - Both clippy configurations (with and without `probe`), `fmt --check`,
    Linux target check, and macOS target check passed.
  - Linux runtime tests and glibc/musl benchmarks were executed separately
    under WSL2 (`wsl.md`).
- Not run:
  - Windows performance re-benchmark, dedicated local ReFS volume targeted
    re-run, or Windows runtime checks beyond the host test suite for this
    Linux-only stack.
- Limitations:
  - The integrated changes are gated to Unix/Linux paths; Windows host checks
    confirm compilation, tests, and no regression in the Windows suite but do
    not measure Windows performance.

## 2026-12-20 - Integrate Windows ReFS shared-block optimizations

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS and local ReFS volumes
- Fixtures / cache (warm):
  - local ReFS: temporary 5,000 x 64-byte files for a sanity benchmark;
    `windows_fs` suite under `<refs-test-root>` (4096-byte cluster,
    including block-clone / shared-block tests)
- Privilege: standard user
- dskr: branch `perf/windows-native-dir-expanded` (`9fc94bc`) baseline vs
  integrated branch `perf/windows-shared-blocks-expanded` (`f4f9881`)
- Commands:
  - `cargo test --release --locked`
  - `DSKR_TEST_ROOT=<refs-test-root> DSKR_TEST_FS=ReFS
    cargo test --release --locked --test windows_fs -- --test-threads=1`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo clippy --all-targets --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --target x86_64-unknown-linux-gnu`
  - `dskr <refs-fixture> --no-tui --format json --shared-blocks --color
    never --output NUL` (9 interleaved runs)
- Result:
  - All Rust tests passed: lib `420`, bin `6`, `scan` `18`, `windows_fs`
    `30`, and all other integration tests.
  - Local ReFS full `windows_fs` suite: `30 passed; 0 failed`, including
    block-clone accounting, shared-block hardlink counting, ReFS native
    directory enumeration, CLI `shared-once` exactness, and identity
    deletion.
  - ReFS `--shared-blocks` JSON sanity run against the pre-ReFS-integration
    output stack (`c285a47`) showed median `113.4 ms` -> `111.6 ms`
    (about 1.6% faster; combined effect with the native-directory work).
  - `clippy` (with and without probe), `fmt --check`, and Linux target
    `cargo check` passed.
- Details:
  - Applied the verified Windows shared-block optimizations: reuse the
    extent query buffer, cache `BY_HANDLE_FILE_INFORMATION` for snapshots,
    cache Windows drive filesystem kind, reuse the metadata handle for
    shared-block extent collection, and snapshot-check ReFS files with
    `FileBasicInfo`.
  - Reconciled with the current scan stack: kept `Box<PendingShared>` for
    ordinary batches, preserved ReFS 128-bit FileId handling, and reused
    the open metadata handle without closing it twice.
- Not run:
  - Isolated timed comparison against immediate parent `9fc94bc`,
    exFAT / FAT32 / SMB shared-block benchmarks, other ReFS cluster sizes,
    or cold-cache / Linux / macOS runtime tests.
- Limitations:
  - `--shared-blocks` remains experimental and opt-in; measurements are
    from one local ReFS volume with warm cache. Raw binaries and temporary
    fixtures are outside the repository and not committed.

## 2026-12-20 - Expand native directory enumeration to ReFS / exFAT / FAT32

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS and local ReFS volumes
- Fixtures / cache (warm):
  - NTFS: 1,000,000 empty files, 100,000 empty files, 100,000 one-byte
    files, 1,000 empty directories, and mixed fixture
  - local ReFS: temporary files and directories created under
    `<refs-test-root>` (4096-byte cluster)
- Privilege: standard user
- dskr: baseline branch `perf/output-stack` (`c285a47`) vs integrated branch
  `perf/windows-native-dir-expanded` (`ffb9638`)
- Commands:
  - `cargo test --release --locked`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo clippy --all-targets --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --target x86_64-unknown-linux-gnu`
  - `dskr <fixture> --no-tui --format tree --depth 0` (interleaved;
    51 runs for 100,000 one-byte files, 21 for the others)
  - `dskr <fixture> --no-tui --format json --color never --output NUL`
    (11 interleaved runs on 1,000,000 files)
  - `$env:DSKR_TEST_ROOT='<refs-test-root>'; $env:DSKR_TEST_FS='ReFS';
    cargo test --release --locked --test windows_fs <test> -- --nocapture
    --test-threads=1` for `refs_native_scan_reports_cluster_rounded_allocation_and_hardlinks`,
    `non_ntfs_native_scan_reports_cluster_rounded_allocation`, and
    `scanned_identity_delete_on_test_volume`
  - rich mixed-fixture output comparisons for `tree`, `csv`, and `json`
- Result:
  - Full Rust tests passed: lib `420`, bin `6`, `scan` `18`, `windows_fs`
    `30`, and all other integration tests.
  - Local ReFS targeted tests: 3 passed; native enumeration reported
    cluster-rounded allocation, 128-bit FileIds, hardlink deduplication, and
    scan-collected identity deletion for files/directories.
  - NTFS tree comparisons vs baseline were neutral within noise:
    1,000,000 files median `60.7` vs `61.5 ms`; 100,000 files `18.5` vs
    `18.6 ms`; 100,000 one-byte files `22.0` vs `22.2 ms` (51-run median,
    average `22.10` vs `22.29 ms`); 1,000 directories `24.2` vs `24.3 ms`.
  - 1,000,000-file JSON median `105.4` vs `105.2 ms` (neutral).
  - Mixed-fixture `tree`, `csv`, and JSON matched baseline byte-for-byte /
    semantically (JSON excluding generation time, elapsed time, and free
    space).
- Details:
  - Native `FILE_ID_BOTH_DIR_INFO` enumeration now supports local ReFS,
    exFAT, and FAT32 in addition to NTFS, while unsupported or remote
    filesystems still fall back to `std::fs::read_dir`.
  - ReFS uses `FILE_ID_EXTD_DIR_INFO` and reports the enumerated allocation
    size plus 128-bit FileIds; NTFS keeps its logical-size behavior.
  - Directory delete IDs are collected from the enumerated native FileId
    (64-bit, or 128-bit on ReFS) instead of re-opening metadata; ReFS
    directory enumeration uses the extended-info cache.
  - Hardlink candidates keep the existing 16-byte 64-bit path for NTFS /
    exFAT / FAT32 and common ReFS IDs; a separate 32-byte candidate path
    handles 128-bit IDs, and pending Windows hardlink keys remain compact
    (24 bytes).
- Not run:
  - exFAT / FAT32 runtime tests in this run (previous branch verification
    covered them), cold-cache or network benchmarks, Linux/macOS runtime
    (Linux target compilation checked only).
- Limitations:
  - The native-directory expansion trades a small NTFS bookkeeping cost
    (128-bit/64-bit FileId source and allocation selection) for ReFS support;
    hardlink candidate storage can be larger for ReFS 128-bit IDs. Raw
    binaries and measurements are under `%TEMP%\dskr-perf` and are not
    committed.

## 2026-12-20 - Integrate buffered and top-list output optimizations

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Fixtures / cache (warm):
  - 1,000,000 empty files (1,000 directories x 1,000)
  - 100,000 empty files and 100,000 one-byte files (100 directories x 1,000)
  - mixed fixture (nested directories, hidden/system entries, hardlinks,
    junction, long/Unicode names, zero and nonzero files)
- Privilege: standard user
- dskr: baseline branch `perf/node-drop-own-alloc` (`bdf30fd`, scan stack)
  vs integrated branch `perf/output-stack` (`be43669`)
- Commands:
  - `cargo test --release --locked`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo clippy --all-targets --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --target x86_64-unknown-linux-gnu`
  - `dskr <fixture> --no-tui --format <fmt> --color never --output <temp>`
    (interleaved baseline/new binaries; 15 runs for JSON/CSV, 11 for
    report/tree at `--depth 0` on the 1,000,000-file fixture)
  - output comparisons for `tree`, `csv`, `flat`, `json`, and `report` on
    the 100,000-file, 100,000-one-byte, and mixed fixtures
- Result:
  - 1,000,000 files, JSON median: baseline `200.6 ms` (average `201.18 ms`)
    vs `105.8 ms` (average `110.19 ms`), about 47% faster by median and 45%
    by average.
  - CSV median: baseline `474.8 ms` (average `475.36 ms`) vs `109.6 ms`
    (average `109.73 ms`), about 77% faster.
  - Report median: baseline `307.7 ms` (average `307.05 ms`) vs `73.3 ms`
    (average `73.05 ms`), about 76% faster.
  - Tree `--depth 0` median: `60.7 ms` vs `61.1 ms` (average `61.18 ms` vs
    `61.22 ms`, neutral / noise).
  - Output equivalence on all three fixtures: `tree`, `csv`, and `flat`
    matched byte-for-byte; JSON matched after normalizing `generated_at`,
    `elapsed_ms`, and `available_bytes`; report matched ignoring its
    generation timestamp line.
  - Rust tests passed: lib `419`, bin `6`, and all integration tests
    (including `scan` `18` and `windows_fs` `28`); clippy with and without
    probe, fmt, and Linux target check passed.
- Details:
  - Applied the existing verified output commit stack onto the scan stack:
    top-N path/tree traversal improvements, bounded flat top-N selection,
    buffered JSON/CSV writers, ASCII escape fast paths, larger output chunks
    and stdout buffers, CSV-safe path tracking, precomputed CSV row tails,
    CSV/JSON ordinary-file fast paths, and cached JSON mtime formatting.
  - Reconciled conflicts with the scan stack's `u32` node counts by
    converting counts to `u64` at the output boundaries (`output/mod.rs` and
    `report.rs`); no output schema or bytes changed.
- Not run:
  - Cold-cache, piped-stdout throughput, non-NTFS/network, escaped-name-heavy
    output, or Linux/macOS runtime benchmarks (only Linux target compilation
    was checked).
- Limitations:
  - Output gains are for local warm-cache headless JSON/CSV/report on
    shallow fixtures; tree `--depth 0` scan time is unchanged. Raw binaries
    and measurements are under `%TEMP%\dskr-perf` and are not committed.

## 2026-12-20 - Fold Node own_alloc into total_alloc

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Fixtures / cache (warm):
  - 1,000,000 empty files (1,000 directories x 1,000)
  - 100,000 empty files (100 directories x 1,000)
  - 100,000 one-byte files (100 directories x 1,000)
  - 1,000 empty directories directly under the scan root
- Privilege: standard user
- dskr: branch `perf/windows-hardlink-candidates-compact` (`9ea0d4a`)
  baseline vs stacked branch `perf/node-drop-own-alloc` (`3c7d3e8`)
- Commands:
  - `cargo test --release --locked`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo clippy --all-targets --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --target x86_64-unknown-linux-gnu`
  - `cargo build --release --locked`
  - `dskr <fixture> --no-tui --format tree --depth 0` (two rounds of 31
    interleaved runs for the 1,000,000-file fixture, 21 for the others;
    baseline/new binaries built from the same host)
  - `tree`, `csv`, `flat`, and `json` output comparisons on the
    100,000-one-byte and mixed fixture (JSON compared after normalizing
    timestamp, elapsed time, and free-space values)
- Result:
  - 1,000,000-file fixture, round 1: baseline median `63.2 ms`
    (average `65.58 ms`) vs `61.5 ms` (average `64.79 ms`), about 2.7%
    faster by median and 1.2% by average.
  - Round 2: baseline median `61.8 ms` (average `63.47 ms`) vs `61 ms`
    (average `61.26 ms`), about 1.3% faster by median and 3.5% by average.
  - 100,000 empty-file fixture: median `19.0 ms` vs `18.9 ms`
    (averages `19.01 ms` vs `19.19 ms`, neutral within run noise).
  - 100,000 one-byte fixture: median `22.2 ms` on both (averages
    `22.65 ms` vs `22.30 ms`, neutral / slightly faster).
  - 1,000-directory fixture: median `24.3 ms` on both (averages
    `24.28 ms` vs `24.29 ms`, unchanged).
  - `tree --depth 0` output matched byte-for-byte on all four fixtures.
    `tree`, `csv`, and `flat` matched byte-for-byte and normalized JSON
    matched semantically on the 100,000-one-byte and mixed fixtures.
  - Rust tests passed: lib `415`, bin `6`, and all integration tests
    (including `scan` `18` and `windows_fs` `28`); clippy with and without
    probe, fmt, and Linux target check passed.
- Details:
  - `Node` carried both `own_alloc` and `total_alloc`. Files and `Other`
    leaves have no children, so their post-scan `total_alloc` is already
    their own allocation; `Dir` and `Blocked` always had own allocation 0
    and no code read it.
  - Removed the duplicate field and updated hardlink representative
    selection, deletion transfer, shared-record capture, and output tests
    to use `total_alloc`. `set_file_alloc` and `add_alloc` no longer keep
    two allocation fields in sync.
  - `Node` shrank from 64 to 56 bytes (about 12.5%), reducing each
    32,768-node chunk from 2.0 MiB to 1.75 MiB. The layout regression
    bound was tightened from 64 to 56 bytes.
- Not run:
  - Cold-cache, 1,000,000-file nonzero, shared-blocks runtime,
    ReFS/exFAT/FAT32/network, or Linux/macOS runtime benchmarks (only
    Linux target compilation was checked).
- Limitations:
  - The public `Node::own_alloc` field was removed; callers outside the
    crate that need a file node's own allocation should use
    `total_alloc`. The measured gain is small and noisy (about 1-2 ms on
    the 1,000,000-file fixture). Raw binaries and measurements are under
    `%TEMP%\dskr-perf` and are not committed.

## 2026-12-20 - Compact Windows hardlink candidates for sorting

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Fixtures / cache (warm):
  - 100,000 one-byte files (100 directories x 1,000)
  - 1,000,000 empty files (1,000 directories x 1,000; no hardlink
    candidates)
- Privilege: standard user
- dskr: branch `perf/node-u32-counts` (`fe2f8da`) baseline vs stacked branch
  `perf/windows-hardlink-candidates-compact` (`6628466`)
- Commands:
  - `cargo test --release --locked`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo clippy --all-targets --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --target x86_64-unknown-linux-gnu`
  - `dskr <fixture> --no-tui --format tree --depth 0` (31 interleaved runs
    for the 100,000-file nonzero fixture, 21 for the empty fixture;
    baseline/new binaries built from the same host)
  - `tree` and `csv` output comparisons on the 100,000-file nonzero fixture
- Result:
  - 100,000-file one-byte fixture median: baseline `23 ms`
    (average `23.42 ms`, `22-32 ms`) vs `22 ms` (average `22.13 ms`,
    `21-26 ms`), about 4.3% faster by median and 5.5% by average.
  - 1,000,000-file empty fixture (no hardlink candidates): median `61 ms`
    on both; averages differed by about 0.5 ms of run noise.
  - `tree --depth 0` and `csv` outputs on the 100,000-file nonzero fixture
    matched byte-for-byte (SHA-256 identical).
  - Rust tests passed: lib `415`, bin `6`, and all integration tests
    (including `scan` `18` and the Windows hardlink engine test); clippy with
    and without probe, fmt, and Linux target check passed.
- Details:
  - For every nonzero file on Windows local NTFS, the scan collects a
    hardlink candidate `(volume, file id, node)` and sorts them after the
    walk to group duplicates.
  - Replaced the 24-byte `((u64, u64), u32)` tuple with a 16-byte
    `HardlinkCandidate { file_id: u64, volume: u32, node: u32 }`. The
    Windows volume serial comes from the API's `u32`
    `dwVolumeSerialNumber`; a debug assertion guards the conversion.
  - Local per-batch link lists and the shared candidate vector now use the
    compact candidate type directly, avoiding an extra tuple mapping during
    append. Added a layout regression assertion (`<= 16` bytes).
- Not run:
  - Cold-cache, 1,000,000-file nonzero, shared-blocks runtime,
    ReFS/exFAT/FAT32/network, or Linux/macOS runtime benchmarks (only Linux
    target compilation was checked).
- Limitations:
  - The optimization helps scans with many nonzero files where hardlink
    grouping runs; empty-file scans are unchanged. `volume` is stored as
    `u32` based on the current Win32 volume serial API. Raw binaries and
    measurements are under `%TEMP%\dskr-perf` and are not committed.

## 2026-12-20 - Store tree node counts as u32

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Fixtures / cache (warm):
  - 1,000,000 empty files (1,000 directories x 1,000)
  - 100,000 empty files (100 directories x 1,000)
- Privilege: standard user
- dskr: branch `perf/node-drop-own-logical` (`176c121`) baseline vs stacked
  branch `perf/node-u32-counts` (`fe28d23`)
- Commands:
  - `cargo test --release --locked`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo clippy --all-targets --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --target x86_64-unknown-linux-gnu`
  - `dskr <fixture> --no-tui --format tree --depth 0` (two rounds of 31
    interleaved runs for the 1,000,000-file fixture; baseline/new binaries
    built from the same host)
  - Output comparisons for `tree`, `csv`, and `flat --sort name` on the
    100,000-file fixture
- Result:
  - 1,000,000-file fixture, round 1: baseline median `63 ms`
    (average `63.16 ms`) vs `63 ms` (average `62.45 ms`, `60-66 ms`).
  - Round 2: baseline median `63 ms` (average `63.23 ms`) vs `62 ms`
    (average `62.03 ms`, `61-69 ms`).
  - Across both rounds the new build improved by roughly 1-2 ms (median
    about 1.6%, average about 1.1-1.9%).
  - 100,000-file `tree`, `csv`, and `flat --sort name` outputs matched
    byte-for-byte (SHA-256 identical).
  - Rust tests passed: lib `415`, bin `6`, and all integration tests
    (including `scan` `18`); clippy with and without probe, fmt, and Linux
    target check passed.
- Details:
  - `Node::file_count` and `Node::dir_count` were `u64`; the number of
    entries in a tree is bounded by the `u32` node index space, so subtree
    counts fit in `u32` without changing saturation semantics.
  - Changed both fields and `ChildBatch` sum accumulators to `u32`,
    narrowing `Node` from 72 to 64 bytes (about 11% smaller). Conversion
    points in output, reporting, UI, and delete-target creation cast counts
    to `u64` where existing public structs use `u64`.
  - Tightened the layout regression test bound from `72` to `64` bytes.
- Not run:
  - Cold-cache, non-empty, shared-blocks runtime, ReFS/exFAT/FAT32/network,
    or Linux/macOS runtime benchmarks (only Linux target compilation was
    checked).
- Limitations:
  - Public `Node::file_count` and `Node::dir_count` field types changed from
    `u64` to `u32`; callers outside the crate that name these fields need
    to convert. The measured gain is about 1-2 ms on the 1,000,000-file
    fixture. Raw binaries and measurements are under `%TEMP%\dskr-perf` and
    are not committed.

## 2026-12-20 - Remove unused Node own_logical field

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Fixtures / cache (warm):
  - 1,000,000 empty files (1,000 directories x 1,000)
  - 100,000 empty files (100 directories x 1,000)
  - 1,000 empty directories directly under the scan root
- Privilege: standard user
- dskr: branch `perf/tree-bulk-names2` (`39ac098`) baseline vs stacked
  branch `perf/node-drop-own-logical` (`4f284cb`)
- Commands:
  - `cargo test --release --locked`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo clippy --all-targets --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --target x86_64-unknown-linux-gnu`
  - `dskr <fixture> --no-tui --format tree --depth 0` (two rounds of 31
    interleaved runs for the 1,000,000-file fixture, 15 runs for the others;
    baseline/new binaries built from the same host)
  - Output comparisons for all three fixtures
- Result:
  - 1,000,000-file fixture, round 1: baseline median `63 ms`
    (average `63.61 ms`) vs `62 ms` (average `62.61 ms`).
  - Round 2: baseline median `64 ms` (average `64.03 ms`, `63-76 ms`) vs
    `62 ms` (average `62.13 ms`, `61-69 ms`), about 3.1% faster by median
    and 3.0% by average. Across both rounds the new build's median was
    `62 ms`; the gain is about 1.6-3.1% by median and 1.9-3.0% by average.
  - 100,000-file fixture median: `20 ms` (average `19.8 ms`) vs `19 ms`
    (average `19.47 ms`).
  - 1,000-directory fixture median: `26 ms` vs `24 ms` (average `25.8 ms`
    vs `25.27 ms`; noisy and treated as roughly unchanged).
  - All three `tree --depth 0` outputs matched byte-for-byte (SHA-256
    identical).
  - Rust tests passed: lib `415`, bin `6`, and all integration tests
    (including `scan` `18`); clippy with and without probe, fmt, and Linux
    target check passed.
- Details:
  - `Node` carried `own_logical`, but no production code or test read it;
    logical sizes are already represented by `total_logical` and output
    paths. Removing the field reduced `Node` from 80 to 72 bytes (about 10%).
  - This also reduces per-node memory written under the tree lock and each
    `NodeStore` chunk from about 2.5 MiB to about 2.25 MiB at 32,768 nodes.
    The layout regression test bound was tightened from `84` to `72` bytes.
- Not run:
  - Cold-cache, non-empty, shared-blocks runtime, ReFS/exFAT/FAT32/network,
    or Linux/macOS runtime benchmarks (only Linux target compilation was
    checked).
- Limitations:
  - The unused public `Node::own_logical` field was removed; no in-tree code
    or tests referenced it. The measured gain is about 1-2 ms on the
    1,000,000-file fixture. Raw binaries and measurements are under
    `%TEMP%\dskr-perf` and are not committed.

## 2026-12-20 - Append batch names to the arena in one block

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Fixtures / cache (warm):
  - 1,000,000 empty files (1,000 directories x 1,000)
  - 100,000 empty files (100 directories x 1,000)
  - 1,000 empty directories directly under the scan root
- Privilege: standard user
- dskr: branch `perf/tree-live-parent-totals` (`ab44906`) baseline vs stacked
  branch `perf/tree-bulk-names2` (`bcb879c`)
- Commands:
  - `cargo test --release --locked`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo clippy --all-targets --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --target x86_64-unknown-linux-gnu`
  - `dskr <fixture> --no-tui --format tree --depth 0` (31 interleaved runs
    for the 1,000,000-file fixture, 15 for the others; baseline/new binaries
    built from the same host)
  - Output comparisons for all three fixtures
- Result:
  - 1,000,000-file fixture median: baseline `65 ms` (average `65.1 ms`,
    `64-68 ms`) vs `63 ms` (average `63.32 ms`, `62-66 ms`), about 3.1%
    faster by median and 2.7% by average.
  - 100,000-file fixture median: `19 ms` (average `18.67 ms`) vs `18 ms`
    (average `18.2 ms`).
  - 1,000-directory fixture median: `23 ms` vs `24 ms` (roughly unchanged /
    run noise).
  - All three `tree --depth 0` outputs matched byte-for-byte (SHA-256
    identical).
  - Rust tests passed: lib `415`, bin `6`, and all integration tests
    (including `scan` `18`); clippy with and without probe, fmt, and Linux
    target check passed.
- Details:
  - `BatchNames` collects each directory batch's encoded names contiguously.
    `ChildBatch::begin_name_batch` now appends that whole buffer to the
    `NameArena` in one `extend_from_slice` when it fits an arena chunk, and
    each child's `NameRef` is computed from its span offset.
  - Batches larger than one arena chunk, full chunk limits, and mixed callers
    fall back to the existing per-name path. `begin_name_batch` resets its
    state on failure so later pushes use the fallback safely.
  - Added a unit test covering bulk offsets and fallback to per-name pushes.
- Not run:
  - Cold-cache, non-empty, shared-blocks runtime, ReFS/exFAT/FAT32/network,
    or Linux/macOS runtime benchmarks (only Linux target compilation was
    checked).
- Limitations:
  - If a bulk batch is truncated partway by `max_nodes`, the unused tail of
    the appended name block remains in the arena until the scan ends. The
    measured reduction is about 2 ms on a 1,000,000-file scan. Raw binaries
    and measurements are under `%TEMP%\dskr-perf` and are not committed.

## 2026-12-20 - Maintain parent totals during child insertion

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Fixtures / cache (warm):
  - 1,000,000 empty files (1,000 directories x 1,000)
  - 100,000 empty files (100 directories x 1,000)
  - 1,000 empty directories directly under the scan root
- Privilege: standard user
- dskr: branch `perf/tree-chunked-nodes` (`8041e31`) baseline vs stacked
  branch `perf/tree-live-parent-totals` (`edd3d04`)
- Commands:
  - `cargo test --release --locked`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo clippy --all-targets --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --target x86_64-unknown-linux-gnu`
  - `dskr <fixture> --no-tui --format tree --depth 0` (21 interleaved runs;
    baseline/new binaries built from the same host)
  - Output comparisons for all three fixtures
- Result:
  - 1,000,000-file fixture median: baseline `69 ms` (`68-73 ms`) vs `65 ms`
    (`64-67 ms`), about 5.8% faster.
  - 100,000-file fixture median: baseline `19 ms` (`18-27 ms`) vs `18 ms`
    (`18-19 ms`), about 5.3% faster.
  - 1,000-directory fixture median: `24 ms` vs `24 ms` (unchanged).
  - All three `tree --depth 0` outputs matched byte-for-byte (SHA-256
    identical).
  - Rust tests passed: lib `414`, bin `6`, and all integration tests
    (including `scan` `18`); clippy with and without probe, fmt, and Linux
    target check passed.
- Details:
  - `Tree::aggregate` previously scanned every child edge after workers joined
    to sum file totals into directories, which took about 4.5 ms on the
    1,000,000-file fixture.
  - Non-directory child totals are now accumulated in `ChildBatch` and added
    to the parent once when the batch is dropped (including panic paths);
    `push_child_capped` updates the parent immediately. Directory nodes are
    tracked in creation order and `aggregate` now propagates only those
    directory totals bottom-up.
  - Hardlink representative reassignment now updates the file node and its
    immediate parent via `Tree::set_file_alloc` before directory aggregation.
    Added a unit test for this adjustment and nested propagation.
- Not run:
  - Cold-cache, non-empty, shared-blocks runtime, ReFS/exFAT/FAT32/network,
    or Linux/macOS runtime benchmarks (only Linux target compilation was
    checked).
- Limitations:
  - Parent totals are now maintained incrementally, so callers that directly
    mutate child total fields outside the tree helpers would need to use the
    same update methods before calling `aggregate`. Raw binaries and
    measurements are under `%TEMP%\dskr-perf` and are not committed.

## 2026-12-20 - Store tree nodes in fixed-size chunks

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Fixtures / cache (warm):
  - 1,000,000 empty files (1,000 directories x 1,000)
  - 100,000 empty files (100 directories x 1,000)
  - 1,000 empty directories directly under the scan root
- Privilege: standard user
- dskr: branch `perf/windows-native-dir-fastpath2` (`d41a588`) baseline vs
  stacked branch `perf/tree-chunked-nodes` (`488825a`)
- Commands:
  - `cargo test --release --locked`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo clippy --all-targets --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --target x86_64-unknown-linux-gnu`
  - `dskr <fixture> --no-tui --format tree --depth 0` (21 interleaved runs;
    baseline/new binaries built from the same host)
  - Output comparisons for all three fixtures (`tree --depth 0`), plus
    `json` / `csv` / `tree` / `report` / `flat --sort name` comparisons on
    the 100,000-file fixture
- Result:
  - 1,000,000-file fixture median: baseline `86 ms` (`85-95 ms`) vs `69 ms`
    (`68-72 ms`), about 19.8% faster.
  - 100,000-file fixture median: baseline `22 ms` (`21-25 ms`) vs `19 ms`
    (`18-21 ms`), about 13.6% faster.
  - 1,000-directory fixture median: `24 ms` vs `24 ms` (unchanged).
  - All `tree --depth 0` outputs matched byte-for-byte (SHA-256 identical).
    On the 100,000-file format comparison, CSV, full tree, and flat output
    matched byte-for-byte; JSON and report differed only in their generation
    timestamps.
  - Rust tests passed: lib `413`, bin `6`, and all integration tests
    (including `scan` `18`); clippy with and without probe, fmt, and Linux
    target check passed.
- Details:
  - `Tree.nodes` was a single growing `Vec<Node>`; when it grew under the
    tree lock, reallocating and copying the existing nodes (about 80 MB at
    1,000,000 nodes) serialized workers. Pre-reserving capacity confirmed the
    cost; a single 1,000,000-node scan improved by over 20% with exact fit.
  - Replaced `Tree.nodes` with `NodeStore`, which stores nodes in 32,768-node
    chunks (about 2.5 MiB per chunk at the tested 80-byte `Node`). Appending
    a node allocates a new chunk only at a boundary and never copies old
    chunks. Added `Index`/`IndexMut`, `len`, `get`, and iteration helpers,
    and updated the child batch and directory aggregation to use the store.
  - Added a unit test crossing a `NodeStore` chunk boundary and checking
    indexing, iteration, length, and out-of-range lookup.
- Not run:
  - Cold-cache, non-empty, ReFS/exFAT/FAT32/network, or Linux/macOS
    runtime benchmarks (only Linux target compilation was checked), and no
    RSS measurement of the chunk granularity on very small scans.
- Limitations:
  - This targets scans with many nodes; scans that fit in a few nodes now
    still allocate one chunk's capacity on the first node. Raw binaries and
    measurements are under `%TEMP%\dskr-perf` and are not committed.

## 2026-12-20 - Register native NTFS directories without metadata calls

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Fixtures / cache (warm):
  - 1,000,000 empty files (1,000 directories x 1,000)
  - 1,000 empty directories directly under the scan root
- Privilege: standard user
- dskr: branch `perf/tree-batch-name-cursor` (`a030f21`) baseline vs stacked
  branch `perf/windows-native-dir-fastpath2` (`466e8af`)
- Commands:
  - `cargo test --release --locked`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo clippy --all-targets --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --target x86_64-unknown-linux-gnu`
  - `dskr <fixture> --no-tui --format tree --depth 0` (21 interleaved runs
    for the 1,000,000-file fixture, 15 for the 1,000-directory fixture;
    baseline/new binaries built from the same host)
  - Output comparisons for both fixtures
- Result:
  - 1,000,000-file fixture median: baseline `107 ms` (`105-110 ms`) vs
    `88 ms` (`87-99 ms`), about 17.8% faster.
  - 1,000-directory fixture median: baseline `50 ms` (`50-61 ms`) vs
    `23 ms` (`21-24 ms`), about 54% faster.
  - Both fixtures' `tree` output matched byte-for-byte (SHA-256 identical).
  - Rust tests passed: lib `412`, bin `6`, and all integration tests
    (including `scan` `18`); clippy with and without probe, fmt, and Linux
    target check passed.
- Details:
  - Normal NTFS directory entries from the native `GetFileInformationByHandleEx`
    enumeration were already returning kind, attributes, and mtime, but the
    engine still called `symlink_metadata` for every directory before queueing.
  - Added a native directory fast path that checks `max_depth`, hidden/system
    attributes, pseudo paths, and `dir_allowed` using the enumerated fields,
    then queues the directory with the native mtime and no metadata syscall.
  - The fast path is limited to non-reparse directories when `local_only`,
    `one_file_system`, `collect_identity`, and `follow_links` are all disabled;
    reparse points and those option combinations keep the existing metadata
    path. Added a Windows scan test comparing fast/generic results, mtime, and
    hidden-directory filtering.
- Not run:
  - Cold-cache, 100,000-file, non-empty, ReFS/exFAT/FAT32/network, or
    Linux/macOS benchmarks (only Linux target compilation was checked).
- Limitations:
  - This optimizes default local NTFS directory scans; scans requiring delete
    identity collection, link following, or volume restrictions still call
    metadata per directory. Raw binaries and measurements are under
    `%TEMP%\dskr-perf` and are not committed.

## 2026-12-20 - Append batch child names with a cached arena cursor

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Fixture / cache: 1,000,000 empty files (1,000 directories x 1,000), warm
  cache
- Privilege: standard user
- dskr: branch `perf/windows-native-name-inline` (`eb1cc2e`) baseline vs
  stacked branch `perf/tree-batch-name-cursor` (`2ce07ed`)
- Commands:
  - `cargo test --release --locked`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo clippy --all-targets --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --target x86_64-unknown-linux-gnu`
  - `dskr <fixture> --no-tui --format tree --depth 0` (21 interleaved runs;
    baseline/new binaries built from the same host)
  - Output comparison for `tree --depth 0` on the 1,000,000-file fixture
- Result:
  - Tree scan median: baseline `112 ms` (`110-118 ms`) vs `109 ms`
    (`108-116 ms`), about 2.7% faster.
  - 1,000,000-file `tree` output matched byte-for-byte (SHA-256 identical).
  - Rust tests passed: lib `412`, bin `6`, and all integration tests; clippy
    with and without probe, fmt, and Linux target check passed.
- Details:
  - `ChildBatch` now caches the current `NameArena` chunk and write offset
    for the duration of one flush. Typical names append after a single
    chunk-boundary comparison; chunk rolls and huge names fall back to
    `NameArena::push_bytes`.
  - The flush path passes pre-encoded name bytes from `BatchNames` directly
    to the crate-internal `ChildBatch::push_bytes`, avoiding an `OsStr`
    round trip per child.
  - Added a unit test covering direct byte pushes, an `OsStr` push, and a
    name larger than one arena chunk.
- Not run:
  - 100,000-file, non-empty, cold-cache, non-NTFS, or non-Windows benchmarks
    (only Linux target compilation was checked).
- Limitations:
  - The measured wall-time reduction is about 3 ms on a 1,000,000-file scan.
    Raw binaries and measurements are under `%TEMP%\dskr-perf` and are not
    committed.

## 2026-12-20 - Keep short ASCII native directory names inline

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Fixture / cache: 1,000,000 empty files (1,000 directories x 1,000), warm
  cache
- Privilege: standard user
- dskr: branch `perf/tree-truncated-flag` (`daa13ba`) baseline vs stacked
  branch `perf/windows-native-name-inline` (`e955fcb`)
- Commands:
  - `cargo test --release --locked`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo clippy --all-targets --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --target x86_64-unknown-linux-gnu`
  - `dskr <fixture> --no-tui --format tree --depth 0` (15 interleaved runs;
    baseline/new binaries built from the same host)
  - Output comparison for `tree --depth 0` on the 1,000,000-file fixture
- Result:
  - Tree scan median: baseline `116 ms` (`114-122 ms`) vs `112 ms`
    (`110-115 ms`), about 3.4% faster. Every new run was at or below the
    baseline median.
  - 1,000,000-file `tree` output matched byte-for-byte (SHA-256 identical).
  - Rust tests passed: lib `411`, bin `6`, and all integration tests; clippy
    with and without probe, fmt, and Linux target check passed.
- Details:
  - Windows native directory enumeration previously converted every UTF-16
    name with `OsString::from_wide`, allocating a heap buffer per entry even
    for ordinary short ASCII filenames.
  - `NativeName` now stores short ASCII names (up to 23 bytes) inline as
    WTF-8 and returns `&OsStr` without allocation. Longer or non-ASCII names
    fall back to `OsString::from_wide`.
  - Added unit coverage for the inline boundary, heap fallback, and a
    non-ASCII filename read from the filesystem.
- Not run:
  - 100,000-file, non-empty, cold-cache, non-NTFS, or non-Windows benchmarks
    (only Linux target compilation was checked).
- Limitations:
  - The measured wall-time reduction is about 4 ms on a 1,000,000-file scan.
    Names longer than 23 bytes or containing non-ASCII characters still use
    the existing heap path. Raw binaries and measurements are under
    `%TEMP%\dskr-perf` and are not committed.

## 2026-12-19 - Track tree truncated flag incrementally

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Fixture / cache: 1,000,000 empty files (1,000 directories x 1,000), warm
  cache
- Privilege: standard user
- dskr: branch `perf/tree-aggregate-dirs` (`8e7fad7`) baseline vs stacked
  branch `perf/tree-truncated-flag` (`6e7f92b`)
- Commands:
  - `cargo test --release`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo clippy --all-targets --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --target x86_64-unknown-linux-gnu`
  - `dskr <fixture> --no-tui --format tree --depth 0` (15 interleaved runs;
    baseline/new binaries built from the same host)
  - Output comparison for `tree` on the 100,000-file fixture
- Result:
  - Tree scan median: baseline `124 ms` (`122-129 ms`) vs `122 ms`
    (`120-138 ms`; mostly `120-124 ms` with three `133-138 ms` outliers),
    about 1.6% faster.
  - 100,000-file `tree` output matched byte-for-byte (SHA-256 identical).
  - Rust tests passed: lib `410`, bin `6`, and all integration tests; clippy
    with and without probe, fmt, and Linux target check passed.
- Details:
  - `Tree` now carries a monotonic `has_truncated` flag updated at every
    truncation site: `push_child_capped`, `ChildBatch::push`, and
    `Tree::mark_truncated` (used by the engine's `mark_truncated`).
  - The scan engine uses `tree.is_truncated()` instead of
    `tree.nodes.iter().any(|n| n.truncated)`, removing one full node-vector
    scan per scan. `detach` leaves nodes in the tree, matching the previous
    any-node semantics.
  - Added assertions in truncation/cap tests for the cached flag.
- Not run:
  - Truncated-scan (`--max-depth` / `--max-nodes`) benchmark, non-empty
    fixtures, cold-cache measurements, non-NTFS fixtures, or Linux / macOS
    benchmarks (only Linux target compilation was checked).
- Limitations:
  - The measured wall-time reduction is about 2 ms on a 1,000,000-node scan.
    Raw binaries and measurements are under `%TEMP%\dskr-perf` and are not
    committed.

## 2026-12-19 - Aggregate only directory nodes with children

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Fixture / cache: 1,000,000 empty files (1,000 directories x 1,000), warm
  cache
- Privilege: standard user
- dskr: branch `pr/scan-hotpaths` (`b67d446`) baseline vs stacked branch
  `perf/tree-aggregate-dirs` (`5dc72a8`)
- Commands:
  - `cargo test --release`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo clippy --all-targets --features probe -- -D warnings`
  - `cargo fmt --all -- --check`
  - `cargo check --locked --target x86_64-unknown-linux-gnu`
  - `dskr <fixture> --no-tui --format tree --depth 0` (11 interleaved runs;
    baseline/new binaries built from the same host)
- Result:
  - Tree scan median: baseline `129 ms` (`128-137 ms`) vs `127 ms`
    (`125-145 ms`; mostly `125-128 ms` with two `143/145 ms` outliers), about
    1.6% faster.
  - Rust tests passed: lib `410`, bin `6`, and all integration tests; clippy
    with and without probe, fmt, and Linux target check passed.
- Details:
  - `Tree::aggregate` and `Tree::aggregate_shared_once` previously scanned
    every node index in reverse and skipped non-directory nodes individually.
  - Added `directory_indices_desc`, which collects only directory keys from
    the `children` map and sorts them by descending node index. Parent nodes
    always have smaller indices than their descendants, so one reverse pass
    still aggregates children before parents.
  - Removed the full `nodes` vector scan from both aggregation routines;
    per-edge child summation, saturating arithmetic, and output values are
    unchanged.
- Not run:
  - 100,000-file or non-empty fixtures, deep/wide trees with many more
    directories, `--shared-blocks` aggregate benchmarks, cold-cache
    measurements, non-NTFS fixtures, or Linux / macOS benchmarks (only Linux
    target compilation was checked).
- Limitations:
  - The measured wall-time difference is small (about 2 ms on a 1,000,000
    node scan); the saving scales with the number of file nodes relative to
    directories. Raw binaries and measurements are under `%TEMP%\dskr-perf`
    and are not committed.

## 2026-12-18 - Compact pending-node shared-block storage

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory
- dskr: stacked branch `pr/scan-hotpaths` (`18aaae0`) on v0.7.9 tree
  hotpath and progress-counter changes
- Commands:
  - `cargo fmt --all -- --check`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo clippy --all-targets --features probe -- -D warnings`
  - `cargo test --release`
- Result:
  - `PendingNode` now stores `Option<Box<PendingShared>>` instead of an
    inline `Option<PendingShared>` so ordinary scan batches do not carry the
    shared-block record size when `--shared-blocks` is unused.
  - Added a layout regression check asserting
    `size_of::<PendingNode>() <= 176` bytes.
  - Rust tests passed: lib `410`, bin `6`, and all integration tests
    (including `scan` `17` and `windows_fs` `28`); fmt and clippy passed with
    and without the probe feature.
- Not run:
  - Isolated wall-time benchmark for this change, cold-cache measurements, or
    non-Windows measurements.
- Limitations:
  - This is a memory/layout change; no separate runtime speedup is claimed.
  - Layout bound is checked on the host x86_64 target only.

## 2026-12-18 - Scan engine tree hotpath and progress counter performance

- Environment: Windows 11 build 26300, x86_64; Intel Core i5-11400H
  (12 threads), 31.7 GiB memory; local NTFS
- Filesystem / cache: NTFS, warm cache, 0 B files, 1,000 files per directory
- Privilege: standard user
- dskr: v0.7.9 (`a91c04c`) baseline; branches `perf/tree-hotpath`
  (`1767250`) and `perf/scan-progress-counters` (`031a651`)
- Commands:
  - `cargo test --release`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo clippy --all-targets --features probe -- -D warnings`
  - `cargo test --lib --features probe`
  - `scripts\bench-windows.ps1 -Sizes 1000000 -Repeats 21 -Warmup 3 -Tools @() -DskrFormat report`
- Result:
  - Rust tests: `409` lib tests, `6` bin tests, and CLI / config / output /
    scan / windows integration tests all passed; probe-feature lib tests `409`
    passed.
  - fmt and clippy (including the probe feature) passed.
  - 1,000,000 x 0 B scan medians (`report`, warm cache, 21 interleaved runs,
    separate sessions for the two branches):
    - `perf/tree-hotpath` vs baseline: `443 ms / 100.0 MiB / 1.14 s CPU` vs
      `450 ms / 100.0 MiB / 1.19 s`.
    - `perf/scan-progress-counters` vs baseline: `450 ms / 100.0 MiB / 1.09 s`
      vs `469 ms / 100.0 MiB / 1.28 s`.
  - Run-to-run variation is several percent; the 100,000-file fixture showed no
    consistent change. Treat these as single-host regression checks, not stable
    cross-platform comparisons.
  - Unit tests added for batch child-list append/cap behavior, panic restore,
    and exact progress counters across batch flushes.
- Not run:
  - Linux (glibc / musl) and macOS builds or benchmarks on this host.
  - Measurements for 1 KiB files, deep trees, hard links, or
    `--shared-blocks`; non-NTFS volume benchmarks.
  - Cold-cache measurements.
- Limitations:
  - The 1,000,000-file fixture is 0 B files with 1,000 files per directory;
    values depend on CPU, storage, and Defender state.
  - Probe builds add per-entry instrumentation and were used only for
    diagnosis, not for the adoption comparison.
- Logs and raw TSV files are under `%TEMP%\dskr-perf` and are not committed.

## 2026-12-18 - Windows local ReFS shared-block accounting

- Environment: Windows 11 build 26300, x86_64; local ReFS volume
  (4096 bytes/cluster), local NTFS test directory, and disposable VHDX
  volumes for NTFS / exFAT / FAT32
- Privilege: non-elevated PowerShell for local ReFS / NTFS; elevated PowerShell
  for VHDX setup / teardown
- dskr: Windows local ReFS `--shared-blocks` branch
- Commands:
  - `DSKR_TEST_ROOT` / `DSKR_TEST_FS=ReFS` and
    `cargo test --release --test windows_fs -- --test-threads=1`
  - `DSKR_TEST_ROOT` / `DSKR_TEST_FS=NTFS` and the same test command
  - `.\test-windows-fs.ps1 -FileSystems NTFS,exFAT,FAT32 -Force`
- Result:
  - Local ReFS: `28 passed; 0 failed`.
  - Local NTFS: `28 passed; 0 failed`.
  - VHDX: `PASS: 10 FAIL: 0 SKIP: 0`; NTFS / exFAT / FAT32 VHD Rust tests
    each `28 passed; 0 failed`, harness passed (`cluster=0KB`), setup and
    teardown passed.
- Details:
  - Local ReFS: block-cloned files are counted once, partial rewrite leaves the
    modified cluster private, sparse holes (`LCN = -1`) are ignored, resident
    small files fall back to baseline (`unsupported_extent`), hard links are
    counted once, and CLI `--metric shared-once` JSON is exact. Existing ReFS
    deletion / identity / integrity checks also passed.
  - Local NTFS: `--shared-blocks` uses the baseline
    (`unverified_address_space`) and hard-link accounting remains once per
    file; existing NTFS checks passed.
  - Local exFAT / FAT32: classified as non-sharing exact
    (`shared_once == allocated`); existing deletion checks and all 28 tests
    passed on each filesystem.
  - Unit / static: `cargo test --lib` 406 passed; `cargo test`, fmt, clippy
    (including `--features probe`) passed.
- Limitations:
  - ReFS cluster sizes other than 4096 bytes were not verified.
  - Windows network paths do not call the FSCTL and use the baseline, but an
    SMB share was not re-run for this shared-block branch.
  - ReFS snapshots and concurrent extent changes are not verified.
- Logs are under `%TEMP%\dskr-harness` and are not committed.

## 2026-12-18 - Local exFAT / FAT32 handle-based deletion verification

- Environment: Windows 11 build 26300, x86_64; disposable VHDX volumes for
  NTFS / exFAT / FAT32
- Privilege: elevated PowerShell for VHDX setup / teardown
- dskr: exFAT / FAT32 handle-based deletion branch
- Command:
  - `.\test-windows-fs.ps1 -FileSystems NTFS,exFAT,FAT32 -Force`
- Result:
  - Overall: `PASS: 10 FAIL: 0 SKIP: 0`
  - NTFS / exFAT / FAT32: VHD Rust tests passed, harness passed
    (`cluster=0KB`), setup and teardown passed.
- Details:
  - Local exFAT / FAT32: `windows_fs` `22 passed; 0 failed` each. Tagged
    64-bit FileId stability, normal-file and parent-aware empty-directory
    handle deletion, scanned-identity deletion, read-only attribute refusal,
    non-empty directory refusal, wrong FileId refusal, and TUI key-flow
    deletion passed.
  - ExFAT / FAT32 volume root has no FileId, so the volume-root precheck test
    skipped with a message and the link tests were not applicable.
  - Recursive deletion containing a read-only file still fails on exFAT / FAT32
    as the known limitation; the first run failed only that test expectation
    and it was corrected before this successful run.
- Limitations:
  - Interactive TUI manual checks were not rerun for exFAT / FAT32; link
    deletion is unsupported on exFAT / FAT32.
- Logs are under `%TEMP%\dskr-harness` and are not committed.

## 2026-12-18 - Read-only exFAT / FAT32 volume deletion refusal

- Environment: Windows 11 build 26300, x86_64; disposable exFAT / FAT32 VHDX
  volumes switched read-only with `Set-Partition -IsReadOnly $true`
- Privilege: elevated PowerShell
- dskr: read-only harness with exFAT / FAT32 support
- Commands:
  - `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\test-windows-readonly-volume.ps1 -FileSystem exFAT`
  - `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\test-windows-readonly-volume.ps1 -FileSystem FAT32`
- Result:
  - exFAT: `windows_readonly` `1 passed; 0 failed`; `cargo test exit=0`;
    script PASS; read-only set / cleared; VHDX teardown succeeded.
  - FAT32: same result (`1 passed; 0 failed`, `cargo test exit=0`, script PASS).
- Details:
  - `platform::is_read_only_fs` returned true on both read-only volumes.
  - Regular file and empty-directory deletion returned
    `Refused(read_only_filesystem)` and both targets remained on both
    filesystems.
  - Junction fixture creation is not supported on exFAT / FAT32 (`mklink /J`
    exit 1), so the link check was skipped with a logged message on both.
- Limitations:
  - Read-only ReFS could not be tested because this Windows edition cannot
    create new ReFS volumes and the existing volume was not modified.
- Logs are under `%TEMP%\dskr-harness` and are not committed.

## 2026-12-18 - Interactive TUI deletion manual check on local ReFS

- Environment: Windows 11 build 26300, x86_64; local ReFS volume
  `<refs-volume>` (4096 bytes/cluster)
- Privilege: normal user PowerShell (not elevated)
- dskr: main with read-only harness merged
- Command:
  - `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\test-windows.ps1 -TestRoot <refs-root> -ExpectedFileSystem ReFS -Manual -SkipUnc`
- Result:
  - `PASS: 51 FAIL: 0 SKIP: 1` (skip: UNC)
  - TUI exited normally; all manual deletion checks passed:
    - regular file / empty directory deletion
    - non-empty directory refusal
    - hidden file / hidden folder deletion
    - system-attribute file deletion
    - junction deletion with link target preserved
    - recursive deletion of a normal directory
    - recursive deletion of a directory containing a read-only file
    - link target preserved after recursive deletion
  - Harness JSON checks also passed on ReFS: `schema_version=5`,
    `JSON volume`, allocation, long paths, and junction scan.
- Limitations:
  - Interactive TUI deletion was manually confirmed on local ReFS; other
    filesystems were not manually rechecked in this run. Volume-header volume
    rendering is exercised in this session but remains asserted by widget tests.
- Logs are under `%TEMP%\dskr-harness` and are not committed.

## 2026-12-18 - Read-only volume deletion refusal

- Environment: Windows 11 build 26300, x86_64; disposable NTFS VHDX mounted as
  a local volume, switched read-only with `Set-Partition -IsReadOnly $true`
- Privilege: elevated PowerShell (the harness itself runs as administrator)
- dskr: main plus read-only harness branch
- Command:
  - `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\test-windows-readonly-volume.ps1`
- Result:
  - `windows_readonly` integration test: `1 passed; 0 failed`
  - `cargo test exit=0`; script printed PASS and cleared read-only afterwards
  - `Set-Partition -IsReadOnly True/False` both succeeded; VHDX setup and
    teardown succeeded.
- Details:
  - On the read-only volume, `platform::is_read_only_fs` returned true.
  - Deleting a regular file, an empty directory, and a junction all returned
    `Refused` with reason `read_only_filesystem`; all targets and the junction
    target remained.
- Notes:
  - The first runs exposed harness issues, not product failures: missing helper
    functions, explicit `StatePath` / `LogPath` being overwritten in
    `vhd-filesystem.ps1`, and PowerShell 5.1 rendering `cargo` stderr as red
    error records. These were fixed in the harness / VHDX script.
- Limitations:
  - Only a local NTFS volume was tested; read-only exFAT / FAT32 / ReFS volumes
    were not tested. File-level read-only attribute refusal is covered by the
    existing tests.
- Logs are under `%TEMP%\dskr-harness` and are not committed.

## 2026-12-18 - exFAT / FAT32 VHDX regression after local FS changes

- Environment: Windows 11 build 26300, x86_64; disposable VHDX volumes for
  NTFS / exFAT / FAT32
- Privilege: elevated PowerShell for VHDX setup / teardown (harness and TUI
  checks use the package non-elevated as usual)
- dskr: main after local volume-info merge plus root-FileId test fix
- Command:
  - `.\test-windows-fs.ps1 -FileSystems NTFS,exFAT,FAT32 -Force`
- Result:
  - Overall: `PASS: 10 FAIL: 0 SKIP: 0`
  - NTFS / exFAT / FAT32: VHD Rust tests passed, harness passed
    (`cluster=0KB` default), setup and teardown passed.
  - Local exFAT / FAT32 behavior remained unchanged: normal file deletion is
    refused, parent-aware empty-directory deletion succeeds, allocation and
    recursive deletion checks pass.
- Details:
  - The first run failed only `volume_root_is_refused_by_precheck_on_test_volume`
    on exFAT / FAT32 because the volume root FileId was unavailable; the test
    now skips with a message in that case (PR #71). Other 21 tests and the
    harness had already passed in that run.
  - Re-run after the test fix passed all profiles.
- Limitations:
  - Interactive TUI checks (`-Manual`) were not run; removable-media behavior
    (USB / SD card) and other cluster sizes were not covered in this run.
- Logs are under `%TEMP%\dskr-harness` and are not committed.

## 2026-12-18 - SMB ReFS share re-check for volume info and delete refusal

- Environment: Windows 11 build 26300 client, x86_64; remote SMB ReFS share
  `<refs-share>`
- Privilege: standard user
- dskr: local volume-info changes on top of merged local ReFS work
- Commands:
  - created a temporary probe subdirectory and file on `<refs-share>` and
    removed them after the run
  - `$env:DSKR_PROBE_PATH='<refs-share>/<probe-file>'; cargo test --release --test network_probe -- --nocapture`
  - `$env:DSKR_DELETE_PROBE_DIR='<refs-share>/<probe-dir>'; cargo test --features probe --test network_delete_probe -- --nocapture --test-threads=1`
  - `dskr --no-tui --format json --output <temp-json> <refs-share>`
- Result:
  - Network probe: `2 passed; 0 failed` (fs name `ReFS`, 64-bit and 128-bit
    FileId available, remote protocol available as SMB 3.1.1 in this run).
  - Network deletion probe: `14 passed; 0 failed`; no false success:
    handle-based normal file / empty directory, opt-in, scanned identity, and
    pending delete refused with `unsupported_fs`; public empty directory refused
    with `unsupported_fs`; missing opt-in refused with `network_delete_disabled`;
    read-only refused with `read_only`; sharing violation refused with
    `handle_unavailable`; nested recursive delete returned `Ok(())`; recursive
    delete containing a read-only file returned `PermissionDenied` (os error 5).
  - JSON scan of the share: `schema_version=5`, `volume=null`.
- Limitations:
  - Only this SMB ReFS share was checked in this run; failover, reconnect,
    non-ReFS SMB shares, and other redirectors were not retested.
- Host names, user names, share paths, volume serials, and raw FileId values are
  not recorded.
- Logs are under `%TEMP%` / ignored local files and are not committed.

## 2026-12-18 - Local volume information in reports and TUI

- Environment: Windows 11 build 26300, x86_64; local ReFS volume
  `<refs-volume>` and local NTFS volume
- Privilege: standard user
- dskr: main after `LocalFsKind` merge plus volume-info changes
- Commands:
  - `cargo test --lib volume`
  - `cargo run -- --no-tui --format json --output <temp-json> <refs-root>`
  - `cargo run -- --no-tui --format report --output <temp-report> <ntfs-root>`
  - `cargo test --lib`
  - `cargo test --release --test windows_fs -- --test-threads=1` with
    `DSKR_TEST_FS=ReFS` and local NTFS
- Result:
  - JSON on local ReFS: `schema_version=5`,
    `volume.filesystem=ReFS`, positive `total_bytes` / `available_bytes`,
    and `available_bytes <= total_bytes`.
  - Text report on local NTFS: `Filesystem: NTFS` and
    `Free space: ... / Total capacity: ...`.
  - Unit tests: `393 passed; 0 failed` (including volume-info report / TUI
    rendering and network path returning no volume info).
  - Local ReFS / NTFS `windows_fs`: `22 passed; 0 failed` each.
  - Windows harness on local ReFS (`-SkipTests -SkipUnc`):
    `PASS: 36 FAIL: 0 SKIP: 2`, including `JSON schema_version=5` and
    `JSON volume`.
- Limitations:
  - Network volume paths were also checked on a remote SMB ReFS share
    (`volume: null` in JSON); see the entry above.
  - TUI header rendering was tested through the widget test backend, not an
    interactive terminal.
- Logs are under `%TEMP%` and are not committed.

## 2026-12-18 - Local ReFS integrity stream check

- Environment: Windows 11 build 26300, x86_64; local ReFS volume
  `<refs-volume>` (4096 bytes/cluster)
- Privilege: standard user
- dskr: main after `LocalFsKind` merge plus integrity-stream test
- Commands:
  - `$env:DSKR_TEST_ROOT='<refs-root>'; $env:DSKR_TEST_FS='ReFS'; cargo test --release --test windows_fs refs_integrity_stream -- --nocapture --test-threads=1`
  - `cargo test --release --test windows_fs -- --test-threads=1` with
    `DSKR_TEST_FS=ReFS` and local NTFS
- Result:
  - Local ReFS `windows_fs`: `22 passed; 0 failed`
  - Integrity-stream test passed.
- Details:
  - Created a file of 8193 bytes on local ReFS and enabled/enforced the
    integrity stream via PowerShell `Set-FileIntegrity`; `Get-FileIntegrity`
    reported `Enabled=True`.
  - `platform::file_size_info` returned an exact allocated size and a
    128-bit `WindowsFileId128` identity; `remove_target` deleted the file.
  - A second integrity-stream file with the read-only attribute was refused
    without changing the attribute and remained on disk.
- Limitations:
  - Only the attached 4096 bytes/cluster ReFS volume was tested; other ReFS
    cluster sizes, integrity-stream repair/scrub scenarios, block cloning, and
    I/O failures while reading integrity streams were not tested.
- Logs are under `%TEMP%` and are not committed.

## 2026-12-18 - LocalFsKind model and sparse file check

- Environment: Windows 11 build 26300, x86_64; local ReFS volume
  `<refs-volume>` and local NTFS volume
- Privilege: standard user
- dskr: main after read-only precheck merge plus local FS model changes
- Changes checked:
  - `LocalFsKind` classifies NTFS / ReFS / exFAT / FAT32 / Other and drives
    allocation selection, deletion/link permission, and per-volume FS cache
  - Added a sparse-file allocation and deletion check on local ReFS / NTFS
- Commands:
  - `cargo test --lib`
  - `$env:DSKR_TEST_ROOT='<refs-root>'; $env:DSKR_TEST_FS='ReFS'; cargo test --release --test windows_fs -- --test-threads=1`
  - same with `<ntfs-root>` and `DSKR_TEST_FS='NTFS'`
  - `cargo fmt --all -- --check`,
    `cargo clippy --all-targets -- -D warnings`,
    `cargo clippy --all-targets --features probe -- -D warnings`
- Result:
  - Unit tests: `390 passed; 0 failed`
  - Local ReFS / NTFS `windows_fs`: `21 passed; 0 failed` each
  - Sparse file (16 MiB logical, `fsutil sparse setflag`): allocation was below
    half the logical size and deletion succeeded on both filesystems; ReFS used
    `WindowsFileId128`.
  - fmt and clippy passed
- Limitations:
  - exFAT / FAT32 were not attached for this run; their classification and
    permission behavior are covered by unit tests only.
- Logs are under `%TEMP%` and are not committed.

## 2026-12-18 - Windows local read-only volume precheck normalization

- Environment: Windows 11 build 26300, x86_64; local ReFS volume
  `<refs-volume>` and local NTFS volume
- Privilege: standard user
- dskr: main after local ReFS merge plus precheck changes
- Changes checked:
  - Handle-based file / empty-directory / link deletion checks the local volume
    read-only flag before opening the deletion handle
  - Extended-length local paths (`\\?\C:\...`) are normalized for the volume
    check; UNC and network paths are skipped
  - `ERROR_WRITE_PROTECT` from disposition maps to `ReadOnlyFilesystem`
  - Path-based deletion read-only check uses the original parent path
- Commands:
  - `cargo test --lib`
  - `$env:DSKR_TEST_ROOT='<refs-root>'; $env:DSKR_TEST_FS='ReFS'; cargo test --release --test windows_fs -- --test-threads=1`
  - same with `<ntfs-root>` and `DSKR_TEST_FS='NTFS'`
  - `cargo fmt --all -- --check`,
    `cargo clippy --all-targets -- -D warnings`
- Result:
  - Unit tests: `389 passed; 0 failed`
  - Local ReFS / NTFS `windows_fs`: `20 passed; 0 failed` each
  - fmt and clippy passed
- Limitations:
  - An actual read-only volume (`FILE_READ_ONLY_VOLUME`) was not attached, so
    refusal on a real read-only volume is unverified; the path normalization and
    error mapping are covered by unit tests, and writable-volume regressions
    passed on local ReFS / NTFS.
- Logs are under `%TEMP%` and are not committed.

## 2026-12-18 - Local ReFS handle-based deletion and 128-bit FileId

- Environment: Windows 11 build 26300, x86_64; existing local ReFS volume
  `<refs-volume>` (4096 bytes/cluster); local NTFS volume for regression
- Privilege: standard user
- dskr: 0.7.8 plus local ReFS changes
- Commands:
  - `$env:DSKR_TEST_ROOT='<refs-root>'; $env:DSKR_TEST_FS='ReFS'; cargo test --release --test windows_fs -- --nocapture --test-threads=1`
  - same with `<ntfs-root>` and `DSKR_TEST_FS='NTFS'`
  - `cargo test`, `cargo fmt --all -- --check`,
    `cargo clippy --all-targets -- -D warnings`
- Result:
  - Local ReFS volume tests: `20 passed; 0 failed`
  - Local NTFS volume tests: `20 passed; 0 failed`
  - `tests/windows_fs.rs` verifies that the actual filesystem name matches
    `DSKR_TEST_FS` before deletion tests.
  - `cargo test` (387 unit tests plus integration tests, with `DSKR_TEST_ROOT` /
    `DSKR_TEST_FS=ReFS` set so the ReFS tests ran), fmt, and clippy passed.
  - Windows harness on local ReFS: full run `PASS: 36 FAIL: 0 SKIP: 1`
    (`-SkipUnc`); final package/docs run `PASS: 35 FAIL: 0 SKIP: 2`
    (`-SkipTests -SkipUnc`).
- Details:
  - Local ReFS: 128-bit `FILE_ID_INFO` FileId was available and stable for
    files and directories. Normal file deletion (with and without parent ID),
    empty-directory deletion (including parent ID), and scanned-identity
    deletion succeeded. A 64-bit-only identity was refused
    (`file_id_unavailable`). Wrong FileId and parent ID were refused, and the
    targets remained.
  - Local ReFS: read-only files and directories were refused without changing
    attributes; non-empty directories were refused and contents remained.
  - Local ReFS links: file symlink, directory symlink, dangling symlink, and
    junction deletion succeeded while targets were preserved. Links recorded
    as `NodeKind::File` with `--follow-links` were deleted as the link itself.
  - Local ReFS: recursive deletion of nested directories and directories with
    a read-only file succeeded. Volume-root precheck was refused.
  - TUI key flow (`App::on_key`: `d` -> `y` for a file, `d` -> `yes` +
    Enter for an empty directory) deleted both targets on local ReFS and NTFS
    without running an interactive terminal session.
  - Local NTFS: the native directory enumeration path still records tagged
    64-bit FileIds for regular files and deletion revalidation succeeds using
    the same source; directories use 128-bit FileIds.
- Limitations:
  - Interactive terminal rendering / manual key input on ReFS was not executed
    (the TUI key flow is covered through `App::on_key` in `windows_fs`).
  - Windows 10, other ReFS cluster sizes, ReFS integrity streams / block cloning,
    FAT / exFAT re-verification, and network ReFS share re-verification were not
    tested in this run.
- Host names, user names, volume paths, volume serials, and raw FileId values
  are not recorded.
- Logs are under `%TEMP%` and are not committed.

## 2026-12-17 - Verification feedback changes re-checked on remote SMB

- Environment: Windows 11 client, x86_64; remote SMB server with a ReFS share
  `<refs-share>` and an NTFS share `<ntfs-share>`
- Privilege: standard user
- dskr: 0.7.7 plus PR changes on base `b194429`
- Changes checked:
  - `tests/network_delete_probe.rs`: ReFS-aware assertions, public-path
    empty-directory probe, recursive-delete probes
  - non-NTFS network directory refusal unified to `unsupported_fs`
  - Windows network recursive-delete warning and permission-denied hint
  - `scripts/test-windows.ps1 -UncTestPath` explicit UNC smoke test
- Commands:
  - `$env:DSKR_DELETE_PROBE_DIR='<refs-share>/<probe-dir>'; cargo test --features probe --test network_delete_probe -- --nocapture --test-threads=1`
  - same with `<ntfs-share>`
  - `scripts\test-windows.ps1 -SkipTests -SkipBuild -UncTestPath <refs-share> -LogPath <temp-log>`
- Result:
  - Local Windows 11 ReFS VHDX: `9 passed; 0 failed`
  - Deletion probe on the ReFS share: `14 passed; 0 failed`
  - Deletion probe on the NTFS share: `14 passed; 0 failed`
  - Harness explicit UNC smoke on the ReFS share:
    `PASS: 34 FAIL: 0 SKIP: 2` (skips: cargo test, package build)
- Details:
  - ReFS public empty-directory probe returned `Refused(unsupported_fs)` and
    the directory remained. Before the change, this public path returned
    `capability_unavailable`.
  - ReFS handle-based normal-file / empty-directory, opt-in, scanned-identity,
    and pending-delete probes returned `Refused(unsupported_fs)` and the
    targets remained.
  - Both shares: recursive nested delete returned `Ok(())`; recursive delete
    containing a read-only file returned `Err(PermissionDenied, os error 5)`,
    and the directory and read-only file remained. Cleanup after clearing the
    attribute succeeded.
  - NTFS public empty-directory probe returned `Ok(())` and removed the
    directory. Other NTFS probe expectations were unchanged.
- Limitations:
  - Interactive TUI confirmation was not executed on the remote shares.
    Failover, reconnect, DFS referrals, Unix SMB mounts, and other Windows
    redirectors remain unverified.
- Host names, user names, share paths, volume serials, and raw FileId values are
  not recorded.
- Logs are under `%TEMP%\dskr-harness` and are not committed.

## 2026-12-17 - Remote SMB ReFS and NTFS share probes

- Environment: Windows 11 client, x86_64; separate SMB server with a ReFS
  share `<refs-share>` and an NTFS share `<ntfs-share>`
- Privilege: standard user
- dskr: 0.7.7 (main at `d08f1ce`); remote checks used the probe tests, the
  packaged binary, and a local-only recursive-delete API probe
- Commands:
  - `$env:DSKR_PROBE_PATH='<refs-share>/<probe-file>'; cargo test --test network_probe -- --nocapture --test-threads=1`
  - `$env:DSKR_PROBE_PATH='<ntfs-share>/<probe-file>'; cargo test --test network_probe -- --nocapture --test-threads=1`
  - `$env:DSKR_DELETE_PROBE_DIR='<refs-share>/<probe-dir>'; cargo test --features probe --test network_delete_probe -- --nocapture --test-threads=1`
  - `$env:DSKR_DELETE_PROBE_DIR='<ntfs-share>/<probe-dir>'; cargo test --features probe --test network_delete_probe -- --nocapture --test-threads=1`
  - `dist\dskr.exe <probe-root> --no-tui --format json --output <json> --color never --threads 1`
  - local-only temporary test: scan with `want_identity=true`,
    `root_is_network=true`, `allow_network_delete=true`; call
    `recursive_delete::assess` with the network profile and `remove_tree` on
    both shares
- Result:
  - Read-only network probe: `2 passed; 0 failed` on both shares
  - Deletion probe on the ReFS share: `6 passed; 5 failed`; all 5 failures are
    tests that expect successful deletion on supported SMB shares, while ReFS
    returned `Refused(unsupported_fs)`
  - Deletion probe on the NTFS share: `11 passed; 0 failed`
  - Packaged headless JSON scan: `exit 0` on both shares and recorded the
    fixture file and nested file
  - Recursive-delete API probe: nested `remove_tree` returned `Ok(())` on both
    shares; a directory containing a read-only file returned
    `PermissionDenied` (OS error 5) on both shares
- Details:
  - Remote SMB ReFS read-only probe: filesystem name was `ReFS`; 64-bit and
    128-bit FileId were available; 128-bit low-64 relation and volume match
    were false; `FileRemoteProtocolInfo` was unavailable (`remote_error=998`).
    These results matched the loopback ReFS share.
  - Remote SMB NTFS read-only probe: filesystem name was `NTFS`; 64-bit and
    128-bit FileId were available; 128-bit low-64 relation matched; volume match
    was false; `FileRemoteProtocolInfo` was unavailable (`998`).
  - Remote SMB ReFS deletion probe outcomes: handle-based normal-file and
    empty-directory deletion, opt-in normal-file deletion, scanned-identity
    deletion, and pending-delete probe returned `Refused(unsupported_fs)`;
    non-empty directory returned `Refused(unsupported_fs)`; missing opt-in
    returned `Refused(network_delete_disabled)`; read-only file returned
    `Refused(read_only)`; sharing violation returned
    `Refused(handle_unavailable)`. Refused files remained and no deletion was
    reported as success.
  - Remote SMB NTFS deletion probe outcomes: normal-file, empty-directory,
    opt-in normal-file, and scanned-identity deletion returned `Ok(())` and
    the targets were gone; missing opt-in returned
    `Refused(network_delete_disabled)`; non-empty directory returned
    `Refused(not_empty)`; read-only file returned `Refused(read_only)`;
    sharing violation returned `Refused(handle_unavailable)`; pending delete
    returned `PendingDelete(delete_status_unknown)` and completed after the
    other handle was closed.
  - Recursive-delete API probe on both shares: `assess` with the network
    profile returned `block=None` and risks `[NetworkOrUnknown,
    WindowsReparse, PartialDeletion, TargetReplacement, NoCancel]`. The nested
    directory was deleted with `Ok(())`. A directory containing a read-only
    file failed with `PermissionDenied` (OS error 5) and its contents remained.
- Limitations:
  - The ReFS share still refuses handle-based normal-file and empty-directory
    deletion with `unsupported_fs`; ReFS is not a supported normal-delete
    filesystem.
  - Remote SMB checks used API probes and headless scans. Interactive TUI
    confirmation on the remote shares was not executed; failover, reconnect,
    DFS referrals, Unix SMB mounts, and other Windows redirectors remain
    unverified.
  - `tests/network_delete_probe.rs` expects successful deletion for five tests
    on supported SMB shares; those tests fail on ReFS by design.
- Host names, user names, share paths, volume serials, and raw FileId values are
  not recorded.
- Logs are under `%TEMP%\dskr-harness` and are not committed.

## 2026-12-17 - ReFS local VHDX and loopback SMB probes

- Environment: Windows 11 client, x86_64; local ReFS VHDX volume
  `<refs-volume>` (4096 bytes/cluster); loopback SMB admin share
  `<refs-smb-share>` backed by the same ReFS volume
- Privilege: standard user
- dskr: 0.7.7 (main at `a22c1c0`); ReFS allocation expectations in the local
  verification harness were updated in this verification PR
- Commands:
  - `scripts\build-windows.ps1 -Zip` to create the 0.7.7 Windows package
  - `$env:DSKR_TEST_ROOT='<refs-root>'; $env:DSKR_TEST_FS='ReFS'; cargo test --release --locked --test windows_fs -- --nocapture --test-threads=1`
  - `scripts\test-windows.ps1 -TestRoot <refs-root> -ExpectedFileSystem ReFS -SkipBuild -SkipTests -SkipUnc`
  - `$env:DSKR_PROBE_PATH='<refs-file>'; cargo test --test network_probe -- --nocapture`
  - `$env:DSKR_DELETE_PROBE_DIR='<refs-smb-share>/<probe-dir>'; cargo test --features probe --test network_delete_probe -- --nocapture --test-threads=1`
- Result:
  - Local ReFS volume tests: `9 passed; 0 failed`
  - Windows harness on local ReFS: `PASS: 34 FAIL: 0 SKIP: 3`
    (skips: cargo test, package build, UNC)
  - Network read-only probe: `2 passed; 0 failed`
  - SMB deletion probe: `6 passed; 5 failed`; all 5 failures are tests that
    expect successful deletion on supported SMB shares, while ReFS returned
    `Refused(unsupported_fs)`. No deletion was reported as success. (The
    coordinated inflight test returns early when its environment is unset.)
  - Overall: PASS; local ReFS empty-directory deletion succeeded, unsupported
    handle-based deletion was refused safely, and no false success occurred.
- Details:
  - Local ReFS allocation sizes came from the OS `AllocationSize` (not cluster
    rounding for all files). Observed on the 4096-byte-cluster volume: `0 -> 0`,
    `1 -> 8`, `8 -> 8`, `100 -> 104`, `4095 -> 4096`, `4096 -> 4096`,
    `4097 -> 8192`, `8193 -> 12288`, `1 MiB -> 1 MiB`, `1 MiB + 1 -> 1,052,672`.
    Files up to one cluster used 8-byte rounding; larger files used cluster
    rounding. The local harness now checks this ReFS rule.
  - Local ReFS: 64-bit FileId was available and stable for files and
    directories. Empty-directory deletion succeeded, including with parent ID
    verification; wrong parent identity was refused. Normal file deletion
    (with or without parent ID) was refused (`unsupported_fs`). Nested
    recursive deletion succeeded, and recursive deletion with a read-only file
    also returned `Ok(())` (unlike exFAT / FAT32).
  - Loopback SMB ReFS read-only probe: 64-bit and 128-bit FileId were available;
    128-bit low-64 relation and volume match were false; filesystem name was
    `ReFS`; `FileRemoteProtocolInfo` was unavailable (`ERROR_NOACCESS` 998),
    matching earlier loopback observations.
  - Loopback SMB ReFS deletion probe outcomes: normal file and empty directory
    handle probes returned `Refused(unsupported_fs)`; scanned-identity and
    opt-in normal-file probes returned `Refused(unsupported_fs)`; pending-delete
    probe returned `Refused(unsupported_fs)`; non-empty directory probe returned
    `Refused(unsupported_fs)`; missing opt-in returned
    `Refused(network_delete_disabled)`; read-only file returned
    `Refused(read_only)`; sharing violation returned
    `Refused(handle_unavailable)`. Refused files remained; the probe directory
    was removed after the run.
- Limitations:
  - SMB testing in this run used a loopback admin share on the same Windows
    machine, not a remote SMB server. Remote SMB reconnect / restart,
    capability profiles, and failover were not tested; remote SMB ReFS shares
    are covered in the remote SMB entry above.
  - Handle-based normal-file deletion on ReFS is not supported and is refused.
    Link deletion on ReFS was not tested. ReFS local verification did not
    exercise TUI-level deletion, other Windows builds, other cluster sizes, or
    ReFS integrity streams.
  - `tests/network_delete_probe.rs` expected successful deletion for several
    tests; those tests fail on ReFS by design because dskr refuses the target.
- Host names, user names, share paths, volume serials, and raw FileId values are
  not recorded.
- Logs are under `%TEMP%\dskr-harness` and are not committed.

## 2026-12-16 - Whole NAS reboot and Windows NTFS share reconfiguration inflight probes

- Environment: Windows 11 client build 26300, x86_64; OpenMediaVault / Samba +
  Btrfs RAID1 SMB share `<samba-share>`; Windows 11 Pro + NTFS SMB share
  `<ntfs-share>`
- Privilege: standard user
- dskr: 0.7.7 with probe pause hooks, main at `276e9b2`; the coordinating
  script is local-only and not committed
- Result: PASS; no false success in any case

  | Storage | Operation while paused | Stage | Public delete result | Fixture after recovery | False success |
  |---|---|---|---|---|---|
  | OMV / Samba + Btrfs | Whole NAS reboot; resumed after NAS recovered | `after-close` | `Ok(())` | deleted | no |
  | Windows 11 Pro / NTFS | SMB share disabled then re-enabled; resumed after re-enable | `after-close` | `Ok(())` | deleted | no |
  | Windows 11 Pro / NTFS | SMB share disabled; resumed while disabled; then re-enabled | `before-verify` | `Refused (not_found)` | remained | no |
  | Windows 11 Pro / NTFS | SMB share disabled; resumed while disabled; then re-enabled | `before-disposition` | `Failed (disposition_failed)` | remained | no |
  | Windows 11 Pro / NTFS | SMB share disabled; resumed while disabled; then re-enabled | `after-disposition` | `Unknown (status_check_failed)` | deleted | no |
  | Windows 11 Pro / NTFS | SMB share disabled; resumed while disabled; then re-enabled | `after-close` | `Unknown (status_check_failed)` | deleted | no |

- Details:
  - Each live run created a uniquely named regular file and paused the public
    deletion path at the listed stage. The script confirmed the share was
    reachable again after recovery before checking whether the fixture remained.
    No run returned `Ok(())` while the fixture remained; `Ok(())` was only
    recorded when the fixture was gone after recovery.
  - Whole NAS reboot (`after-close`): paused after the handle was closed and
    before the post-delete status check, and resumed after the NAS recovered.
    The status check returned `Ok(())` and the fixture was gone.
  - Windows NTFS share reconfiguration at `after-close` before resume: the
    share was disabled then re-enabled while paused, and the probe resumed
    after re-enable. The status check returned `Ok(())` and the fixture was
    gone.
  - Windows NTFS share reconfiguration at the other stages: the share was
    disabled while paused, the probe was resumed while the share was still
    disabled, and the share was re-enabled afterward. `before-verify` was
    refused (`not_found`) and `before-disposition` failed
    (`disposition_failed`), with the fixture remaining after recovery.
    `after-disposition` and `after-close` returned
    `Unknown (status_check_failed)`, did not report success, and the fixture was
    gone after recovery.
  - Automated controls without server-side changes also ran on the Windows NTFS
    share: resuming immediately at `before-verify`, `before-disposition`,
    `after-disposition`, and `after-close` all returned `Ok(())` and deleted the
    fixture.
  - Structured results (state, reason code, fixture existence after recovery,
    verdict) were written to a local JSON Lines verification log outside the
    repository. The log path, share paths, host names, user names, and FileId
    values are not recorded here.
  - Test durations include time paused while waiting for the operator and are
    not latency measurements. Existing files on the shares were unchanged.
- Limitations:
  - A whole NAS reboot was tested only at `after-close`; Windows NTFS share
    disable/re-enable was tested at all four stages, with resume after
    re-enable only at `after-close` and resume while disabled at the other
    stages.
  - Failover (VM / node / server-to-server), Windows NTFS SMB service restart or
    Windows host reboot, ReFS, non-NTFS SMB shares, DFS referrals, Unix SMB
    mounts, and other Windows redirectors were not tested.
  - The pause hooks and coordinating script are development-only and not part of
    normal builds.
- Host names, user names, share paths, and FileId values are not recorded.

## 2026-12-16 - SMB service restart and share reconfiguration inflight probes

- Environment: Windows 11 client build 26300, x86_64; OpenMediaVault / Samba +
  Btrfs RAID1 SMB share `<samba-share>`
- Privilege: standard user
- dskr: 0.7.7 with probe pause hooks, main at `e3c982e`; the coordinating
  script is local-only and not committed
- Commands:
  - `.\local\test-network-server-change.ps1 '<probe-dir>' -Stages <stage> -Action restart`
  - `.\local\test-network-server-change.ps1 '<probe-dir>' -Stages before-verify -Action share-change`
- Result: PASS; no false success in any case

  | Operation | Stage | Public delete result | Fixture after recovery | False success |
  |---|---|---|---|---|
  | None (control, resumed immediately) | `before-verify` | `Ok(())` | deleted | no |
  | OMV SMB share disabled then enabled | `before-verify` | `Refused (not_found)` | remained | no |
  | `smbd.service` restart | `before-verify` | `Ok(())` | deleted | no |
  | `smbd.service` restart | `before-disposition` | `Failed (disposition_failed)` | remained | no |
  | `smbd.service` restart | `after-disposition` | `Ok(())` | deleted | no |
  | `smbd.service` restart | `after-close` | `Unknown (status_check_failed)` | deleted | no |

- Details:
  - Each run created a uniquely named regular file in `<probe-dir>` and paused
    the public deletion path using the `probe` feature and debug-build-only
    pause hooks. After the server-side operation and Enter, the test resumed
    and the script waited for the share to become accessible again before
    checking whether the fixture remained.
  - A result of `Ok(())` required the fixture to be gone after recovery for
    PASS. Any refusal / failure / unknown result was treated as not successful;
    no case reported success while the file remained.
  - `after-close`: the state check after restart failed with `Unknown
    (status_check_failed)`; the file was gone after recovery, so dskr was
    conservative and did not report success.
  - `before-verify` with `smbd.service` restart: the identity verification and
    deletion completed after reconnect (`Ok(())`).
  - Share disable/enable at `before-verify`: deletion was refused with
    `not_found`, and the file remained after the share was re-enabled.
  - The reported test durations include time spent paused while waiting for
    the operator; they are not latency measurements.
  - Existing files on the share were unchanged. Test output was sanitized: host
    names, user names, share paths, and FileId values were not printed.
- Limitations:
  - At the time of this run, `smbd.service` restart only was tested; whole NAS
    reboot and Windows NTFS share reconfiguration were covered separately above.
    VM or node failover and failover between servers remain untested.
  - Windows NTFS SMB service restart / host reboot, ReFS, non-NTFS SMB shares,
    DFS referrals, Unix SMB mounts, and other Windows redirectors were not
    tested.
  - The pause hooks and coordinating script are development-only and not part of
    normal builds.
- Host names, user names, share paths, and FileId values are not recorded.

## 2026-12-15 - TUI network-delete walkthrough and config default path

- Environment: Windows 11 client build 26300, x86_64; OpenMediaVault / Samba +
  Btrfs RAID1 SMB share `<samba-share>`; Windows 11 Pro + NTFS SMB share
  `<ntfs-share>`
- Privilege: standard user
- dskr: 0.7.6, main at `a5e53c3`, with a local verification script (not
  committed)
- Command:
  `.\local\test-network-delete.ps1 -ProbeDirs '<probe-dir>' -TuiDir '<tui-dir>'`
- Result: PASS on both share types; no FAIL
- Details:
  - Delete probe tests passed on both share types: normal-file /
    empty-directory deletion, opt-in refusal, non-empty refusal, read-only
    handling, sharing violation, and pending delete.
  - TUI without `--allow-network-delete`: the fixtures remained after quitting.
    The startup warning said network paths cannot be deleted without
    `--allow-network-delete`.
  - TUI with `--allow-network-delete` on `<ntfs-share>`: `delete-me.txt` and
    `empty-dir` were deleted, `nonempty-dir` was refused, and `readonly.txt`
    was refused and kept. The startup warning said network deletion is enabled
    and server permissions apply when read-only attributes are not observable.
  - The TUI walkthrough also passed on `<samba-share>`: without opt-in the
    fixtures remained; with opt-in the file and empty folder were deleted and
    the non-empty folder remained.
  - Default config path check (`%APPDATA%\dskr\config`): `[path ...]` section,
    CLI `--lang` override, and `--no-config` all passed. The temporary config
    file was removed afterward.
- Limitations:
  - Server-side Samba restart, failover, share reconfiguration, DFS referrals,
    and ReFS / non-NTFS SMB shares were not tested.
  - The TUI check was a script-assisted manual walkthrough on one test directory
    per share type; key presses were not automated.
- Host names, user names, share paths, and FileId values are not recorded.

## 2026-12-15 - SMB sharing-violation / pending-delete probes

- Environment: Windows 11 client build 26300, x86_64; Windows 11 Pro + NTFS SMB
  share `<ntfs-share>`; OpenMediaVault / Samba + Btrfs RAID1 SMB shares
  `<samba-share>` and `<samba-dos-share>`
- Privilege: standard user
- dskr: 0.7.6, branch `test/network-delete-anomaly-probes`
- Command:
  `$env:DSKR_DELETE_PROBE_DIR = '<share>'; cargo test --features probe --test network_delete_probe -- --nocapture --test-threads=1`
- Result: PASS on all three shares; 10 tests each, 0 failed (8 existing probes
  plus 2 new anomaly probes)
- Details:
  - Sharing violation: the test opened a file with a handle that allows read /
    write sharing but not delete sharing, then attempted the public deletion
    path with opt-in. Deletion was refused with
    `state=Refused, code=handle_unavailable`, and the file remained.
  - Pending delete: the test opened a file with a handle that allows delete
    sharing, then attempted the public deletion path with opt-in. dskr returned
    `state=PendingDelete, code=delete_status_unknown`; it did not report success
    while the path remained. After closing the other handle, the pending delete
    completed and the path disappeared.
  - The existing 8 delete probes also passed on all three shares: normal file
    and empty-directory deletion, opt-in refusal, non-empty refusal, and
    read-only handling.
- Limitations:
  - Server-side Samba restart, failover, share reconfiguration, DFS referrals,
    ReFS / non-NTFS SMB shares, and end-to-end TUI deletion against a UNC root
    were not tested.
- Host names, user names, share paths, and FileId values are not recorded.

## 2026-12-15 - SMB public network-delete path probe (Phase I)

- Environment: Windows 11 client build 26300, x86_64; Windows 11 Pro + NTFS SMB
  share `<ntfs-share>`; OpenMediaVault / Samba + Btrfs RAID1 SMB shares
  `<samba-share>` and `<samba-dos-share>` (the latter with SMB DOS attribute
  writing enabled)
- Privilege: standard user
- dskr: 0.7.6, branch `feature/network-delete-probe` with the Phase I changes
- Command:
  `$env:DSKR_DELETE_PROBE_DIR = '<share>'; cargo test --features probe --test network_delete_probe -- --nocapture --test-threads=1`
- Result: PASS on all three shares; 8 tests each, 0 failed
- Details:
  - The public deletion path (`remove_target_with_options`) was exercised with
    the `--allow-network-delete` equivalent enabled. It verified the FileId on
    the same handle, set the delete disposition, closed the handle, and
    confirmed the target was gone. Normal files and empty directories were
    deleted.
  - The scan engine was run over the share root with identity collection and
    `root_is_network = true` / `allow_network_delete = true`. The scan collected
    the file and parent-directory FileIds, and the same public path deleted the
    target using those IDs. This covers the TUI "scan → identity → delete"
    sequence.
  - Without the opt-in, the public path returned `network_delete_disabled`
    before any network access, and the target remained.
  - Non-empty directories were refused with `NotEmpty`.
  - Read-only files were refused with `ReadOnly` on `<samba-dos-share>` and
    `<ntfs-share>`. On `<samba-share>` the attribute was not applied, so the
    test skipped (`skip: read-only attribute was not applied on this share`).
  - All probes created only uniquely named items in the target directory and
    removed them; existing fixtures were unchanged.
- Limitations:
  - One normal file / one empty directory per share and one run per share.
  - Sharing conflicts, pending delete, server-side Samba restart, failover, and
    share reconfiguration were not tested.
  - The TUI confirmation flow and rescan after deletion were not exercised
    against a UNC root in this run; unit tests cover the capability gate and
    the delete path.
- Host names, user names, share paths, and FileId values are not recorded.

## 2026-12-14 - SMB normal-file / empty-directory deletion matrix

- Environment: Windows 11 Pro + NTFS SMB share `<ntfs-share>`;
  OpenMediaVault / Samba + Btrfs RAID1 SMB shares `<samba-share>` and
  `<samba-dos-share>` (the latter with SMB DOS attribute writing enabled);
  Windows 11 client build 26300, x86_64
- Privilege: standard user
- dskr: 0.7.6, branch `feature/network-delete-probe` at `afd0a07`
- Commands:
  - Delete probes:
    `$env:DSKR_DELETE_PROBE_DIR = '<smb-share>/<delete-test-dir>'; cargo test --features probe --test network_delete_probe -- --nocapture`
  - Read-only probes:
    `$env:DSKR_PROBE_PATH = '<smb-share>/<probe-dir>'; cargo test --test network_probe -- --nocapture`
- Results:

  | Share | FileId64 | FileId128 | remote protocol | normal file | empty dir | non-empty dir | read-only file |
  |---|---|---|---|---|---|---|---|
  | `<samba-share>` | available | unavailable | unavailable (998) | deleted | deleted | refused (`NotEmpty`) | skipped (attribute not applied) |
  | `<samba-dos-share>` | available | unavailable | unavailable (998) | deleted | deleted | refused (`NotEmpty`) | refused (`ReadOnly`) |
  | `<ntfs-share>` | available | available | unavailable (998) | deleted | deleted | refused (`NotEmpty`) | refused (`ReadOnly`) |

- Details:
  - The delete probes created uniquely named files / directories only in the
    designated test directory and removed them through the feature-gated probe.
    Existing fixtures in the two prepared shares were unchanged. The
    DOS-attribute share was empty, so a dedicated test directory was created.
  - The probes never touched another share.
  - On the Windows NTFS share, the 128-bit FileId was available and its lower
    64 bits matched the 64-bit index. On both Samba shares, `FileIdInfo` was
    unavailable.
  - `FileRemoteProtocolInfo` was unavailable with `ERROR_NOACCESS` (998) on all
    three shares.
  - All shares reported the filesystem name as `NTFS`; the Samba backend is
    Btrfs, so the filesystem name is not a reliable capability signal.
  - On the Samba share without DOS attribute writing, Windows could not apply
    the DOS read-only attribute (`Attributes=Normal` after setting it), so
    read-only enforcement was skipped. On the Samba share with DOS attribute
    writing enabled, the attribute was applied and the probe refused the
    deletion with `ReadOnly`. The Windows NTFS share also refused with
    `ReadOnly`.
- Limitations:
  - One normal file / one empty directory per share.
  - Sharing conflicts, pending delete, server-side Samba restart, failover, and
    share reconfiguration were not tested.
  - A Samba `VerifiedProfile` must require DOS attribute writing for read-only
    enforcement; the non-DOS share is not sufficient.
  - `VerifiedProfile` and a network-delete opt-in are not implemented; network
    deletion remains disabled.
- Host names, user names, share paths, and FileId values are not recorded.

## 2026-12-14 - SMB handle-based normal-file deletion probe (Phase H)

- Environment: Windows 11 Home, build 26300, x86_64; OpenMediaVault / Samba
  (version unknown); Btrfs RAID1; SMB share `<smb-share>`
- Privilege: standard user
- dskr: 0.7.6, branch `feature/network-delete-probe` at `3656ed6`
- Command:
  `$env:DSKR_DELETE_PROBE_DIR = '<smb-share>/<delete-test-dir>'; cargo test --features probe --test network_delete_probe -- --nocapture`
- Result: PASS; `remove_file_for_probe` returned `Ok(())`
- Details:
  - The test created one uniquely named file only in `<delete-test-dir>`,
    obtained its 64-bit FileId, opened it with
    `DELETE | FILE_READ_ATTRIBUTES`, verified FileId and attributes on the same
    handle, set `FileDispositionInfo`, closed the handle, and confirmed absence
    with a fresh handle.
  - Existing fixtures in `<delete-test-dir>` (`normal-file.txt`, `empty-dir`,
    `nested`) were unchanged.
  - 128-bit FileId and `FileRemoteProtocolInfo` were unavailable on this share,
    as recorded in the earlier read-only probe.
  - The reported filesystem name was `NTFS` even though the backend is Btrfs.
  - The `probe` feature is development-only. Normal builds still refuse
    network-path deletion.
- Limitations:
  - One normal file on one SMB share; empty-directory deletion was not tested.
  - Read-only files, sharing conflicts, pending delete, server-side Samba
    restart, failover, and share reconfiguration were not tested.
  - Network deletion remains disabled; no `--allow-network-delete` opt-in was
    added.
- Host names, user names, share paths, and FileId values are not recorded.

## 2026-12-14 - SMB read-only probe (OpenMediaVault / Samba / Btrfs RAID1)

- Environment: Windows 11 Home, build 26300, x86_64; OpenMediaVault / Samba
  (version unknown); Btrfs RAID1; SMB share `<smb-share>`
- Privilege: standard user
- dskr: 0.7.6, branch `feature/network-delete-probe` at `ce668bb`
- Command:
  `$env:DSKR_PROBE_PATH = '<smb-share>/<probe-dir>'; cargo test --test network_probe -- --nocapture`
- Targets: `<probe-dir>` (directory), `<probe-file>` (0-byte file),
  `<probe-subdir>` (empty directory)
- Results:

  | Target | FileId64 | FileId128 | FileId64 stable (2 calls + reconnect) | remote protocol | reported FS |
  |---|---|---|---|---|---|
  | `<probe-dir>` | available | unavailable | yes | unavailable (`ERROR_NOACCESS` 998) | `NTFS` |
  | `<probe-file>` | available | unavailable | yes | unavailable (`ERROR_NOACCESS` 998) | `NTFS` |
  | `<probe-subdir>` | available | unavailable | yes | unavailable (`ERROR_NOACCESS` 998) | `NTFS` |

- Details:
  - 64-bit FileId matched the scan helper and was stable across two immediate
    calls on all three targets.
  - The SMB session for `<smb-share>` was deleted with `net use ... /delete`
    and re-established by accessing only that share. The 64-bit fingerprint
    matched before and after reconnect on all three targets.
  - `FileIdInfo` (128-bit) was unavailable on this Samba implementation.
  - `FileRemoteProtocolInfo` was unavailable with `ERROR_NOACCESS` (998).
  - The filesystem name was reported as `NTFS` even though the backend is
    Btrfs. Filesystem names are not a reliable capability signal.
  - The probe only read attributes. No file was created, written, deleted, or
    changed. No other share was accessed.
- Limitations:
  - Server-side Samba restart, failover, and share reconfiguration were not
    tested.
  - Samba / OpenMediaVault versions were not recorded.
  - FileId uniqueness, reuse behavior, and identity stability under server-side
    restart were not established.
  - Delete API capability was not probed; network deletion remains disabled.
- Host names, user names, share paths, and FileId values are not recorded.

## 2026-12-14 - Read-only network probe (Phase 3)

- Environment: Windows 11 Home, build 26300, x86_64
- Privilege: standard user
- dskr: 0.7.6, branch `feature/network-delete-probe` at `7007143`
- Command:
  `$env:DSKR_PROBE_PATH = '<path>'; cargo test --test network_probe -- --nocapture`
- Targets: `<local-path>` (local NTFS), `<smb-share>` (loopback SMB)
- Results:

  | Target | FileId64 | FileId128 | 128-bit low64 = 64-bit index | volume serial equal | remote protocol |
  |---|---|---|---|---|---|
  | local NTFS | available | available | yes | no | unavailable (`ERROR_NOACCESS` 998) |
  | loopback SMB | available | available | yes | no | observed once as SMB 3.1.1; later 998 |

- Details:
  - The loopback SMB observation reported `Protocol=0x00020000`
    (`WNNC_NET_SMB`), major 3, minor 1, revision 1, flags `0x31`, structure
    version 4, size 116, server capabilities 111, share capabilities 0, and
    share flags 0.
  - The observation was not reproducible. Subsequent probes returned
    `ERROR_NOACCESS` (998). Loopback UNC is not a reliable target for
    `FileRemoteProtocolInfo`; a real remote SMB / Samba / NAS share is required.
  - The probe only reads attributes and information classes. It does not
    create, write, delete, or change attributes, and it does not enable network
    deletion.
- Limitations:
  - No real remote SMB / Samba / NAS was available.
  - Reconnect, failover, and share reconfiguration were not tested.
  - 128-bit FileId uniqueness and stability are not established. Delete API
    capability was not probed.
- Test output is not committed. Host names, user names, absolute paths, and
  FileId values are not recorded.

## 2026-12-14 - Non-NTFS deletion and parent identity (Phase C/D)

- Environment: Windows 11 Home, build 26300, x86_64
- Privilege: elevated (VHDX setup / teardown)
- dskr: 0.7.6, branch `feature/delete-capability-phase1-2` at `14fa811`
- Command:
  `scripts\test-windows-filesystems.ps1 -FileSystems exFAT,FAT32 -ClusterKB 0 -Force -SkipBuild -SkipTests`
- Volumes: temporary VHDX; test root `<test-volume>:\dskr-test`
- Result summary: `PASS: 6  FAIL: 0  SKIP: 1`

  | FS | Cluster | FileId (file / dir) | Parent-aware empty dir | Wrong parent | Non-NTFS file delete | Volume tests | Windows harness |
  |---|---|---:|---|---|---|---|---|
  | exFAT | 32768 B | available | OK (deleted) | refused | refused | 9 / 9 PASS | 33 PASS / 0 FAIL / 4 SKIP |
  | FAT32 | 4096 B | available | OK (deleted) | refused | refused | 9 / 9 PASS | 33 PASS / 0 FAIL / 4 SKIP |

- Volume test details:
  - `allocation_matches_cluster_rounding_for_non_ntfs`: PASS on both.
  - `file_id_is_stable_when_available`: PASS on both.
  - `empty_directory_outcome_is_consistent`: PASS (deleted) on both. FileId was
    available, so success was required.
  - `empty_directory_with_parent_identity_is_consistent`: PASS (deleted) on
    both. FileId and parent identity were available, so success was required.
  - `wrong_parent_identity_is_refused_on_test_volume`: PASS on both.
  - `normal_file_deletion_is_refused_on_non_ntfs`: PASS on both.
  - `normal_file_deletion_with_parent_is_refused_on_non_ntfs`: PASS on both.
  - `remove_tree_deletes_nested_directory_on_test_volume`: PASS on both.
  - `remove_tree_read_only_file_behavior_on_test_volume`: PASS; the read-only
    recursive delete returned `PermissionDenied` on both, as expected for
    non-NTFS.
- Windows harness details:
  - The package zip was present and passed content, SHA-256, version, and
    documentation checks.
  - Locale, JSON schema, CSV, Markdown, HTML, long-path, and headless
    `--allow-delete` checks passed on both filesystems.
  - Four harness checks were skipped per filesystem: cargo test (`-SkipTests`),
    package build (`-SkipBuild`), junction creation (not supported on non-NTFS),
    and UNC (`-SkipUnc`).
  - The earlier run without the package zip reported two package-precheck
    failures. After building `dist\dskr-0.7.6-windows-x86_64.zip`, the rerun
    completed with 0 failures.
- Limitations:
  - ReFS was not tested; this edition/environment does not provide a supported
    ReFS test volume.
  - The TUI-level parent check on non-NTFS was not exercised. The direct delete
    API and the non-interactive Windows harness were tested.
  - Junction creation was skipped because the test volumes were non-NTFS.
- Logs are under `%TEMP%\dskr-harness` and are not committed. Drive letters,
  volume serials, FileIds, host names, user names, and absolute paths are not
  recorded in this document.

## 2026-12-13 - Phase 1 native directory enumeration (v0.7.5)

- Environment: Windows 11 Home, build 26300, x86_64 / 12 logical processors /
  Intel Core i5-11400H / 31.7 GiB
- Filesystem: local NTFS (4096 bytes/cluster), warm cache
- Privilege: standard user
- dskr: 0.7.5 vs 0.7.4 baseline
- Command:
  `scripts\bench-windows.ps1 -Bin <baseline>.exe,target\release\dskr.exe -Label baseline,native -Sizes 100000,1000000 -Repeats 5 -Warmup 1 -Tools gdu,dua -Strict`
  The 1 KiB run adds `-FileSize 1024 -Base <temp>`.
- Defender: real-time protection on, no exclusion
- Result: medians of 5 runs (the 1 KiB dskr 0.7.4 baseline is a 3-run
  re-measure)

  | Data | Tool | wall (ms) | Peak working set (MiB) | CPU (s) |
  |---|---|---:|---:|---:|
  | 100,000 × 0 B | dskr 0.7.4 | 1,492 | 20.5 | 8.83 |
  | | dskr 0.7.5 | 77 | 22.3 | 0.11 |
  | | gdu | 92 | 29.1 | 0.22 |
  | | dua | 48 | 16.3 | 0.16 |
  | 1,000,000 × 0 B | dskr 0.7.4 | 14,269 | 96.4 | 90.64 |
  | | dskr 0.7.5 | 409 | 99.1 | 1.02 |
  | | gdu | 248 | 34.1 | 1.59 |
  | | dua | 125 | 70.4 | 1.03 |
  | 1,000,000 × 1 KiB | dskr 0.7.4 | 12,529 | 96.4 | 54.86 |
  | | dskr 0.7.5 | 442 | 122.2 | 1.05 |
  | | gdu | 250 | 35.1 | 1.41 |
  | | dua | 125 | 70.0 | 0.88 |

- Validation:
  - `cargo test`: PASS (296 unit + integration tests)
  - `cargo clippy --all-targets -- -D warnings`: PASS
  - `cargo fmt --all -- --check`: PASS
  - `scripts\test-windows.ps1 -SkipUnc`: 35 PASS / 0 FAIL / 1 SKIP (UNC)
  - `scripts\test-windows.ps1 -Manual`: 50 PASS / 0 FAIL / 0 SKIP
    (standard user; normal delete, recursive delete, junction target
    preservation, read-only file, and post-delete rescan)
  - JSON comparison against 0.7.4: matching totals and node counts for
    normal / empty / 1 KiB / 5 KiB / compressed / sparse / hard-link /
    hidden / junction fixtures; matching allocated, logical, file, and
    directory counts for a 10,000-file, 50%-hard-link fixture; matching
    totals for 1,000,000 empty files and 1,000,000 × 1 KiB files.
- Notes:
  - The native path covers local NTFS normal files. Compressed / sparse
    files, FAT/exFAT, ReFS, and SMB keep the previous path.
  - The harness found that a child directory deeper than 260 characters
    could not be enumerated by the native reader. The reader now converts
    the directory path to extended-length form, and a regression test was
    added.
  - Logs are not committed (under `%TEMP%\dskr-bench`; TSV is gitignored).

## 2026-12-13 - v0.7.4 の gdu / dua 比較ベンチマーク

- Environment: Windows 11 Home, build 26300, x86_64 / 12 logical processors /
  Intel Core i5-11400H / 31.7 GiB
- Filesystem: local NTFS (4096 bytes/cluster), warm cache
- Privilege: standard user
- dskr: 0.7.4 (`dskr-0.7.4-windows-x86_64.zip`, SHA-256 検証済み)
- Tools: gdu 6.0.0 / dua 3.1.1 (利用者が導入。同梱・自動導入はしない)
- Command:
  `scripts\bench-windows.ps1 -Bin <release>\dskr.exe -Label v0.7.4 -Sizes 100000,1000000 -Repeats 5 -Warmup 1 -Tools gdu,dua -Strict -Commit v0.7.4`
- Defender: real-time protection on, no exclusion
- Result: 空ファイル、1 ディレクトリ 1,000 ファイル、5 回の中央値

  | Files | Tool | wall (ms) | Peak working set (MiB) | CPU (s) |
  |---:|---|---:|---:|---:|
  | 100,000 | dskr 0.7.4 | 1,492 | 20.5 | 8.83 |
  | 100,000 | gdu | 93 | 28.8 | 0.22 |
  | 100,000 | dua | 47 | 16.3 | 0.09 |
  | 1,000,000 | dskr 0.7.4 | 14,269 | 96.4 | 90.64 |
  | 1,000,000 | gdu | 249 | 35.2 | 1.45 |
  | 1,000,000 | dua | 126 | 69.3 | 1.00 |

- dskr は 0.7.1 の記録 (1M: 14,351 ms / 96.4 MiB / 89.11 s) と同程度で、
  性能回帰はありません。この環境では gdu / dua が大幅に速く、dskr は
  NTFS の割当サイズと FileId を取るためのファイル単位のハンドルが支配的です。
- 未実施: cold cache、Defender 除外、ncdu / du (Windows ネイティブに標準なし)。
- 制限: 値は環境依存で、Linux の数値と直接比較できません。この実行では
  ハーネス改修でフィクスチャ直下の `.ready` を外したため、旧記録より走査対象が
  1 ファイル少ない条件です。
- Logs: not committed (under `%TEMP%\dskr-bench`; TSV is gitignored).

## 2026-12-12 - 単一ハンドル走査の検証 (不採用)

- Environment: Windows 11 Home, build 26300, x86_64 / 12 logical processors /
  Intel Core i5-11400H / 15.5 GiB
- Filesystem: local NTFS (4096 bytes/cluster), warm cache
- Privilege: standard user
- dskr: `perf/name-arena` (`a91dbb4`) と、単一ハンドル化の実験版
  (実験コードは未コミット。不採用のため破棄。準備リファクタの
  `FsMeta` 抽象は記録後にブランチごと削除)
- Command:
  `scripts\bench-windows.ps1 -Bin <before>,<handle> -Label arena,handle -Sizes 100000,1000000 -Repeats 5 -Warmup 1`
- Result: 1,000,000 ファイルの中央値 (5 回)

  | Variant | wall (ms) | Peak RSS (MiB) | CPU (s) |
  |---|---:|---:|---:|
  | before (1 ハンドル) | 14,303 | 96.3 | 89.00 |
  | 単一ハンドル化 | 14,400 | 96.1 | 93.55 |

- 結論: **不採用**。Rust の Windows 版 `DirEntry::metadata()` は
  `FindFirstFile` のキャッシュ (属性・サイズ・時刻) を使い、ハンドルを
  開きません。そのため変更前から「1 ファイル 1 ハンドル」で、割当サイズ・
  FileId・リンク数の取得だけがハンドルを開いていました。実験版は同じ
  1 ハンドルに `FileBasicInfo` / `FileStandardInfo` /
  `BY_HANDLE_FILE_INFORMATION` の問い合わせを追加した分だけ遅くなりました。
- 未実施: cold cache、Defender 除外。
- 制限: これ以上の短縮にはファイル単位のハンドルを避ける必要があります。
  例えば `NtQueryDirectoryFile` + `FileIdBothDirectoryInfo` で列挙時に
  FileId・サイズ・割当サイズをまとめて取得する方式が候補ですが、ntdll の
  unsafe 実装と再解析ポイントの扱いを含む別プロジェクトです。
- Logs: not committed (under `%TEMP%\dskr-bench`; TSV is gitignored).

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
