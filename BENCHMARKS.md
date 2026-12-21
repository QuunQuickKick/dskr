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
| 2026-12-21 | 1,000,000 files, 0 B and 1 KiB (warm cache, Linux ext4, static musl) | dskr 0.7.10: 271–341 ms / 63.5 MiB / cancel 4 ms; gdu 395–401 ms / 622–628 MiB; du 1.03–1.12 s; ncdu 1.12–1.16 s; dua 4.10–4.16 s |
| 2026-12-21 | 100,000 hidden files (warm cache, Linux ext4, static musl) | dskr 0.7.10: 46 ms / 8.4 MiB; `--exclude-hidden`: 19 ms / 2.8 MiB |
| 2026-12-21 | 100,000 and 1,000,000 files, 0 B and 1 KiB (warm cache, Windows 11 NTFS) | dskr 0.7.10: 45–141 ms / 4.5–92.2 MiB; gdu 6.0.0: 91–261 ms / 29.2–34.3 MiB; dua 3.1.1: 46–139 ms / 16.0–70.6 MiB |
| 2026-12-21 | 7 filesystems × 6 fixture patterns (1,000–10,000 files) | dskr 0.7.10: 22–43 ms at 10k on vfat/exFAT/XFS/Btrfs (1 KiB), ntfs-3g 347 ms; on ntfs-3g dua 597 ms, gdu 898 ms, du 1,255 ms |
| 2026-12-21 | 10,000 × 16 KiB, 50% reflinks (warm cache, Linux Btrfs loop) | dskr 0.7.10: report plain 21 ms / `--shared-blocks` 42 ms (RSS 2.9 → 5.7 MiB); JSON 23 → 45–46 ms |
| 2026-12-21 | 10,000 × 16 KiB (warm cache, Linux ext4, static musl) | dskr 0.7.10: report plain 20 ms / `--shared-blocks` 24 ms; JSON 22–23 ms; RSS 2.8–2.9 MiB |
| 2026-12-12 | 1,000,000 files, 0 B and 1 KiB (warm cache, Linux ext4, static musl) | dskr 0.7.4: 763–795 ms / 85 MiB / cancel 6 ms; gdu 0.39–0.40 s / 623–629 MiB; du 1.04–1.15 s; ncdu 1.09–1.23 s; dua 4.06–4.36 s; local glibc build: 316 ms |
| 2026-12-12 | 100,000 hidden files (warm cache, Linux ext4, static musl) | dskr 0.7.4: 86 ms / 10.3 MiB; `--exclude-hidden`: 19 ms / 2.6 MiB |
| 2026-12-13 | 7 filesystems × 6 fixture patterns (1,000–10,000 files) | dskr 0.7.4: 23–47 ms at 10k on vfat/exFAT/XFS/Btrfs (1 KiB); ntfs-3g 752 ms; on ntfs-3g dua 577 ms, gdu 921 ms, du 1,266 ms |
| 2026-12-13 | 1,000,000 files, 0 B (warm cache, Windows 11 NTFS) | dskr 0.7.4: 14.3 s / 96 MiB; gdu 6.0.0: 249 ms / 35 MiB; dua 3.1.1: 126 ms / 69 MiB |
| 2026-12-13 | 1,000,000 files, 0 B and 1 KiB (Windows 11 NTFS, dskr 0.7.5 native directory enumeration) | dskr 0.7.5: 409 ms / 99 MiB (0 B), 442 ms / 122 MiB (1 KiB); gdu 6.0.0: 248–250 ms / 34–35 MiB; dua 3.1.1: 125 ms / 70 MiB |
| 2026-12-13 | 10,000 × 16 KiB (warm cache, Linux ext4) | dskr 0.7.6: plain 23 ms / 1.9 MiB; `--shared-blocks` 23 ms / 1.9 MiB; `--metric shared-once` 23 ms / 1.9 MiB |

## Comparison run on 2026-12-21 (v0.7.10)

Conditions: Linux WSL2 / kernel `6.18.58.1-microsoft-standard-WSL2` /
Intel Core i5-11400H / 12 threads / 15.5 GiB / ext4 (`/dev/sdd`, 4096-byte
block) / warm cache / median of 5 runs / 1,000 files per directory / depth 2 /
no hard links. The release artifact is the static musl
`dskr-0.7.10-linux-x86_64.tar.gz` (archive SHA-256
`743ecd898f80231282805cc3b6ca13dc95df0de701b66a5f10f9b1165bdd1649`;
binary SHA-256
`284c207b52c54b20c58be48722e2d2a9541b7ef1e6367685b69d16f0bafbe60f`); verify
the attached `.sha256`. The default JSON output is compared with gdu `5.25.0`,
dua `3.0.3`, ncdu `1.22`, and du (GNU coreutils) `9.7`.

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

