# dskr Benchmarks

Reference performance data and instructions for reproducing it. For user-facing
usage, see [README.md](README.md) and [USAGE.md](USAGE.md). For how sizes are
counted, see [ACCURACY.md](ACCURACY.md).

> Japanese: [BENCHMARKS.ja.md](BENCHMARKS.ja.md)

Each measurement records its date, environment, and tool versions. Values are
environment-dependent.

## Summary

| Date | Data | Result |
|---|---|---|
| 2026-12-12 | 1,000,000 files, 0 B and 1 KiB (warm cache, Linux ext4, static musl) | dskr 0.7.4: 763–795 ms / 85 MiB / cancel 6 ms; gdu 0.39–0.40 s / 623–629 MiB; du 1.04–1.15 s; ncdu 1.09–1.23 s; dua 4.06–4.36 s; local glibc build: 316 ms |
| 2026-12-12 | 100,000 hidden files (warm cache, Linux ext4, static musl) | dskr 0.7.4: 86 ms / 10.3 MiB; `--exclude-hidden`: 19 ms / 2.6 MiB |
| 2026-12-11 | 7 filesystems on loop images (1,000–10,000 files) | dskr 0.7.1: 63–75 ms at 10k on vfat/exFAT/XFS/Btrfs; ntfs-3g 777 ms |

## Comparison run on 2026-12-12 (v0.7.4)

Conditions: Linux WSL2 / kernel `6.18.58.1-microsoft-standard-WSL2` /
Intel Core i5-11400H / 12 threads / 15.5 GiB / ext4 (`/dev/sdd`) /
warm cache / median of 5 runs / 100 or 1,000 files per directory / depth 2 /
no hard links. The shipped Linux artifact is a static musl release
(`dskr-0.7.4-linux-x86_64.tar.gz`); verify the attached `.sha256`.
A local glibc build of the same commit measured 47 ms at 100,000 files and
316 ms at 1,000,000 files. Tools: gdu `5.25.0`, dua `3.0.3`, ncdu `1.22`,
du (GNU coreutils) `9.7`.

| Data | Tool | wall (ms) | max RSS (MiB) | CPU (s) |
|---|---|---:|---:|---:|
| 10,000 × 1 KiB | dskr | 23 | 2.0 | 0.02 |
| | du | 22 | 2.1 | 0.00 |
| | gdu | 43 | 8.7 | 0.02 |
| | dua | 43 | 3.7 | 0.08 |
| | ncdu | 21 | 2.4 | 0.00 |
| 100,000 × 1 KiB | dskr | 105 | 9.5 | 0.27 |
| | du | 102 | 2.3 | 0.07 |
| | gdu | 75 | 59.1 | 0.34 |
| | dua | 389 | 4.3 | 1.02 |
| | ncdu | 120 | 2.6 | 0.09 |
| 1,000,000 × 0 B | dskr | 763 | 85.4 | 2.67 |
| | du | 1,043 | 2.6 | 1.00 |
| | gdu | 392 | 622.7 | 3.58 |
| | dua | 4,061 | 4.2 | 10.69 |
| | ncdu | 1,093 | 2.6 | 1.06 |
| 1,000,000 × 1 KiB | dskr | 795 | 85.1 | 2.85 |
| | du | 1,154 | 2.6 | 1.11 |
| | gdu | 404 | 628.5 | 3.50 |
| | dua | 4,359 | 4.2 | 10.75 |
| | ncdu | 1,227 | 2.6 | 1.18 |

At 1,000,000 files gdu has the lowest wall time but keeps the whole tree in
memory (about 623–629 MiB max RSS). dua is about 5× slower than dskr and uses
the most CPU time (10.7 s over a 4.1–4.4 s wall time); ncdu and du are close to
each other. dskr stays below 100 MiB while being about 1.4× faster than du and
about 2× slower than gdu.

