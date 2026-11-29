# dskr — a fast file-size & disk-usage finder

A fast file-size and disk-usage finder. It quickly measures how much disk
space files and folders under a given directory use, and lets you inspect the
result in a terminal. It ships as a single binary for Windows / macOS / Linux.

> Japanese: [README.ja.md](README.ja.md)

> Detailed usage, options, and troubleshooting: [USAGE.md](USAGE.md).
> How sizes are counted and the JSON / CSV schema: [ACCURACY.md](ACCURACY.md).
> Build, packaging, and release: [DEVELOPMENT.md](https://github.com/QuunQuickKick/dskr/blob/main/DEVELOPMENT.md).
> Benchmarks: [BENCHMARKS.md](https://github.com/QuunQuickKick/dskr/blob/main/BENCHMARKS.md).

```text
dskr Report
Target     : /usr
Kind       : Local
Scan       : 30,538 entries / 3,478 folders / 1.60 s / 12 threads
Total      : 7.3 GiB (disk usage) / 7.3 GiB (apparent size)
Files      : 30,538   Folders: 3,478   Errors: 0

Largest folders (10):
       6.8 GiB   93.6%       8134  /usr/lib
     230.2 MiB    3.1%       2210  /usr/share
     101.6 MiB    1.4%        412  /usr/bin
     ...
```

## Features

- **Fast**: examines entries in parallel across multiple threads. File contents
  are not read (on Windows only, local hard-link detection reads attributes
  once; this is skipped on networks).
- **Accurate**: counts both disk usage and apparent size. Hard links are
  counted once per underlying file (except in the Windows network profile).
  If the allocated size cannot be obtained, the apparent size is used and the
  item is recorded in the error list.
- **Read-only by default**: unless `--allow-delete` is specified, dskr does not
  delete, move, or change attributes.
- **Hidden items are included**: dotfiles and Windows / macOS hidden or system
  files are counted by default (the same entries `du` includes); use
  `--exclude-hidden` to skip them.
- **No external transmission**: no network code and no telemetry (OS-level SMB
  access occurs only when you specify a UNC path / network drive).
- **Adjustable load**: limit threads, nice value, I/O priority, and entries per
  second.
- **Single binary**: no runtime required; works over SSH.
- **Readable output**: terminal reports / folder structure / `du`-style list /
  Markdown / single-file HTML / JSON / CSV.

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

### Interactive use (TUI)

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

Specifying `--format` / `--json` / `--csv` automatically enables headless
output. See [USAGE.md](USAGE.md) §5 for formats, defaults, and options.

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
| `-f, --format <format>` | `report` / `tree` / `flat` / `markdown` / `html` / `json` / `csv` |
| `-o, --output FILE\|-` | Output destination (standard output when omitted) |
| `-t, --top N` | Number of items to show (0 = unlimited) |
| `-s, --sort <field>[:asc\|desc]` | Sort order (default `size:desc`) |
| `--allow-delete` | Allow confirmed, permanent deletion in the TUI only |
| `--lang en\|ja` | Display language |

See [USAGE.md](USAGE.md) §2 for the full option matrix and per-OS support.

## Report formats

| Format | Content |
|---|---|
| `report` | Totals, largest folders / files, errors (default headless output) |
| `tree` | Folder structure with share of root % |
| `flat` | `size  share  path` list |
| `markdown` | Shareable Markdown with tables and collapsible folders |
| `html` | Single-file HTML with sortable tables and no external references |
| `json` | Whole tree as JSON |
| `csv` | Flat rows as CSV |

JSON / CSV use `schema_version` 2 and `errors[]` with `path` + `code`. See
[ACCURACY.md](ACCURACY.md) §11 for the schema, reason codes, and field meanings.

## Language

The default display language is English. Use `--lang ja` or `DSKR_LANG=ja` for
Japanese. When no environment variable determines it, macOS and Windows also
consult the OS locale. See [USAGE.md](USAGE.md) §2.3.

## Privacy and security

- dskr does not communicate with the Internet. There is no external
  transmission and no telemetry. External communication can occur only through
  OS-level SMB access when a UNC path / network drive is specified.
- Read-only by default. Without `--allow-delete`, dskr does not delete, move,
  or change attributes, and does not open file contents.
- Hidden files and Windows / macOS system files are included in lists, totals,
  and output by default (the same entries `du` includes). Use
  `--exclude-hidden` to exclude them.
- `--local-only` prevents scanning network locations and does not follow links.
- Control characters in names and messages are sanitized before display (to
  prevent terminal control and clipboard operations). Markdown / HTML escape
  file names; HTML is a single file with no external CSS / JS / images. JSON /
  CSV sanitize control characters and spreadsheet formulas.

See [USAGE.md](USAGE.md) §10 for details.

## Performance

| Environment | Result |
|---|---|
| WSL2 (ext4, 12 threads) | 30,538 files / 1.6 s (`du -s`: 6.2 s) |
| 1,000,000 empty files (warm cache, Linux) | about 0.49 s / max RSS about 148 MiB / cancel about 6 ms |
| Load preset `low` | Threads reduced to CPU/4 (max 8); 2,000 entries/s on networks only |

These are reference values. See
[BENCHMARKS.md](https://github.com/QuunQuickKick/dskr/blob/main/BENCHMARKS.md)
for the full comparison, measurement conditions, and `scripts/bench.sh` usage.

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