At 1,000,000 files dskr has the lowest wall time in this run (271–341 ms) and
uses far less memory than gdu (63.5 MiB vs 622–628 MiB). Compared with the
v0.7.4 table below, dskr at 100,000 × 1 KiB dropped from 105 ms to 49 ms and at
1,000,000 files from 763–795 ms / about 85 MiB to 271–341 ms / 63.5 MiB; gdu,
du, dua, and ncdu remain in the same ranges.

dskr cancel response at 1,000,000 × 0 B (from SIGINT sent after 100 ms to
exit, one run): 4 ms.

Hidden files: 100,000 × 0 B, 1,000 files per directory, all dot-prefixed,
default JSON output, median of 5 runs.

| Case | wall (ms) | max RSS (MiB) | CPU (s) |
|---|---:|---:|---:|
| Default (hidden files included) | 46 | 8.4 | 0.07 |
| `--exclude-hidden` | 19 | 2.8 | 0.00 |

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

## Filesystem comparison on 2026-12-21 (v0.7.10, WSL2 loop)

Conditions: same host as the v0.7.10 comparison and the
`dskr-0.7.10-linux-x86_64.tar.gz` release (archive SHA-256
`743ecd898f80231282805cc3b6ca13dc95df0de701b66a5f10f9b1165bdd1649`;
static musl binary SHA-256
`284c207b52c54b20c58be48722e2d2a9541b7ef1e6367685b69d16f0bafbe60f`) / loop
images on ext4 / warm cache / sync before each pattern / median of 3 runs /
1,000, 5,000, and 10,000 files / depth 2. Tools: dskr, du, gdu `5.25.0`, dua
`3.0.3`, ncdu `1.22`. Mount options below omit `uid=` and `gid=`. The full
matrix is 5 tools × 6 patterns × 3 sizes; the tool and pattern tables below use
the 10,000-file slice, and the baseline table covers 1,000 / 5,000 / 10,000.

| Pattern | File size | Layout |
|---|---:|---|
| `empty` | 0 B | 100 files per directory |
| `small` | 1 KiB | 100 files per directory |
| `cluster` | 4 KiB | 100 files per directory |
| `hidden` | 1 KiB | 100 files per directory, all dot-prefixed |
| `wide` | 1 KiB | 1,000 files per directory |
| `hardlink` | 1 KiB | 100 files per directory, 50 % hard links |

`hardlink` runs only on XFS, Btrfs, and ntfs-3g; vfat and exFAT do not support
hard links.

| Mount | fstype | cluster | image | notable mount options |
|---|---|---:|---:|---|
| `fat32-4k` | vfat | 4 KiB | 1 GiB | `fmask=0022,dmask=0022,iocharset=utf8` |
| `fat32-32k` | vfat | 32 KiB | 3 GiB | same as above |
| `exfat-4k` | exFAT | 4 KiB | 1 GiB | `fmask=0022,dmask=0022,iocharset=utf8` |
| `exfat-64k` | exFAT | 64 KiB | 2 GiB | same as above |
| `xfs` | XFS | 4 KiB | 1 GiB | `inode64,logbufs=8,logbsize=32k,noquota` |
| `btrfs` | Btrfs | 4 KiB | 2 GiB | `discard=async,space_cache=v2` |
| `ntfs-fuse` | ntfs-3g (FUSE) | 4 KiB | 1 GiB | `default_permissions,allow_other,blksize=4096` |

Baseline (`small`, 1 KiB):

| Mount | dskr 1k | dskr 5k | dskr 10k | du 1k | du 5k | du 10k | 10k RSS (MiB) | 10k CPU (s) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `fat32-4k` | 22 | 29 | 26 | 21 | 22 | 22 | 2.8 | 0.07 |
| `fat32-32k` | 23 | 29 | 27 | 21 | 22 | 21 | 2.7 | 0.07 |
| `exfat-4k` | 25 | 47 | 42 | 21 | 41 | 39 | 2.4 | 0.08 |
| `exfat-64k` | 25 | 50 | 43 | 21 | 57 | 41 | 2.8 | 0.03 |
| `xfs` | 18 | 20 | 22 | 17 | 17 | 21 | 2.9 | 0.02 |
| `btrfs` | 18 | 19 | 23 | 17 | 18 | 21 | 2.7 | 0.02 |
| `ntfs-fuse` | 40 | 175 | 347 | 98 | 457 | 1,255 | 3.6 | 0.09 |

### Tools by pattern (10,000 files, wall ms)

`empty` (0 B):

