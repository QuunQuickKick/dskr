# dskr Benchmarks

Reference performance data and instructions for reproducing it. For user-facing
usage, see [README.md](README.md) and [USAGE.md](USAGE.md). For how sizes are
counted, see [ACCURACY.md](ACCURACY.md).

> Japanese: [BENCHMARKS.ja.md](BENCHMARKS.ja.md)

Results depend on hardware, filesystem, cache state, and the tools compared.
Treat them as reference values measured under the same conditions, not as a
declaration of a winner.

## Summary

| Environment | Result |
|---|---|
| WSL2 (ext4, 12 threads) | 30,538 files / 1.6 s (`du -s` in the same environment: 6.2 s) |
| 1,000,000 empty files (warm cache, Linux) | dskr about 0.49 s / max RSS about 148 MiB / cancel response about 6 ms (`du -s` about 1.16 s) |
| 100,000 hidden files (warm cache, Linux) | dskr 0.6.0 about 0.095 s / max RSS about 20.7 MiB; `--exclude-hidden` about 0.070 s / 4.0 MiB |
| Load preset `low` | Threads reduced to CPU/4 (max 8). Rate limit is 2,000 entries/s on networks only |

## Comparison run on 2026-11-29

Conditions: Linux WSL2 / Intel Core i5-11400H / `/dev/sdd` / warm cache /
median of 3 runs / 100 or 1,000 files per directory / depth 2 / no hard links.
The dskr version at measurement was `0.5.3` (`ca58e6a`), gdu `5.25.0`, dua
`3.0.3`, ncdu `1.22`, du (GNU coreutils) `9.7`.

| Data | Tool | wall (ms) | max RSS (MiB) | CPU (s) |
|---|---|---:|---:|---:|
| 10,000 × 1 KiB | dskr | 61 | 5.5 | 0.02 |
| | du | 21 | 2.1 | 0.00 |
| | gdu | 42 | 8.7 | 0.01 |
| | dua | 42 | 3.7 | 0.08 |
| | ncdu | 21 | 2.5 | 0.00 |
| 100,000 × 1 KiB | dskr | 88 | 18.8 | 0.28 |
| | du | 120 | 2.4 | 0.09 |
| | gdu | 75 | 63.7 | 0.35 |
| | dua | 368 | 4.3 | 1.01 |
| | ncdu | 135 | 2.6 | 0.09 |
| 1,000,000 × 0 B | dskr | 491 | 148.2 | 2.73 |
| | du | 1,162 | 2.6 | 1.12 |
| | gdu | 435 | 582.7 | 3.57 |
| | dua | 4,322 | 4.2 | 10.89 |
| | ncdu | 1,168 | 2.5 | 1.14 |

dskr cancel response (from SIGINT to exit): 10k 4 ms / 100k 3 ms / 1M 6 ms
(SIGINT sent after 20 ms / 30 ms / 100 ms). JSON output for 1M took 478 ms and
CSV 563 ms (median of 5 runs).

## Hidden entries (0.6.0)

Conditions: Linux WSL2 / Intel Core i5-11400H / `/dev/sdd` / warm cache /
median of 3 runs / 100,000 × 0 B / 1,000 files per directory / depth 2 /
all files dot-prefixed / no hard links. dskr `0.6.0` (`9d806d6`).

| Case | wall (ms) | max RSS (MiB) | CPU (s) |
|---|---:|---:|---:|
| Default (hidden entries included) | 95 | 20.7 | 0.30 |
| `--exclude-hidden` | 70 | 4.0 | 0.17 |

This is a worst-case tree where every file is hidden. Counting hidden entries
costs about the same as counting visible entries; `--exclude-hidden` avoids
scanning them entirely. Results depend on the environment; treat them as
reference values.

## CSV path-building change

The CSV path-building change reused a buffer. Before the change, `src/report.rs`
at `814e04f` was used; everything else was the same as the after code. The
after code is `6afd5b9`. WSL2 / Intel Core i5-11400H / ext4 (`/dev/sdd`) / warm
cache / `--format csv --output /dev/null` / median of 5 runs. Rust 1.100.0,
`cargo build --release --locked` (`lto = "thin"`, `codegen-units = 1`,
`strip = "debuginfo"`).

| Data | Directories | Files | CSV rows | Before wall / max RSS | After wall / max RSS | Diff |
|---|---:|---:|---:|---:|---:|---:|
| Depth 1,000 | 1,000 (excluding root) | 10,000 | 11,002 | 135.8 ms / 5.95 MiB | 124.0 ms / 5.90 MiB | -8.7% |
| Flat | 1,000 | 100,000 | 101,002 | 92.2 ms / 17.75 MiB | 90.1 ms / 17.70 MiB | -2.2% |
| Flat | 1,000 | 1,000,000 | 1,001,002 | 625.5 ms / 147.42 MiB | 589.2 ms / 147.34 MiB | -5.8% |

The CSV content was confirmed to be byte-identical before and after when a
100,000-file fixture was output with `--threads 1`.