The 0 B fixture isolates metadata overhead, and the 1 KiB fixture adds data
blocks. Moving from 0 B to 1 KiB slows every tool by roughly 3–12 %, but the
ranking does not change. The [Running benchmarks](#running-benchmarks) section
shows both commands.

dskr cancel response (from SIGINT to exit): 10k 1 ms / 100k 1 ms / 1M 6 ms
(SIGINT sent after 20 ms / 30 ms / 100 ms).

Hidden files: 100,000 × 0 B, 1,000 files per directory, all dot-prefixed.

| Case | wall (ms) | max RSS (MiB) | CPU (s) |
|---|---:|---:|---:|
| Default (hidden files included) | 86 | 10.3 | 0.25 |
| `--exclude-hidden` | 19 | 2.6 | 0.00 |

## Filesystem comparison on 2026-12-11 (v0.7.1, WSL2 loop)

Conditions: same host and dskr `0.7.1` release / loop images on ext4 /
warm cache / median of 3 runs / 1,000, 5,000, and 10,000 × 1 KiB / 100 files
per directory / depth 2 / no hard links. Mount options below omit `uid=` and
`gid=`. This section was not re-run for 0.7.4; it is retained as historical
data.

| Mount | fstype | cluster | image | notable mount options |
|---|---|---:|---:|---|
| `fat32-4k` | vfat | 4 KiB | 1 GiB | `fmask=0022,dmask=0022,iocharset=utf8` |
| `fat32-32k` | vfat | 32 KiB | 3 GiB | same as above |
| `exfat-4k` | exFAT | 4 KiB | 1 GiB | `fmask=0022,dmask=0022,iocharset=utf8` |
| `exfat-64k` | exFAT | 64 KiB | 2 GiB | same as above |
| `xfs` | XFS | 4 KiB | 1 GiB | `inode64,logbufs=8,logbsize=32k,noquota` |
| `btrfs` | Btrfs | 4 KiB | 2 GiB | `discard=async,space_cache=v2` |
| `ntfs-fuse` | ntfs-3g (FUSE) | 4 KiB | 1 GiB | `default_permissions,allow_other,blksize=4096` |

| Mount | dskr 1k | dskr 5k | dskr 10k | du 1k | du 5k | du 10k | 10k RSS (MiB) | 10k CPU (s) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `fat32-4k` | 66 | 68 | 70 | 22 | 22 | 22 | 2.3 | 0.24 |
| `fat32-32k` | 64 | 70 | 70 | 22 | 22 | 22 | 2.3 | 0.23 |
| `exfat-4k` | 64 | 72 | 73 | 22 | 43 | 40 | 2.3 | 0.30 |
| `exfat-64k` | 67 | 73 | 75 | 22 | 43 | 42 | 2.3 | 0.31 |
| `xfs` | 64 | 69 | 70 | 17 | 18 | 22 | 2.3 | 0.23 |
| `btrfs` | 63 | 65 | 68 | 17 | 19 | 22 | 2.3 | 0.24 |
| `ntfs-fuse` | 118 | 420 | 777 | 101 | 439 | 1,262 | 2.4 | 0.25 |

At these sizes dskr wall time is dominated by startup and syscall overhead;
vfat, exFAT, XFS, and Btrfs are close. ntfs-3g (FUSE) is clearly slower, and
`du -s` is slower than dskr at 10,000 files on ntfs-3g. Allocated size differs
by filesystem because vfat/exFAT round to the cluster; these tables measure
time, not size.

## Running benchmarks

A script for measuring wall time / max RSS / CPU / I/O with reproducible
fixtures is included.

```sh
cargo build --release
scripts/bench.sh
```

By default it creates 10,000 / 100,000 files and measures each case 3 times.
`du -s` is also run, and installed gdu / dua / ncdu are compared when present.
After the TSV rows, a median summary for each case is printed to stderr.

```sh
# Measure large data with the same cross-tool comparison (watch disk usage)
BENCH_SIZES="1000000" BENCH_FILES_PER_DIR=1000 BENCH_FILE_SIZE=0 \
    BENCH_TOOLS="gdu dua ncdu" scripts/bench.sh

# Data-bearing 1M tree (about 1 GiB) instead of empty files
BENCH_SIZES="1000000" BENCH_FILES_PER_DIR=1000 BENCH_FILE_SIZE=1024 \
    BENCH_TOOLS="gdu dua ncdu" scripts/bench.sh

# Send SIGINT after 100 ms and measure cancel response
BENCH_SIZES="1000000" BENCH_FILES_PER_DIR=1000 BENCH_FILE_SIZE=0 \
    BENCH_CANCEL_AFTER_MS=100 scripts/bench.sh

# Compare only dskr and du (the default also tries installed gdu / dua / ncdu)
BENCH_TOOLS="" scripts/bench.sh

# Fail instead of silently skipping tools or failed measurements
BENCH_STRICT=1 BENCH_TOOLS="gdu dua ncdu" scripts/bench.sh

# Measure another dskr output format
BENCH_DSKR_FORMAT=csv scripts/bench.sh

# Hidden-heavy tree (compare default vs --exclude-hidden)
BENCH_SIZES="100000" BENCH_FILE_SIZE=0 BENCH_HIDDEN_RATIO=100 scripts/bench.sh
BENCH_SIZES="100000" BENCH_FILE_SIZE=0 BENCH_HIDDEN_RATIO=100 \
    BENCH_DSKR_ARGS="--exclude-hidden" scripts/bench.sh

# Remove fixtures / measure with cold cache
BENCH_KEEP=0 scripts/bench.sh
sudo env BENCH_DROP_CACHES=1 scripts/bench.sh
```

Main environment variables:

| Variable | Default | Meaning |
|---|---|---|
| `BENCH_SIZES` | `10000 100000` | List of file counts |
| `BENCH_FILES_PER_DIR` | `100` | Files per folder |
| `BENCH_FILE_SIZE` | `1024` | Size of each file (bytes) |
| `BENCH_REPEATS` | `3` | Number of measurements |
| `BENCH_WARMUP` | `1` | Warm-up runs |
| `BENCH_BASE` | `$TMPDIR/dskr-bench` | Fixture location |
| `BENCH_DISPLAY_BASE` | derived from `BENCH_BASE` | Path shown in metadata (use `<mount>/dskr-bench` for mounts) |
| `BENCH_KEEP` | `1` | Keep fixtures |
| `BENCH_DROP_CACHES` | `0` | Drop the Linux page cache (root) |
| `BENCH_DU` | `1` | Also measure `du -s` |
| `BENCH_CANCEL_AFTER_MS` | `0` | Send SIGINT after the given milliseconds and measure cancel response |
| `BENCH_HIDDEN_RATIO` | `0` | Percentage of files per directory to make dot-prefixed (0-100) |
| `BENCH_DSKR_ARGS` | empty | Extra arguments for dskr (for example `--exclude-hidden`) |
| `BENCH_DSKR_FORMAT` | `json` | Output format for dskr (`report`, `tree`, `flat`, `markdown`, `html`, `json`, `csv`) |
| `BENCH_TOOLS` | `gdu dua ncdu` | External tools to compare; missing tools are skipped. Set it to empty to compare only dskr / du |
| `BENCH_GDU_CMD` | `gdu -n` | gdu command |
| `BENCH_DUA_CMD` | `dua aggregate` | dua command |
| `BENCH_NCDU_CMD` | `ncdu -o` | ncdu non-interactive command |
| `BENCH_COMMIT` | derived for `target/` builds, otherwise unknown | Commit or tag recorded in metadata; set it when measuring release artifacts or binaries from another directory |
| `BENCH_BIN_SHA256` | auto-computed | Override the binary SHA-256 (computed with `sha256sum` or `shasum`) |
| `BENCH_STRICT` | `0` | Fail if a requested tool is missing or a measurement exits non-zero |
| `BENCH_SUMMARY` | `1` | Print the median summary to stderr after the run |

Output is TSV. Leading `#` comments record OS, CPU, threads, memory, storage,
filesystem, cache state, fixture shape (depth, empty-file ratio, hidden ratio,
hard links), and the dskr version, format, arguments, commit, and SHA-256.
On Linux, RSS and I/O are read from `/proc`; on macOS, RSS/CPU come from `ps`
(I/O is not supported). On Windows, you can run it in an environment with bash
such as WSL, or use the native PowerShell harness `scripts\bench-windows.ps1`.
The `wall_ms` of `-cancel` rows is the time from sending SIGINT to exit.

The summary lists the median wall time, max RSS, and CPU time per case. It
excludes warm-up rows and marks cases with non-zero exit statuses. Set
`BENCH_SUMMARY=0` when only the raw TSV is needed. Set `BENCH_STRICT=1` to make
missing tools and failed measurements fatal; this is useful before recording
results. For release artifacts, set `BENCH_COMMIT` so the metadata does not
attribute the binary to the current checkout.

For benchmarks on a specific mount, the metadata can be extended with
`BENCH_LABEL`, `BENCH_FSTYPE`, `BENCH_CLUSTER_BYTES`, `BENCH_IMAGE_BYTES`,
`BENCH_MOUNT_OPTIONS`, `BENCH_SOURCE`, and `BENCH_REDACT_ROOT`. `BENCH_BIN_SHA256`
overrides the auto-computed SHA-256. `uid=` / `gid=` values and loop device
names are replaced with placeholders in the output. The local loop-filesystem harness in
`local/linux-fs/` uses these fields; it is not part of the package.

gdu / dua / ncdu are not bundled and are never installed automatically. The
script tries the user-installed executables by default; missing tools are
skipped unless `BENCH_STRICT=1` is set. Set `BENCH_TOOLS=` to disable them. A
run with a size of 1,000,000 or more and an empty `BENCH_TOOLS` prints a hint,
so large-data results do not silently lack cross-tool numbers.

## Windows (PowerShell)

For native Windows measurements, use `scripts\bench-windows.ps1`. It creates
empty-file fixtures and measures wall time, peak working set, and CPU time.

```powershell
cargo build --release --locked
scripts\bench-windows.ps1 -CreateOnly -Sizes 100000,1000000
scripts\bench-windows.ps1 -Bin <baseline>.exe,<improved>.exe `
    -Label baseline,improved -Sizes 100000,1000000
```

When several `-Bin` values are given, they run in order within each repetition
(interleaved A/B). The TSV output records OS, CPU, threads, memory, filesystem,
Defender state, and each binary's version and SHA-256 as `#` comments. Absolute
paths are not printed. It runs the warmup and then the requested number of
repetitions (default 5) and prints medians. Cold cache and Defender exclusions
are not automated.

## Notes

- Cold cache requires root privileges and was not tested. Run
  `sudo env BENCH_DROP_CACHES=1 scripts/bench.sh` to do it.
- Each tool's default size metric differs. dskr has both allocated and logical;
  du / gdu / dua / ncdu default to allocated size. dua uses `-A` and ncdu uses
  `--apparent-size` for apparent size.
- ncdu includes scan and export generation; gdu / dua include list output. dskr
  includes JSON / CSV output.
- `BENCH_TOOLS` defaults to `gdu dua ncdu`; installed tools are compared and
  missing ones are skipped. Set it explicitly for every size you report, and do
  not leave it empty unless you intend to compare only dskr / du.
- `BENCH_FILE_SIZE=0` measures metadata overhead with empty files. Use the
  default `1024`, or another non-zero size, for data-bearing trees; keep the
  file size and layout identical when comparing.
- The external tools have different resource profiles at 1,000,000 files: gdu
  keeps the full tree in memory (about 623 MiB in the 0 B run), ncdu writes an
  export file to the temporary directory, and dua uses multiple threads and
  much more CPU (about 10.7 s CPU for a 4.06 s wall time). Record max RSS and
  CPU alongside wall time instead of comparing wall time alone.
- dskr includes hidden files by default. Set
  `BENCH_HIDDEN_RATIO=100` to create a hidden-heavy tree, and
  `BENCH_DSKR_ARGS="--exclude-hidden"` to exclude hidden files.
- When comparing, use the same hardware, file layout, and cache state.

## Related documents

- [README.md](README.md): overview and quick start
- [USAGE.md](USAGE.md): detailed usage and options
- [ACCURACY.md](ACCURACY.md): measurement specification
- [DEVELOPMENT.md](DEVELOPMENT.md): build, test, and release
- [CHANGELOG.md](CHANGELOG.md): release history (Japanese)