| Mount | dskr | du | gdu | dua | ncdu |
|---|---:|---:|---:|---:|---:|
| `fat32-4k` | 26 | 22 | 43 | 45 | 23 |
| `fat32-32k` | 26 | 22 | 50 | 45 | 22 |
| `exfat-4k` | 33 | 40 | 66 | 66 | 42 |
| `exfat-64k` | 40 | 41 | 59 | 62 | 41 |
| `xfs` | 20 | 24 | 46 | 65 | 22 |
| `btrfs` | 20 | 21 | 42 | 43 | 21 |
| `ntfs-fuse` | 349 | 1,253 | 915 | 582 | 1,271 |

`small` (1 KiB):

| Mount | dskr | du | gdu | dua | ncdu |
|---|---:|---:|---:|---:|---:|
| `fat32-4k` | 26 | 22 | 48 | 45 | 21 |
| `fat32-32k` | 27 | 21 | 42 | 44 | 21 |
| `exfat-4k` | 42 | 39 | 58 | 62 | 41 |
| `exfat-64k` | 43 | 41 | 63 | 65 | 41 |
| `xfs` | 22 | 21 | 42 | 42 | 21 |
| `btrfs` | 23 | 21 | 43 | 42 | 21 |
| `ntfs-fuse` | 347 | 1,255 | 898 | 597 | 1,268 |

`cluster` (4 KiB):

| Mount | dskr | du | gdu | dua | ncdu |
|---|---:|---:|---:|---:|---:|
| `fat32-4k` | 26 | 21 | 43 | 47 | 21 |
| `fat32-32k` | 27 | 22 | 46 | 45 | 21 |
| `exfat-4k` | 35 | 39 | 62 | 63 | 40 |
| `exfat-64k` | 41 | 41 | 66 | 64 | 41 |
| `xfs` | 23 | 21 | 42 | 42 | 21 |
| `btrfs` | 23 | 21 | 43 | 42 | 21 |
| `ntfs-fuse` | 348 | 1,257 | 920 | 582 | 1,277 |

`hidden` (1 KiB, all dot-prefixed):

| Mount | dskr | du | gdu | dua | ncdu |
|---|---:|---:|---:|---:|---:|
| `fat32-4k` | 26 | 22 | 42 | 45 | 21 |
| `fat32-32k` | 27 | 21 | 42 | 43 | 22 |
| `exfat-4k` | 33 | 39 | 64 | 63 | 41 |
| `exfat-64k` | 43 | 42 | 64 | 65 | 42 |
| `xfs` | 22 | 21 | 43 | 44 | 21 |
| `btrfs` | 23 | 21 | 43 | 43 | 21 |
| `ntfs-fuse` | 349 | 1,256 | 916 | 598 | 1,275 |

`wide` (1 KiB, 1,000 files/dir):

| Mount | dskr | du | gdu | dua | ncdu |
|---|---:|---:|---:|---:|---:|
| `fat32-4k` | 25 | 22 | 42 | 47 | 21 |
| `fat32-32k` | 27 | 22 | 42 | 46 | 21 |
| `exfat-4k` | 27 | 38 | 60 | 49 | 37 |
| `exfat-64k` | 27 | 22 | 46 | 45 | 37 |
| `xfs` | 23 | 21 | 42 | 43 | 21 |
| `btrfs` | 23 | 21 | 43 | 42 | 21 |
| `ntfs-fuse` | 346 | 1,236 | 836 | 559 | 1,238 |

`hardlink` (1 KiB, 50 % hard links; XFS / Btrfs / ntfs-3g only):

| Mount | dskr | du | gdu | dua | ncdu |
|---|---:|---:|---:|---:|---:|
| `fat32-4k` | — | — | — | — | — |
| `fat32-32k` | — | — | — | — | — |
| `exfat-4k` | — | — | — | — | — |
| `exfat-64k` | — | — | — | — | — |
| `xfs` | 22 | 21 | 42 | 44 | 21 |
| `btrfs` | 23 | 21 | 43 | 43 | 21 |
| `ntfs-fuse` | 353 | 1,261 | 917 | 583 | 1,283 |

On the 1 KiB `small` baseline, dskr takes 22–43 ms at 10,000 files on
vfat/exFAT/XFS/Btrfs and 347 ms on ntfs-3g. The v0.7.4 run measured 23–47 ms
and 752 ms; dskr on ntfs-3g is about 2.2× faster, while the kernel
filesystems are similar or slightly faster.

Across all patterns, the tool ordering on vfat/exFAT/XFS/Btrfs is stable:
dskr, du, and ncdu are close (20–42 ms), while gdu and dua are slower
(42–66 ms). On ntfs-3g, dskr is now fastest (346–353 ms), ahead of dua
(559–598 ms), gdu (836–920 ms), and du / ncdu (about 1.24–1.28 s). The v0.7.4
run had dua fastest (553–599 ms) with dskr at 752–792 ms; dskr improved about
2.2× while the external tools stayed in the same ranges. Outside ntfs-3g the
pattern has little effect on dskr; on ntfs-3g, hidden files (349 ms) and
hardlink (353 ms) are close to `small` (347 ms) instead of adding a clear
penalty. Hard links are unavailable on vfat/exFAT, so those cells are omitted.
Allocated size differs by filesystem because vfat/exFAT round to the cluster;
these tables measure time, not size.

