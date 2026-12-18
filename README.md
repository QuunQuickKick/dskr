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
- **No external communication**: dskr has no network client code and sends no
  telemetry. File access to an OS-mounted network filesystem is performed by
  the OS. See Privacy for NFS / SMB / iSCSI notes.
- **Adjustable load**: threads, nice value, I/O priority, and entries per
  second.

### Main features

- Explore folders in the TUI and inspect the largest items
- Output reports in Markdown / HTML / JSON / CSV and other formats
- Automate scans from the CLI with headless output
- Safe deletion (read-only by default, explicit opt-in; recursive deletion is
  OS-native, requires a second flag and a `delete` confirmation, and is dangerous)
- Single binary for Windows / macOS / Linux, in English or Japanese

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

The screenshot above shows the TUI. [USAGE.md](USAGE.md) §4 shows the name
filter, error list, export settings, and delete confirmation screens.

| Key | Action |
|---|---|
| `↑↓ / j k` | Move |
| `Enter / l` | Open folder |
| `h / BS` | Go up one level |
| `s` / `S` | Change sort order / reverse it |
| `a` | Total kind (disk usage → apparent size → shared blocks with `--shared-blocks`) |
| `/` | Filter by name |
| `e` | Export results |
| `d` | Delete the selected item (only with `--allow-delete`) |
| `?` | Full-screen help |
| `q` | Quit (clears an applied filter first) |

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

Specifying `--format` / `--output` / `--json` / `--csv` / `--top` automatically
enables headless output. Formats are `report` (default), `tree`, `flat`,
`markdown`, `html`, `json`, and `csv`.
See [USAGE.md](USAGE.md) §5 and [ACCURACY.md](ACCURACY.md) §11.

### Deletion safety (`--allow-delete` / `--allow-network-delete` / `--allow-recursive-delete`)

Deletion is disabled by default and is TUI-only. `--allow-delete` only expresses
the intent to delete; it does not guarantee deletion. Targets that fail safety
verification are not deleted (fail-closed).

- Without `--allow-recursive-delete`, folders can be deleted only when empty.
- With `--allow-recursive-delete` (which requires `--allow-delete`), non-empty
  folders are deleted recursively through the OS standard `remove_dir_all`.
  This is dangerous: Unix may cross mount points and delete mounted contents
  (contents may remain depending on traversal order); Windows removes reparse
  links rather than their targets in the current
  implementation. There is no progress or cancellation, and dskr always rescans
  after success or failure.
- Recursive deletion requires typing `delete`; root, protected paths, symlink /
  reparse targets, mount-point targets, and the scan root are refused.
  On Windows, undetectable elevation is shown as a warning. Network / unknown
  filesystems and filtered scans are allowed with warnings.
- Symbolic links and junctions are not followed. Only the link itself can be
  deleted; descendants reached through a link are not deleted.
- Windows handle-based deletion of normal files / empty folders is verified on
  Windows 11 / local NTFS, ReFS, exFAT, and FAT32. Local ReFS requires a 128-bit
  FileId; exFAT / FAT32 use the tagged 64-bit file index. Link / junction
  deletion is verified only on local NTFS and ReFS. Windows 10 and network
  exFAT / FAT32 / ReFS are out of scope for that path. UNC / network shares use
  the same handle path only for NTFS with `--allow-network-delete`.
- `--allow-network-delete` (which requires `--allow-delete`) enables normal file
  / empty-folder deletion on Windows network shares (UNC paths / network drives).
  Read-only items are refused when the share exposes the attribute; otherwise the
  server ACL applies (server-enforced). Links on network shares are not deleted.
  Verification covered SMB shares; other Windows redirectors are unverified.
- On Windows exFAT / FAT32, and on tested SMB NTFS / ReFS shares, recursive
  deletion can fail if the tree contains a read-only file; the read-only file
  may remain (known limitation). See [USAGE.md](USAGE.md) §8.
- Normal deletion refuses protected paths, network paths without
  `--allow-network-delete`, and unknown filesystems. Recursive deletion allows
  network / unknown targets with strong warnings.
- Recursive deletion does not verify child file IDs and always rescans. Partial
  deletion is possible.
- Results distinguish success / refused / failed (partial deletion is possible) /
  unknown final state. An unknown final state is not shown as success.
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
| `--allow-network-delete` | Allow normal-file / empty-folder deletion on Windows network shares (requires `--allow-delete`) |
| `--lang en\|ja` | Display language |
| `--config FILE` | Load user defaults from a configuration file |
| `--no-config` | Do not load any configuration file |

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
| 2026-12-12 | 1,000,000 empty files (warm cache, Linux, static musl) | dskr 0.7.4: about 0.76 s / max RSS about 86 MiB / cancel about 6 ms |
| 2026-12-13 | 1,000,000 empty files (warm cache, Windows 11 NTFS, Defender on) | dskr 0.7.5: about 0.41 s / max RSS about 99 MiB |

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
