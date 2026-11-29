# dskr — a fast file-size & disk-usage finder

A fast file-size and disk-usage finder. It quickly measures how much disk
space files and folders under a given directory use, and lets you inspect the
result in a terminal. It ships as a single binary for Windows / macOS / Linux.

> Japanese: [README.ja.md](README.ja.md)

> Detailed usage, options, and troubleshooting: [USAGE.md](USAGE.md).
> How sizes are counted and the JSON / CSV schema: [ACCURACY.md](ACCURACY.md).
> Build, packaging, and release: [DEVELOPMENT.md](https://github.com/QuunQuickKick/dskr/blob/main/DEVELOPMENT.md).
> Benchmarks: [BENCHMARKS.md](https://github.com/QuunQuickKick/dskr/blob/main/BENCHMARKS.md).

![dskr TUI](https://raw.githubusercontent.com/QuunQuickKick/dskr/main/docs/tui.png)

A headless summary looks like this:

```text
dskr Report
Target     : /usr
Scan       : 30,538 entries / 3,478 folders / 1.60 s / 12 threads
Total      : 7.3 GiB (disk usage) / 7.3 GiB (apparent size)
Largest    : 6.8 GiB /usr/lib (93.6%), 230.2 MiB /usr/share (3.1%)
```

## Why dskr

- **Fast**: entries are examined in parallel; file contents are not read.
- **Accurate**: disk usage and apparent size are measured in one scan. Hard
  links are counted once per underlying file (except the Windows network
  profile), and unavailable allocated sizes are reported in the error list.
- **Safe by default**: read-only unless `--allow-delete` is specified.
  Deletion is fail-closed: only empty directories can be deleted, and deletion
  never follows links.
- **No external communication**: dskr has no network client code and sends no
  telemetry. File access to an OS-mounted network filesystem is performed by
  the OS. See Privacy for NFS / SMB / iSCSI notes.
- **Scriptable and self-contained**: TUI, JSON / CSV / Markdown / HTML, and a
  single binary.
- **Adjustable load**: threads, nice value, I/O priority, and entries per
  second.

| Capability | dskr |
|---|---|
| Size models | disk usage + apparent size |
| Deletion | empty directories only, fail-closed |
| Output | TUI, JSON, CSV, Markdown, HTML |
| Runtime | single binary |
| Network | no network client code |

The table describes dskr's own capabilities. ncdu / gdu / dua are interactive
analyzers. dskr focuses on keeping the measured numbers, a conservative
deletion path, and machine-readable output in one binary. See
[BENCHMARKS.md](https://github.com/QuunQuickKick/dskr/blob/main/BENCHMARKS.md)
for conditions and tool versions.

## Usage

### Quick start

Download the package for your OS from
[Releases](https://github.com/QuunQuickKick/dskr/releases). Linux and macOS
package installation is described in [USAGE.md](USAGE.md) §12 and §13.

```sh
dskr /path                    # explore in the TUI (default)
dskr /path --no-tui           # summary report to standard output
dskr /path --format tree --depth 2
dskr --help
```

The default display language is English. Use `--lang ja` or `DSKR_LANG=ja` for
Japanese; macOS and Windows also consult the OS locale when no variable is set.
See [USAGE.md](USAGE.md) §2.3.

### Interactive use (TUI)

The screenshot above shows the TUI.

| Key | Action |
|---|---|
| `↑↓ / j k` | Move |
| `Enter / l` | Open folder |
| `h / BS` | Go up one level |
| `s` / `S` | Change sort order / reverse it |
| `a` | Total kind (disk usage ⇔ apparent size) |
| `/` | Filter by name |
| `e` | Export results |
| `d` | Delete the selected item (only with `--allow-delete`) |
| `?` | Full-screen help |
| `q` | Quit |

The default order is largest first. Hidden and system files are listed and
counted by default. While scanning, `Space` pauses/resumes and `Esc` cancels
(partial results remain visible). If a cancel does not complete, press
`q` → `y` to force quit.

### Headless output

```sh
dskr /var --no-tui                          # summary report
dskr /var --format tree --depth 2           # folder structure
dskr /var --format flat --top 50            # du-style flat list
dskr /var --format markdown --output report.md
dskr /var --format html --output report.html
dskr /var --no-tui --json out.json --csv out.csv
```

`--format` / `--json` / `--csv` automatically enable headless output. Formats
are `report` (default), `tree`, `flat`, `markdown`, `html`, `json`, and `csv`.
See [USAGE.md](USAGE.md) §5 and [ACCURACY.md](ACCURACY.md) §11.

### Deletion safety (`--allow-delete`)

Deletion is disabled by default and is TUI-only. `--allow-delete` only expresses
the intent to delete; it does not guarantee deletion. Targets that fail safety
verification are not deleted (fail-closed).

- Folders can be deleted **only when empty**. There is no recursive deletion,
  and `remove_dir_all` is not used.
- Symbolic links and junctions are not followed. Only the link itself can be
  deleted; descendants reached through a link are not deleted.
- Windows handle-based deletion is verified only on Windows 11 / local NTFS.
  Windows 10, ReFS, FAT / exFAT, and UNC / network drives are out of scope.
- Protected paths, network profiles, and unknown filesystems are refused.
- Results distinguish success / refused / failed / partially deleted / unknown
  final state. An unknown final state is not shown as success.
- Deletion cannot be undone. Back up important data first.

See [USAGE.md](USAGE.md) §8 for the full rules.

## Main options

| Option | Description |
|---|---|
| `-l, --load low\|normal\|max` | Load preset (default `normal`) |
| `-j, --threads N` | Number of concurrent worker threads |
| `--max-entries-per-sec N` | Maximum entries per second (all workers, minimum 50) |
| `--exclude-hidden` | Skip hidden and system files |
| `-e, --exclude GLOB` | Exclude pattern (`*` / `?` against file names) |
| `--local-only` | Never scan network locations |
| `-n, --no-tui` | Headless output (default: summary report) |
| `-f, --format <format>` | Output format (see above) |
| `-o, --output FILE\|-` | Output destination (standard output when omitted) |
| `-t, --top N` | Number of items to show (0 = unlimited) |
| `-s, --sort <field>[:asc\|desc]` | Sort order (default `size:desc`) |
| `--allow-delete` | Allow confirmed, permanent deletion in the TUI only |
| `--lang en\|ja` | Display language |

See [USAGE.md](USAGE.md) §2 for the full option matrix and per-OS support.

## Privacy and security

- dskr itself has no network client code and sends no telemetry. It accesses
  only the paths you give it. If a path is on an OS-mounted network filesystem
  (UNC path / network drive, NFS, SMB/CIFS, WebDAV, AFP, FTP, FUSE, 9p, etc.),
  the OS performs the network I/O; `--local-only` avoids network filesystems
  that dskr can detect. iSCSI / NBD / Ceph RBD and similar block-backed storage
  appear as local filesystems; dskr cannot distinguish them, so scanning and
  deletion may treat them as local.
- Read-only by default. Without `--allow-delete`, dskr does not delete, move,
  or change attributes, and does not open file contents.
- Hidden files and folders, and Windows / macOS system files, are included in
  lists, totals, and output by default, as `du` does. Use `--exclude-hidden`.
- `--local-only` prevents scanning network locations and does not follow links.
- Control characters in names and messages are sanitized before display (to
  prevent terminal control and clipboard operations). Markdown / HTML escape
  file names; HTML is a single file with no external CSS / JS / images. JSON /
  CSV sanitize control characters and spreadsheet formulas.

See [USAGE.md](USAGE.md) §10 for details.

## Performance

| Date | Environment | Result |
|---|---|---|
| 2026-11-29 | 1,000,000 empty files (warm cache, Linux) | dskr 0.5.3: about 0.49 s / max RSS about 148 MiB / cancel about 6 ms |

See [BENCHMARKS.md](https://github.com/QuunQuickKick/dskr/blob/main/BENCHMARKS.md)
for conditions, tool versions, and `scripts/bench.sh` usage.

## Documentation

| Document | Contents |
|---|---|
| [USAGE.md](USAGE.md) | Detailed usage, options, OS notes, troubleshooting |
| [ACCURACY.md](ACCURACY.md) | Measurement rules and JSON / CSV schema |
| [DEVELOPMENT.md](https://github.com/QuunQuickKick/dskr/blob/main/DEVELOPMENT.md) | Build, packaging, release, CI |
| [BENCHMARKS.md](https://github.com/QuunQuickKick/dskr/blob/main/BENCHMARKS.md) | Performance data and benchmark method |
| [CHANGELOG.md](https://github.com/QuunQuickKick/dskr/blob/main/CHANGELOG.md) | Release history (Japanese) |

`dskr --help` shows OS-specific help for the running OS. The development
documents are kept in the repository and are not bundled in the packages.

## Build

```sh
cargo build --release
```

Packaging, release, cross-checks, and offline builds: see
[DEVELOPMENT.md](https://github.com/QuunQuickKick/dskr/blob/main/DEVELOPMENT.md).

## Development

Tests, static checks, source layout, MSRV 1.85 checks, and no-network
verification: see
[DEVELOPMENT.md](https://github.com/QuunQuickKick/dskr/blob/main/DEVELOPMENT.md).

## License

MIT License. See [LICENSE](LICENSE). Copyright (c) 2026 QQK (<https://github.com/QuunQuickKick>).