## Filesystem comparison on 2026-12-13 (v0.7.4, WSL2 loop)

Conditions: same host as the v0.7.4 comparison and the
`dskr-0.7.4-linux-x86_64.tar.gz` release / loop images on ext4 / warm cache /
median of 3 runs / 1,000, 5,000, and 10,000 files / depth 2. Tools: dskr, du,
gdu, dua, ncdu. Mount options below omit `uid=` and `gid=`. The full matrix is
5 tools × 6 patterns × 3 sizes; the tool and pattern tables below use the
10,000-file slice, and the baseline table covers 1,000 / 5,000 / 10,000.

| Pattern | File size | Layout |
|---|---:|---|
| `empty` | 0 B | 100 files per directory |
| `small` | 1 KiB | 100 files per directory |
| `cluster` | 4 KiB | 100 files per directory |
| `hidden` | 1 KiB | 100 files per directory, all dot-prefixed |
| `wide` | 1 KiB | 1,000 files per directory |
| `hardlink` | 1 KiB | 100 files per directory, 50 % hard links |

`hardlink` runs only on XFS, Btrfs, and ntfs-3g; vfat and exFAT do not support
hard links.

| Mount | fstype | cluster | image | notable mount options |
|---|---|---:|---:|---|
| `fat32-4k` | vfat | 4 KiB | 1 GiB | `fmask=0022,dmask=0022,iocharset=utf8` |
| `fat32-32k` | vfat | 32 KiB | 3 GiB | same as above |
| `exfat-4k` | exFAT | 4 KiB | 1 GiB | `fmask=0022,dmask=0022,iocharset=utf8` |
| `exfat-64k` | exFAT | 64 KiB | 2 GiB | same as above |
| `xfs` | XFS | 4 KiB | 1 GiB | `inode64,logbufs=8,logbsize=32k,noquota` |
| `btrfs` | Btrfs | 4 KiB | 2 GiB | `discard=async,space_cache=v2` |
| `ntfs-fuse` | ntfs-3g (FUSE) | 4 KiB | 1 GiB | `default_permissions,allow_other,blksize=4096` |

Baseline (`small`, 1 KiB):

| Mount | dskr 1k | dskr 5k | dskr 10k | du 1k | du 5k | du 10k | 10k RSS (MiB) | 10k CPU (s) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `fat32-4k` | 23 | 32 | 27 | 22 | 22 | 22 | 1.8 | 0.08 |
| `fat32-32k` | 23 | 29 | 29 | 22 | 22 | 22 | 1.8 | 0.10 |
| `exfat-4k` | 24 | 51 | 47 | 22 | 42 | 39 | 1.4 | 0.08 |
| `exfat-64k` | 25 | 55 | 47 | 22 | 42 | 41 | 1.9 | 0.04 |
| `xfs` | 18 | 23 | 23 | 17 | 18 | 22 | 1.9 | 0.02 |
| `btrfs` | 18 | 23 | 24 | 17 | 18 | 22 | 2.0 | 0.03 |
| `ntfs-fuse` | 80 | 391 | 752 | 100 | 436 | 1,266 | 2.9 | 0.22 |

### Tools by pattern (10,000 files, wall ms)

`empty` (0 B):

| Mount | dskr | du | gdu | dua | ncdu |
|---|---:|---:|---:|---:|---:|
| `fat32-4k` | 26 | 22 | 43 | 45 | 22 |
| `fat32-32k` | 26 | 22 | 44 | 47 | 22 |
| `exfat-4k` | 43 | 39 | 64 | 63 | 39 |
| `exfat-64k` | 50 | 45 | 70 | 68 | 44 |
| `xfs` | 23 | 22 | 42 | 46 | 23 |
| `btrfs` | 23 | 21 | 43 | 43 | 21 |
| `ntfs-fuse` | 754 | 1,269 | 883 | 599 | 1,267 |

`small` (1 KiB):

| Mount | dskr | du | gdu | dua | ncdu |
|---|---:|---:|---:|---:|---:|
| `fat32-4k` | 27 | 22 | 44 | 46 | 22 |
| `fat32-32k` | 29 | 22 | 43 | 46 | 22 |
| `exfat-4k` | 47 | 39 | 64 | 66 | 40 |
| `exfat-64k` | 47 | 41 | 66 | 69 | 42 |
| `xfs` | 23 | 22 | 43 | 43 | 22 |
| `btrfs` | 24 | 22 | 44 | 44 | 21 |
| `ntfs-fuse` | 752 | 1,266 | 921 | 577 | 1,271 |