## Scan performance with identity collection

Scan performance including the `--allow-delete` identity collection was also
compared in a working tree with the Phase 1 changes. `scan::run` was called
directly with `want_identity = true`, 12 threads, median of 5 runs; max RSS was
taken from `ru_maxrss` of `wait4`. Identities were obtained for all nodes on the
local filesystem.

| Data | Before wall / max RSS | After wall / max RSS | Diff |
|---|---:|---:|---:|
| 100,000 files | 57.8 ms / 18.51 MiB | 57.5 ms / 18.43 MiB | -0.4% |
| 1,000,000 files | 305.9 ms / 162.88 MiB | 306.8 ms / 162.66 MiB | +0.3% |

The after result for 1,000,000 files varied between 305.8 and 363.6 ms; the
median was used. The additional `statfs` happens only for the root and for new
`st_dev` values, so it is within measurement noise on ordinary local trees.

## Running benchmarks

A script for measuring wall time / max RSS / CPU / I/O with reproducible
fixtures is included.

```sh
cargo build --release
scripts/bench.sh
```

By default it creates 10,000 / 100,000 files and measures each case 3 times.
`du -s` is also run for comparison.

```sh
# Measure large data (watch disk usage)
BENCH_SIZES="1000000" BENCH_FILES_PER_DIR=1000 scripts/bench.sh

# Send SIGINT after 100 ms and measure cancel response
BENCH_SIZES="1000000" BENCH_CANCEL_AFTER_MS=100 scripts/bench.sh

# Compare gdu / dua / ncdu (only those installed)
BENCH_TOOLS="gdu dua ncdu" scripts/bench.sh

# Hidden-heavy tree (compare default vs --exclude-hidden)
BENCH_SIZES="100000" BENCH_HIDDEN_RATIO=100 scripts/bench.sh
BENCH_SIZES="100000" BENCH_HIDDEN_RATIO=100 BENCH_DSKR_ARGS="--exclude-hidden" scripts/bench.sh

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
| `BENCH_KEEP` | `1` | Keep fixtures |
| `BENCH_DROP_CACHES` | `0` | Drop the Linux page cache (root) |
| `BENCH_DU` | `1` | Also measure `du -s` |
| `BENCH_CANCEL_AFTER_MS` | `0` | Send SIGINT after the given milliseconds and measure cancel response |
| `BENCH_HIDDEN_RATIO` | `0` | Percentage of files per directory to make dot-prefixed (0-100) |
| `BENCH_DSKR_ARGS` | empty | Extra arguments for dskr (for example `--exclude-hidden`) |
| `BENCH_TOOLS` | empty | External tools to compare (`gdu dua ncdu`) |
| `BENCH_GDU_CMD` | `gdu -n` | gdu command |
| `BENCH_DUA_CMD` | `dua aggregate` | dua command |
| `BENCH_NCDU_CMD` | `ncdu -o` | ncdu non-interactive command |

Output is TSV. Leading `#` comments record OS, CPU, threads, memory, storage,
filesystem, cache state, fixture shape (depth, empty-file ratio, hidden ratio,
hard links), and the dskr version, arguments, and commit. On Linux, RSS and I/O are read from `/proc`;
on macOS, RSS/CPU come from `ps` (I/O is not supported). On Windows, run it in
an environment with bash such as WSL. The `wall_ms` of `-cancel` rows is the
time from sending SIGINT to exit.

gdu / dua / ncdu are not bundled and are never installed automatically. Only
user-installed executables are called optionally; missing tools are skipped.
Treat the results as reference values under the same conditions and do not
declare a winner.

## Notes

- Cold cache requires root privileges and was not tested. Run
  `sudo env BENCH_DROP_CACHES=1 scripts/bench.sh` to do it.
- Each tool's default size metric differs. dskr has both allocated and logical;
  du / gdu / dua / ncdu default to allocated size. dua uses `-A` and ncdu uses
  `--apparent-size` for apparent size.
- ncdu includes scan and export generation; gdu / dua include list output. dskr
  includes JSON / CSV output. Do not declare a winner; use these as reference
  values measured under the same conditions.
- Since 0.6.0, dskr includes hidden entries by default. Set
  `BENCH_HIDDEN_RATIO=100` to create a hidden-heavy tree, and
  `BENCH_DSKR_ARGS="--exclude-hidden"` to measure the old behavior.
- On native SSD environments dskr is even faster thanks to parallel `stat`. The
  bottleneck is disk metadata I/O, not CPU.
- Results depend on the environment. When comparing, use the same hardware, the
  same file layout, and the same cache state.

## Related documents

- [README.md](README.md): overview and quick start
- [USAGE.md](USAGE.md): detailed usage and options
- [ACCURACY.md](ACCURACY.md): measurement specification
- [DEVELOPMENT.md](DEVELOPMENT.md): build, test, and release
- [CHANGELOG.md](CHANGELOG.md): release history (Japanese)