`cluster` (4 KiB):

| Mount | dskr | du | gdu | dua | ncdu |
|---|---:|---:|---:|---:|---:|
| `fat32-4k` | 27 | 23 | 44 | 48 | 22 |
| `fat32-32k` | 25 | 22 | 44 | 44 | 22 |
| `exfat-4k` | 45 | 40 | 64 | 63 | 40 |
| `exfat-64k` | 45 | 40 | 66 | 65 | 41 |
| `xfs` | 23 | 21 | 43 | 44 | 22 |
| `btrfs` | 23 | 21 | 43 | 44 | 22 |
| `ntfs-fuse` | 766 | 1,264 | 914 | 595 | 1,281 |

`hidden` (1 KiB, all dot-prefixed):

| Mount | dskr | du | gdu | dua | ncdu |
|---|---:|---:|---:|---:|---:|
| `fat32-4k` | 30 | 22 | 43 | 45 | 22 |
| `fat32-32k` | 28 | 22 | 49 | 46 | 22 |
| `exfat-4k` | 45 | 39 | 65 | 67 | 40 |
| `exfat-64k` | 46 | 43 | 66 | 67 | 42 |
| `xfs` | 23 | 22 | 43 | 43 | 21 |
| `btrfs` | 23 | 21 | 43 | 44 | 22 |
| `ntfs-fuse` | 792 | 1,276 | 919 | 579 | 1,281 |

`wide` (1 KiB, 1,000 files/dir):

| Mount | dskr | du | gdu | dua | ncdu |
|---|---:|---:|---:|---:|---:|
| `fat32-4k` | 28 | 22 | 43 | 45 | 22 |
| `fat32-32k` | 28 | 22 | 44 | 45 | 22 |
| `exfat-4k` | 49 | 39 | 70 | 47 | 39 |
| `exfat-64k` | 40 | 23 | 60 | 46 | 22 |
| `xfs` | 25 | 23 | 43 | 45 | 21 |
| `btrfs` | 23 | 21 | 43 | 43 | 22 |
| `ntfs-fuse` | 752 | 1,231 | 850 | 553 | 1,242 |

`hardlink` (1 KiB, 50 % hard links; XFS / Btrfs / ntfs-3g only):

| Mount | dskr | du | gdu | dua | ncdu |
|---|---:|---:|---:|---:|---:|
| `fat32-4k` | — | — | — | — | — |
| `fat32-32k` | — | — | — | — | — |
| `exfat-4k` | — | — | — | — | — |
| `exfat-64k` | — | — | — | — | — |
| `xfs` | 24 | 22 | 43 | 44 | 21 |
| `btrfs` | 24 | 22 | 44 | 60 | 21 |
| `ntfs-fuse` | 761 | 1,249 | 922 | 591 | 1,264 |

On the 1 KiB `small` baseline, dskr takes 23–47 ms at 10,000 files on
vfat/exFAT/XFS/Btrfs and 752 ms on ntfs-3g. The 0.7.1 run measured 63–75 ms on
the kernel filesystems; 0.7.4 is about 1.6–3× faster there.

Across all patterns, the tool ordering on vfat/exFAT/XFS/Btrfs is stable:
dskr, du, and ncdu are close (21–50 ms), while gdu and dua are slower
(42–70 ms). On ntfs-3g, dua is consistently fastest (553–599 ms), ahead of
dskr (752–792 ms); gdu is 850–922 ms, and du / ncdu are about 1.23–1.28 s.
The pattern has little effect on dskr outside ntfs-3g; hidden files add the
largest cost on ntfs-3g (792 ms), and hardlink is close to `small` (761 ms).
Hard links are unavailable on vfat/exFAT, so those cells are omitted.
Allocated size differs by filesystem because vfat/exFAT round to the cluster;
these tables measure time, not size.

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

# Hardlink-heavy tree (XFS, Btrfs, or ntfs-3g)
BENCH_SIZES="10000" BENCH_HARDLINK_RATIO=50 scripts/bench.sh

# Shared-block Btrfs harness (sudo loop image)
sudo bash scripts/bench-shared-blocks.sh

# Existing Btrfs mount / ext4-only reference
DSKR_BENCH_DIR=/mnt/btrfs bash scripts/bench-shared-blocks.sh
bash scripts/bench-shared-blocks.sh --ext4-only

# Generic interleaved A/B fixture with reflinks
BENCH_SIZES=10000 BENCH_REFLINK_RATIO=50 \
  BENCH_DSKR_VARIANTS="plain=;shared=--shared-blocks" scripts/bench.sh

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
| `BENCH_HARDLINK_RATIO` | `0` | Percentage of files per directory to create as hard links to the first file (0-100; requires a filesystem that supports hard links) |
| `BENCH_REFLINK_RATIO` | `0` | Percentage of files per directory created as reflinks of the first file (0-100; requires Btrfs/XFS reflink and `cp --reflink=always`; cannot be combined with `BENCH_HARDLINK_RATIO`) |
| `BENCH_REFLINK_REWRITE_RATIO` | `0` | Percentage of cloned files to partially rewrite (4 KiB at offset 4096; requires reflink and file size >= 8192) |
| `BENCH_DSKR_VARIANTS` | empty | Semicolon-separated `label=args` list run in rotation within each repetition (for A/B comparisons) |
| `BENCH_CASE_PREFIX` | empty | Prefix for TSV case labels |
| `BENCH_SYNC` | `0` | Run `sync` before measurement (`1`; recommended for loop images) |
| `BENCH_CREATE_ONLY` | `0` | Generate and validate fixtures, then exit (`1`) |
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
names are replaced with placeholders in the output. A local
loop-filesystem harness can consume these fields; such harnesses are not part
of the package.

gdu / dua / ncdu are not bundled and are never installed automatically. The
script tries the user-installed executables by default; missing tools are
skipped unless `BENCH_STRICT=1` is set. Set `BENCH_TOOLS=` to disable them. A
run with a size of 1,000,000 or more and an empty `BENCH_TOOLS` prints a hint,
so large-data results do not silently lack cross-tool numbers.

## Shared-block accounting (Btrfs / ext4, 2026-12-21)

`--shared-blocks` is tested and measured by `scripts/bench-shared-blocks.sh`.
The script mounts a Btrfs single-device loop image (or uses `DSKR_BENCH_DIR` /
`--existing-mount`), runs `tests/shared_blocks_btrfs`, checks exactness and
`allocated` invariance, then runs plain / `--shared-blocks` /
`--metric shared-once` in rotation on the same fixture. The Btrfs full run
requires sudo for the loop mount; `--ext4-only` runs the non-Btrfs reference
without root.

### ext4 reference

Conditions: Linux WSL2 / ext4 `/dev/sdd` / 4096-byte block / warm cache /
10,000 × 16 KiB / 100 files per directory / no clones / 5-run medians /
1 warmup / dskr 0.7.10 static musl release (`dskr-0.7.10-linux-x86_64`,
binary SHA-256
`284c207b52c54b20c58be48722e2d2a9541b7ef1e6367685b69d16f0bafbe60f`).
`report` and `json` are measured separately.

| Format | Variant | wall (ms) | max RSS (MiB) | CPU (s) |
|---|---|---:|---:|---:|
| report | plain | 20 | 2.9 | 0.00 |
| report | `--shared-blocks` | 24 | 2.8 | 0.02 |
| json | plain | 22 | 2.9 | 0.02 |
| json | `--shared-blocks` | 23 | 2.8 | 0.02 |
| json | `--metric shared-once` | 23 | 2.9 | 0.02 |

The non-sharing ext4 path does not call FIEMAP. The 0.7.10 run shows at most
4 ms wall-time difference (report 20 → 24 ms, JSON 22 → 23 ms) and median RSS
of 2.8–2.9 MiB for every variant. This confirms that the feature does not
change `allocated` / `logical` and that the record / JSON fields add little
cost at this size. RSS is sampled every 10 ms.

### Btrfs reference

The reference environment is WSL2 / Btrfs single-device loop image (2 GiB,
single-device, data profile single, no mixed groups, 4096-byte sectorsize, no
compression), warm cache, 5-run medians. The full run requires sudo:

```sh
sudo bash scripts/bench-shared-blocks.sh \
  --binary /path/to/dskr-0.7.10-linux-x86_64/dskr \
  --commit v0.7.10
```

The script aborts unless `shared_blocks_exact=true`, `baseline=false`,
`shared_once < allocated`, root/per-node consistency, and unchanged
`allocated` / `logical` are confirmed. CI's `shared-blocks-btrfs` job runs the
same smoke variant; CI numbers are not used as reference values.

Fixtures:

| Scenario | Files | Size | Clone ratio | Partial rewrite |
|---|---:|---:|---:|---:|
| small-clones | 10,000 | 16 KiB | 50% | — |
| large-clones | 8 | 64 MiB | 50% | — |
| partial-rewrite | 4 | 64 MiB | 50% | 4 KiB |

`report` measures scan overhead (plain vs shared), and `json` covers the
schema/output path (plain / shared / shared-once). Variants rotate within each
repetition to reduce order effects.

Reference run on 2026-12-21: WSL2 / kernel `6.18.58.1-microsoft-standard-WSL2`
/ 12 threads / 15.5 GiB / Btrfs 2 GiB loop image (`fs=/dev/loop0`, single
device, data profile single, no mixed groups, 4096-byte sectorsize, no
compression) / warm cache / 5-run medians / 1 warmup / dskr 0.7.10 static musl
release (`dskr-0.7.10-linux-x86_64`, binary SHA-256
`284c207b52c54b20c58be48722e2d2a9541b7ef1e6367685b69d16f0bafbe60f`).

| Scenario | Format | Variant | wall (ms) | max RSS (MiB) | CPU (s) |
|---|---|---|---:|---:|---:|
| small-clones | report | plain | 21 | 2.9 | 0.00 |
| small-clones | report | `--shared-blocks` | 42 | 5.7 | 0.05 |
| small-clones | json | plain | 23 | 2.8 | 0.02 |
| small-clones | json | `--shared-blocks` | 45 | 5.4 | 0.16 |
| small-clones | json | `--metric shared-once` | 46 | 5.4 | 0.16 |
| large-clones | report/json | plain / shared / shared-once | 17–18 | 0.0* | 0.00 |
| partial-rewrite | report/json | plain / shared / shared-once | 17–18 | 0.0* | 0.00 |

\* RSS is sampled every 10 ms. The 8-file / 4-file scans are shorter than the
sampling interval; `0.0` means below resolution, not zero memory. Their purpose
is correctness and large-extent / partial-rewrite coverage, not a resolved
performance comparison.

The meaningful overhead is the many-file case: `--shared-blocks` doubles
wall time (report 21 → 42 ms; JSON 23 → 45–46 ms) and increases CPU (report
0.00 → 0.05 s; JSON 0.02 → 0.16 s) and RSS (2.8–2.9 → 5.4–5.7 MiB) because it
calls FIEMAP per file and keeps extent ranges. The JSON path is slightly
higher than report due to the `shared_once` fields.

> CI smoke numbers are not reference values. The WSL2 run above is the
> reference; preliminary CI output only verifies the harness and exactness.

Limitations: loop image on ext4, WSL2 kernel, warm cache, no concurrent Btrfs
balance / dedupe, no XFS comparison, and no real Linux / macOS / Windows
hardware. `--metric shared-once` has the same scan cost as `--shared-blocks`;
its row measures the metric/output path.

## Windows (PowerShell)

For native Windows measurements, use `scripts\bench-windows.ps1`. It creates
empty-file fixtures and measures wall time, peak working set, and CPU time for
dskr and, when installed, gdu / dua.

```powershell
cargo build --release --locked
scripts\bench-windows.ps1 -CreateOnly -Sizes 100000,1000000
scripts\bench-windows.ps1 -Bin <baseline>.exe,<improved>.exe `
    -Label baseline,improved -Sizes 100000,1000000
scripts\bench-windows.ps1 -Sizes 1000000 -Tools gdu,dua -Strict
```

When several `-Bin` values are given, they run in order within each repetition
(interleaved A/B); gdu / dua run at the end of each repetition. gdu and dua are
looked up on `PATH` by default (`gdu -n`, `dua aggregate`) and skipped when not
found. Use `-Tools @()` to compare only dskr, `-GduCmd` / `-DuaCmd` to change
the commands, and `-Strict` to fail when a requested tool is missing or a
measurement exits non-zero. Native Windows has no standard du / ncdu, so they
are not part of this harness.

The TSV output records OS, CPU, threads, memory, filesystem, Defender state,
the fixture layout, the redacted base path, the dskr format and extra arguments,
the commit, each binary's version and SHA-256, and each tool's version as `#`
comments. Absolute paths are not printed. It runs the warmup and then the
requested number of repetitions (default 5) and prints medians; use
`-NoSummary` for TSV only. `-DskrFormat`, `-DskrArgs` (for example
`--exclude-hidden`), `-HiddenRatio`, and `-HardlinkRatio` mirror the POSIX
harness. The fixture marker is stored outside the scanned tree, and changing
the fixture parameters regenerates it. Cold cache and Defender exclusions are
not automated.

### Windows comparison on 2026-12-21 (v0.7.10)

Conditions: Windows 11 build 26300 / Intel Core i5-11400H / 12 threads /
31.7 GiB / local NTFS / warm cache / Defender real-time protection on / median
of 5 runs / 1,000 files per directory / depth 2 / no hard links. The release
artifact is `dskr-0.7.10-windows-x86_64.zip` (archive SHA-256
`8f842ce2d6115cade78a74338d4f7f9c3dcae6ec817bc814f14966a14739febe`;
binary SHA-256
`11c07d1bb297d95e7887b9c6f6852941dbd95f7e0db9bb7f631701705d4730b7`); verify
the attached `.sha256`. Tools: gdu `6.0.0`, dua `3.1.1`.

| Data | Tool | wall (ms) | peak working set (MiB) | CPU (s) |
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

Compared with the v0.7.5 table below, dskr at 1,000,000 × 0 B dropped from
409 ms / 99.1 MiB to 93 ms / 80.7 MiB, and at 1,000,000 × 1 KiB from
442 ms / 122.2 MiB to 141 ms / 92.2 MiB. At 100,000 × 0 B it dropped from 77 ms
to 46 ms. In this run dskr has the lowest wall and CPU time at 1,000,000 files;
gdu keeps the lowest peak working set. The values are environment-dependent;
do not compare them directly with the Linux tables.

### Windows comparison on 2026-12-13 (v0.7.4)

Conditions: Windows 11 Home build 26300 / Intel Core i5-11400H / 12 threads /
31.7 GiB / local NTFS / warm cache / Defender real-time protection on /
median of 5 runs / 1,000 files per directory / empty files / release artifact
`dskr-0.7.4-windows-x86_64.zip` (SHA-256 verified). Tools: gdu `6.0.0`,
dua `3.1.1` (user-installed; not bundled).

| Data | Tool | wall (ms) | peak working set (MiB) | CPU (s) |
|---|---|---:|---:|---:|
| 100,000 × 0 B | dskr | 1,492 | 20.5 | 8.83 |
| | gdu | 93 | 28.8 | 0.22 |
| | dua | 47 | 16.3 | 0.09 |
| 1,000,000 × 0 B | dskr | 14,269 | 96.4 | 90.64 |
| | gdu | 249 | 35.2 | 1.45 |
| | dua | 126 | 69.3 | 1.00 |

On Windows both external tools are much faster than dskr. dskr opens a handle
per file to read the NTFS allocated size, volume serial, and file ID, and that
dominates at 1,000,000 files. dskr's 1,000,000-file result is in the same range
as the 0.7.1 measurement (14,351 ms / 96.4 MiB / 89.11 s), so there is no
regression. gdu's peak working set (35 MiB) is far below the Linux gdu 5.25
measurement (about 623 MiB); this run used gdu 6.0.0 in non-interactive mode,
so the versions are not directly comparable. The values are
environment-dependent; do not compare them directly with the Linux tables.

### Windows native directory enumeration (2026-12-13, v0.7.5)

Same host and conditions as the comparison above: Windows 11 build 26300 /
Intel Core i5-11400H / 12 threads / 31.7 GiB / local NTFS / warm cache /
Defender real-time protection on / 5-run medians. The 1 KiB dskr 0.7.4
baseline is a 3-run re-measure. dskr 0.7.5 enumerates local NTFS
directories with `GetFileInformationByHandleEx(FileIdBothDirectoryInfo)`
and avoids opening a handle per normal file. Compressed / sparse files,
FAT/exFAT, ReFS, and SMB keep the previous path.

| Data | Tool | wall (ms) | Peak working set (MiB) | CPU (s) |
|---|---|---:|---:|---:|
| 100,000 × 0 B | dskr 0.7.4 | 1,492 | 20.5 | 8.83 |
| | dskr 0.7.5 | 77 | 22.3 | 0.11 |
| | gdu 6.0.0 | 92 | 29.1 | 0.22 |
| | dua 3.1.1 | 48 | 16.3 | 0.16 |
| 1,000,000 × 0 B | dskr 0.7.4 | 14,269 | 96.4 | 90.64 |
| | dskr 0.7.5 | 409 | 99.1 | 1.02 |
| | gdu 6.0.0 | 248 | 34.1 | 1.59 |
| | dua 3.1.1 | 125 | 70.4 | 1.03 |
| 1,000,000 × 1 KiB | dskr 0.7.4 | 12,529 | 96.4 | 54.86 |
| | dskr 0.7.5 | 442 | 122.2 | 1.05 |
| | gdu 6.0.0 | 250 | 35.1 | 1.41 |
| | dua 3.1.1 | 125 | 70.0 | 0.88 |

At 1,000,000 files the native path is about 35× faster than dskr 0.7.4 on
empty files (wall) and about 28× faster on 1 KiB files. The empty-file run
adds about 3 MiB of peak RSS; the 1 KiB run adds about 26 MiB because
non-empty files keep hard-link candidate IDs for post-scan deduplication.
The external tools are still faster, but dskr keeps the full tree plus
allocated size, hard-link state, and deletion IDs.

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
- `BENCH_HARDLINK_RATIO` Replaces part of each directory with hard links to its
  first file. Use only on a filesystem that supports hard links; vfat and exFAT
  do not. dskr counts the shared inode once, while external tools may report
  different totals.
- When comparing, use the same hardware, file layout, and cache state.

## Related documents

- [README.md](README.md): overview and quick start
- [USAGE.md](USAGE.md): detailed usage and options
- [ACCURACY.md](ACCURACY.md): measurement specification
- [DEVELOPMENT.md](DEVELOPMENT.md): build, test, and release
- [CHANGELOG.md](CHANGELOG.md): release history (Japanese)
