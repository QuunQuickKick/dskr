# dskr Usage Guide

`dskr` is a tool that quickly measures disk usage under a given directory. This
document is the detailed user guide. See [README.md](README.md) for an
overview and quick start, [DEVELOPMENT.md](https://github.com/QuunQuickKick/dskr/blob/main/DEVELOPMENT.md)
for build and release, and [ACCURACY.md](ACCURACY.md) for how sizes are counted
and how dskr differs from `du`.

- Target version: 0.7.11
- Supported OS: Windows / macOS / Linux
- `dskr --help` shows OS-specific descriptions and examples

> Japanese: [USAGE.ja.md](USAGE.ja.md)

> The support matrix uses Linux as the reference for the "Linux / Unix" column.
> Other Unix systems have some restrictions. Read the notes as well.

## 1. Starting dskr and basic operation

```text
dskr [OPTIONS] [PATH]
```

If `PATH` is omitted, the current directory is scanned.

```sh
dskr /var                         # explore in the TUI
dskr                              # explore the current directory in the TUI
dskr /var --no-tui                # summary report to standard output
dskr /var --format tree --depth 2 # folder structure
dskr /var --allow-delete          # also allow deletion in the TUI
```

### TUI and headless output

- The TUI is the default.
- `--no-tui` writes a summary report to standard output.
- Specifying `--format` / `--output` / `--json` / `--csv` / `--top` also enables
  headless output.
- `--allow-delete` is TUI-only. Combining it with headless output is an error.

### Exit codes

| Code | Meaning |
|---:|---|
| `0` | Success |
| `1` | Runtime error such as a path or output error |
| `2` | Command-line argument error (clap usage error) |
| `130` | Cancelled by the user (TUI `Esc` / force quit, etc.) |

## 2. Option support matrix

Meaning of the symbols:

- `○`: available on that OS
- `△`: available with restrictions / warnings
- `—`: not supported, or accepted but ignored with a warning

### 2.1 Scan and load options

| Option | Content | Windows | macOS | Linux / Unix | Notes |
|---|---|:---:|:---:|:---:|---|
| `PATH` | Target directory | ○ | ○ | ○ | Windows supports UNC and extended-length paths |
| `-l`, `--load` | Load preset | ○ | ○ | ○ | `low` I/O control depends on the OS. `max` doubles the thread count |
| `-p`, `--profile` | Local / network determination | ○ | △ | △ | UNC auto-detection in `auto` is Windows-only. On Unix, specify `network` explicitly |
| `-j`, `--threads` | Number of scan worker threads | ○ | ○ | ○ | Adjusted automatically for networks when unspecified |
| `--nice` | nice value (0-19) | — | ○ | ○ | No effect on Windows (hidden from help, warns when specified) |
| `--io-priority` | I/O priority | ○ | △ | △ | Windows: process priority + EcoQoS / macOS: unsupported / Linux: ioprio |
| `--max-entries-per-sec` | Entries per second limit | ○ | ○ | ○ | All workers combined. Minimum 50 |
| `--max-nodes` | Maximum nodes kept | ○ | ○ | ○ | Default 5,000,000. `0` is effectively unlimited |
| `-m`, `--min-size` | Minimum file size | ○ | ○ | ○ | Example: `10M` |
| `-D`, `--max-depth` | Maximum depth | ○ | ○ | ○ | Root = 0 |
| `-L`, `--follow-links` | Follow links | ○ | ○ | ○ | Windows: same volume only. Unix: loop detection |
| `--local-only` | Do not scan networks | ○ | ○ | △ | Windows: UNC / network drives / other volumes. Linux supports major network filesystems |
| `-x`, `--one-file-system` | Do not cross filesystem boundaries | ○ | ○ | ○ | |
| `--shared-blocks` | Count shared blocks once | △ | — | △ | Experimental. Linux Btrfs single-device and Windows local ReFS (NTFS / network baseline) |
| `-e`, `--exclude` | Exclude pattern | ○ | ○ | ○ | `*` / `?` against file names |
| `--exclude-hidden` | Exclude hidden and system files | ○ | ○ | ○ | Included by default. Windows: HIDDEN/SYSTEM attributes, macOS: UF_HIDDEN, Unix: dotfiles |
| `--skip-cloud-placeholders` | Exclude cloud placeholders | ○ | — | — | Windows only (hidden from help and warns on other OSes) |

### 2.2 Output options

| Option | Content | Windows | macOS | Linux / Unix | Notes |
|---|---|:---:|:---:|:---:|---|
| `--metric` | Size used for totals | ○ | ○ | ○ | `auto` is allocated on local, logical on network. `shared-once` requires `--shared-blocks` |
| `-f`, `--format` | Output format | ○ | ○ | ○ | Headless when specified |
| `-o`, `--output` | Output destination | ○ | ○ | ○ | `-` means standard output |
| `-d`, `--depth` | Tree depth | ○ | ○ | ○ | Root = 0 |
| `-s`, `--sort` | Sort order | ○ | ○ | ○ | Default `size:desc` |
| `-u`, `--units` | Unit base | ○ | ○ | ○ | IEC / SI |
| `-U`, `--unit` | Display unit | ○ | ○ | ○ | Default `auto` |
| `-a`, `--ascii` | ASCII tree borders | ○ | ○ | ○ | |
| `-C`, `--color` | Coloring | ○ | ○ | ○ | Windows `auto` only on color-capable terminals such as Windows Terminal |
| `-J`, `--json` | Additional JSON output | ○ | ○ | ○ | Additional file in the same format as `--format json` |
| `-c`, `--csv` | Additional CSV output | ○ | ○ | ○ | Additional file in the same format as `--format csv` |
| `-t`, `--top` | Top N items | ○ | ○ | ○ | `0` is unlimited |
| `-n`, `--no-tui` | Headless output | ○ | ○ | ○ | Default is the summary report |

Major options have short forms. Examples: `dskr /var -n -f tree -d 2`,
`dskr /data -l low -p network`.

`--shared-blocks` is experimental. It counts clone / reflink shared blocks once
inside the scanned tree. `shared_blocks_exact=true` means every namespace could
be accounted exactly: filesystems classified as non-sharing (including Windows
local exFAT / FAT32), the verified Linux Btrfs single-device profile (data
profile single, no mixed block groups, non-zoned, 4096-byte sectorsize, regular
written extents), or Windows local ReFS. On Windows local ReFS, dskr maps the
extent locations returned by `FSCTL_GET_RETRIEVAL_POINTERS_AND_REFCOUNT` to
physical cluster ranges; sparse holes (`LCN = -1`) are ignored and the physical
range union must match the file's allocated size. Before querying, the 128-bit
scan-time FileId (`WindowsFileId128`) is compared with the open handle's FileId
(`FILE_ID_INFO`), and the handle snapshot must match the scanned metadata. A
FileId mismatch returns `changed_during_scan`; missing / non-128-bit IDs or
metadata mismatches return `query_failed`. Resident files with no extents that
still report an allocated size, extent mismatches, and changes while querying
fall back to baseline (`unsupported_extent` / `query_failed` /
`changed_during_scan`). Windows local NTFS and network paths use the sum of
`own_alloc` as a baseline and report `shared_blocks_exact=false`
(`unverified_address_space`; Windows network paths never issue the FSCTL).
Other Btrfs profiles and optional/unknown filesystems also use a baseline (they
may also set `shared_blocks_baseline=true`). If the filesystem type or allocated
size cannot be obtained, the value is reported as unavailable instead.
`allocated` keeps its previous meaning, and JSON / CSV add `shared_blocks_once`
plus per-node `shared_once`. Clones or snapshots outside the scan are not
included.

### 2.3 TUI and other options

| Option | Content | Windows | macOS | Linux / Unix | Notes |
|---|---|:---:|:---:|:---:|---|
| `--pause-on-start` | Start paused | ○ | ○ | ○ | TUI only (ignored with a warning in headless output) |
| `--allow-delete` | Allow deletion in the TUI | ○ | ○ | ○ | Confirmed, permanent deletion. Files / empty folders. TUI only |
| `--allow-network-delete` | Allow normal file / empty-folder deletion on Windows network shares | ○ | — | — | Requires `--allow-delete`. TUI only. Server-enforced read-only policy |
| `--allow-recursive-delete` | Allow recursive deletion of non-empty folders | ○ | ○ | ○ | Requires `--allow-delete`. TUI only. OS-standard recursive delete; dangerous |
| `--lang` | Display language | ○ | ○ | ○ | `en` / `ja` |
| `--config FILE` | Load user defaults from a configuration file | ○ | ○ | ○ | Default: the OS user config path |
| `--no-config` | Do not load any configuration file | ○ | ○ | ○ | Cannot be combined with `--config` |
| `-h`, `--help` | Help | ○ | ○ | ○ | OS-specific content |
| `-V`, `--version` | Version | ○ | ○ | ○ | |

### Display language

- `--lang en` / `--lang ja` sets the display language for help and messages.
- When `--lang` is omitted, the language is resolved in this order:
  `DSKR_LANG` → `LC_ALL` → `LC_MESSAGES` → `LANG` → OS settings.
- OS settings are read as follows:
  - macOS: `defaults read -g AppleLocale` (for example `ja_JP`)
  - Windows: the user's default locale (`GetUserDefaultLocaleName`, for example `ja-JP`)
- If none of these determine it, **English** is used.
- TUI text (header, footer, help, delete confirmation, export form) follows the
  same display language.
- If `DSKR_LANG` has an unsupported value, a warning is written to standard
  error in the resolved display language.
- The contents of JSON / CSV do not depend on the display language.

### Configuration file

`--config FILE` loads user defaults from a file. When omitted, dskr reads the
per-user file at the following path if it exists (missing default file is
ignored):

- Windows: `%APPDATA%\dskr\config`
- macOS: `$HOME/Library/Application Support/dskr/config`
- Linux / Unix: `$XDG_CONFIG_HOME/dskr/config`, or
  `$HOME/.config/dskr/config` when `XDG_CONFIG_HOME` is unset

`--no-config` disables loading, including the default file. `--config` and
`--no-config` cannot be used together.

The format is one `key = value` per line. Lines starting with `#` or `;` and
blank lines are ignored. Keys are case-insensitive (the canonical form is
lowercase). Values are case-insensitive except `exclude` patterns, which follow
the host matching rules of `--exclude`. There are no quotes or inline comments.
Unknown keys, duplicate keys (except repeated `exclude`), invalid values and
malformed lines are startup errors (exit code 1). Boolean keys accept `true` or
`false`.

Keys before the first `[path ...]` section are global defaults. A section starts
with `[path <absolute path>]` and applies to scans whose root is that path or a
descendant of it. The path must be absolute. Matching uses a lexical absolute
path with `.` / `..` removed and does not resolve symbolic links; Windows
comparison is case-insensitive and normalizes `/`, `\` and `\\?\` prefixes,
while Unix comparison is case-sensitive. Duplicate sections for the same
normalized path are errors. Mapped drive letters, aliases and symbolic links are
not resolved, so write the path in the same form as the scan target.

```text
# ~/.config/dskr/config
load = low
profile = auto
metric = allocated
lang = en
units = iec
color = auto
sort = size:desc
exclude = node_modules
exclude = *.tmp
exclude-hidden = true
min-size = 10M
max-depth = 4

[path /mnt/nas]
profile = network
metric = auto
one-file-system = true

[path C:\Users\<user>\projects]
load = normal
color = always
```

| Key | Values | Notes |
|---|---|---|
| `load` | `low` / `normal` / `max` | Same as `--load` |
| `profile` | `auto` / `local` / `network` | Performance setting only; not a deletion policy |
| `metric` | `auto` / `allocated` / `logical` | `shared-once` requires `--shared-blocks` on the CLI |
| `lang` | `en` / `ja` | CLI `--lang` wins over this value; `--help` / `--version` still use `--lang` / the environment |
| `units` | `iec` / `si` | Same as `--units` |
| `unit` | `auto` / `b` / `kib` / `mib` / `gib` / `tib` / `pib` / `eib` | Same as `--unit` |
| `color` | `auto` / `always` / `never` | Same as `--color` |
| `sort` | `size` / `name` / `count` / `mtime` with optional `:asc` or `:desc` | Same as `--sort` |
| `exclude` | filename pattern using `*` and `?` | Same as `--exclude`; may be repeated within a scope; a more specific scope or CLI replaces the whole list |
| `exclude-hidden` | `true` / `false` | Same as `--exclude-hidden` |
| `min-size` | size such as `10M` or `512` | Same as `--min-size` |
| `max-depth` | integer `0`..`65535` | Same as `--max-depth` |
| `max-nodes` | unsigned integer | Same as `--max-nodes` |
| `follow-links` | `true` / `false` | Same as `--follow-links` |
| `one-file-system` | `true` / `false` | Same as `--one-file-system` |
| `local-only` | `true` / `false` | Same as `--local-only` |
| `depth` | non-negative integer | Same as `--depth` (tree / Markdown / HTML depth) |
| `ascii` | `true` / `false` | Same as `--ascii` |
| `skip-cloud-placeholders` | `true` / `false` | Same as `--skip-cloud-placeholders` (Windows only; warns on other OSes) |
| `threads` | non-negative integer | Same as `--threads` (clamped to 1..256; values above 256 warn) |
| `nice` | integer | Same as `--nice` (no effect on Windows; warns when specified) |
| `io-priority` | `idle` / `low` / `normal` | Same as `--io-priority` (platform support differs) |
| `max-entries-per-sec` | non-negative integer | Same as `--max-entries-per-sec` (minimum 50) |
| `pause-on-start` | `true` / `false` | Same as `--pause-on-start` (TUI only; warns and is ignored in headless output) |

Precedence is **CLI > matching path sections > global config > built-in
default**. Only values explicitly passed on the command line override the file.
When multiple path sections match the scan root, broader sections apply first
and the most specific section wins for each key. For `lang`, precedence is
CLI > matching path sections > global config > `DSKR_LANG` / `LC_ALL` /
`LC_MESSAGES` / `LANG` / OS settings.

`exclude` may be repeated within the same global or path scope to build a list;
the most specific matching section (or CLI `--exclude`) replaces the whole
list. For boolean keys, passing the corresponding CLI flag enables the option
and overrides the config value; omitting it keeps the config value.

Safety-related options (`allow-delete`, `allow-network-delete`,
`allow-recursive-delete`) cannot be set in the configuration file, including
inside path sections, and are rejected as errors. The file cannot enable
deletion or bypass any safety check.

Output-mode and experimental options (`format`, `output`, `json`, `csv`,
`no-tui`, `top`, and `shared-blocks`) are not configuration keys; specifying
them is an unknown-key error. Use them on the command line when needed.

### 2.4 OS-specific features and paths

| Feature | Windows | macOS | Linux / Unix | Notes |
|---|:---:|:---:|:---:|---|
| UNC path `\\server\share` | ○ | — | — | Windows only |
| Extended-length path `\\?\...` | ○ | — | — | Windows long-path support |
| Automatic network-drive detection | ○ | — | — | On Unix, specify `--profile network` |
| Junctions / reparse points | ○ | — | — | Windows only |
| Symbolic links | ○ | ○ | ○ | |
| OneDrive placeholder detection | ○ | — | — | Windows only in this implementation |
| Disk usage (allocated) | ○ | ○ | ○ | Windows: allocation size (NTFS compression supported) / Unix: `st_blocks` |
| Hard-link deduplication | ○ | ○ | ○ | Skipped in the Windows network profile |
| Paths longer than 260 characters | ○ | — | — | Windows only (not needed on other OSes) |
| Coloring `auto` | ○ | ○ | ○ | Windows has Windows Terminal detection |
| Permanent deletion | ○ | ○ | ○ | Moving to trash is not supported |
| Move to trash | — | — | — | `--allow-delete` is still permanent deletion |

## 3. OS-specific notes

### Windows

- Supports UNC paths in the form `\\server\share` and network drives in the form
  `Z:\`.
- Long paths are automatically scanned in extended-length notation. You can also
  specify `\\?\UNC\server\share\...` explicitly.
- `--profile auto` automatically detects UNC / network drives.
- Junctions / symbolic links are not followed by default. With
  `--follow-links`, only within the same volume.
- Hidden files and system files (HIDDEN / SYSTEM attributes) are included in
  lists and totals by default. Use `--exclude-hidden` to exclude them.
- Including system files can add permission errors (for example
  `System Volume Information`). Use `--exclude-hidden` or `--exclude` to reduce
  noise.
- `--local-only` also avoids volumes other than the root, in addition to UNC /
  network drives.
- OneDrive and similar placeholders can be excluded with
  `--skip-cloud-placeholders`.
- `--nice` has no effect and is not shown in help. If specified, a warning is
  shown and the option is ignored.
- `--io-priority` lowers process priority and EcoQoS.
- For normal deletion, files / links with the read-only attribute are not
  deleted. Attributes are not changed.
- Recursive deletion delegates to the OS. Windows 11 local NTFS / ReFS can
  delete read-only files; exFAT / FAT32 and the tested SMB NTFS / ReFS shares
  can fail and leave read-only files behind (known limitation).
- `--color auto` enables coloring only on color-capable terminals such as
  Windows Terminal.

### macOS

- `--profile auto` normally treats paths as local. For network mounts such as
  `/Volumes`, specify `--profile network`.
- Dotfiles and items with the `UF_HIDDEN` flag are included in lists and totals
  by default. Use `--exclude-hidden` to exclude them.
- `--local-only` avoids network mounts such as NFS / SMB / WebDAV / AFP / FTP.
- `--io-priority` is unsupported on macOS. A warning is shown and only nice is
  applied.
- To reduce load, use `--load low` or `--nice`.
- `--skip-cloud-placeholders` is Windows-only in this implementation and is not
  shown in help.

### Linux / other Unix

- Network filesystems such as NFS / CIFS / SMB / FUSE / 9p can be excluded with
  `--local-only`.
- WSL's `/mnt/c` is treated as 9p and is therefore subject to `--local-only`.
- `--io-priority` sets ioprio on Linux x86_64 / aarch64. On unsupported
  architectures a warning is shown.
- On Unix other than Linux, automatic network-filesystem detection and I/O
  priority may be limited.
- `--profile auto` normally treats paths as local. For network mounts, specify
  `--profile network`.
- Hidden files and folders starting with a dot are included in lists and totals
  by default. Use `--exclude-hidden` to exclude them.
- Hidden caches such as `.cache` are scanned by default. Use `--exclude-hidden`
  or `--exclude` when they are not needed.
- Linux / Unix has no equivalent of the Windows SYSTEM attribute, so system
  files are not detected.
- `--skip-cloud-placeholders` is Windows-only in this implementation and is not
  shown in help.

## 4. TUI operation

### Basic keys

| Key | Action |
|---|---|
| `↑` / `↓` / `j` / `k` | Move selection |
| `Enter` / `l` | Open folder |
| `h` / `Backspace` / `←` | Go up one level |
| `g` / `G` | Top / bottom |
| `s` | Change sort order (size → name → file count → mtime) |
| `S` | Reverse ascending / descending |
| `a` | Total kind (disk usage → apparent size → shared blocks when available) |
| `u` | Change display unit (Auto → B → KiB → MiB → …) |
| `U` | Unit base (IEC = 1024 ⇔ SI = 1000) |
| `/` | Filter by name (`Left`/`Right`/`Home`/`End`, `Delete`, `Ctrl+U`, `Ctrl+W` edit; `Enter` apply / `Esc` clear) |
| `E` | Error list |
| `e` | Export results |
| `d` | Delete the selected item (only with `--allow-delete`) |
| `?` | Full-screen help |
| `q` | Quit (clears an applied filter first) |

The full-screen help scrolls with `j` / `k` and `PageUp` / `PageDown`.

### While scanning

| Key | Action |
|---|---|
| `Space` | Pause / resume |
| `Esc` | Cancel (show partial results) |
| `q` | Cancel and quit (force quit with `y`) |

Canceling an unresponsive network host may take time. If `Esc` does not stop it,
press `q` → `y` to force quit. The terminal is restored. The quit confirmation
dialog wraps to fit narrow terminals. Elapsed time and entries/s exclude time
spent paused.

### Filtering and sorting

- The default is **largest first**.
- `s` cycles through size → name → file count → mtime.
- `S` reverses ascending / descending.
- The string entered with `/` is matched as a substring of item names in the
  current level.
- While entering a filter, `Left`/`Right`/`Home`/`End` move the cursor,
  `Delete` deletes forward, `Ctrl+U` clears the input, and `Ctrl+W` deletes the
  previous word.
- The number of matching items in the current level is shown while entering a
  filter. The listing is rebuilt only when `Enter` is pressed.
- After a filter is applied, `Esc` or `q` clears it without re-entering filter mode.
  The filter status in the title shows the `[Esc/q]` clear hint.
- On sufficiently wide screens the modification time (`YYYY-MM-DD HH:MM`) is
  also shown.

![Name filter in the TUI](https://raw.githubusercontent.com/QuunQuickKick/dskr/main/docs/tui-filter.png)

*Only items whose names contain the filter string are listed.*

### Units and total kind

- `a` cycles through "disk usage", "apparent size", and
  "shared blocks" (when `--shared-blocks` published a value).
- `u` changes the display unit.
- `U` toggles between IEC (1024-base) and SI (1000-base).

### Error list

Pressing `E` shows paths that could not be scanned, such as permission errors,
together with messages. Press `Esc` or `q` to close. The selected error's full
path and message are shown below the list.

![Error list in the TUI](https://raw.githubusercontent.com/QuunQuickKick/dskr/main/docs/tui-errors.png)

*Folders that could not be read are listed with the reason.*

### Exporting results

Pressing `e` opens export settings.

- `↑` / `↓` (or `Tab` / `Shift+Tab`): move through format → count → depth → save
- `←` / `→`: change the focused value (format, count, or depth)
- Digits: set count and depth
- `Backspace`: delete a digit
- `Enter`: next field / save
- `Esc`: cancel

Files are saved in the current directory. Existing files are not overwritten.
Options that do not apply to the selected format are disabled automatically.
On narrow terminals, labels and values share one line and the key hints wrap.

![Export settings in the TUI](https://raw.githubusercontent.com/QuunQuickKick/dskr/main/docs/tui-export.png)

*Format, count, depth, and the save destination.*

### Deletion

`d` is available only with `--allow-delete`. See "Deletion" for details.

If the delete confirmation dialog does not fit on the screen, scroll it with
`↑` / `↓` / `PageUp` / `PageDown` / `Home` / `End`. The target path and the
confirm / cancel instructions are always visible. The practical minimum
terminal size is about 40×10.

![Delete confirmation in the TUI](https://raw.githubusercontent.com/QuunQuickKick/dskr/main/docs/tui-delete.png)

*The dialog shows the target, size, contents, and whether it is a hidden /
system item. Only empty folders are deleted.*

## 5. Output formats

| Format | Content | Default depth / count |
|---|---|---|
| `report` | Totals, largest folders / files, errors | Top 10 |
| `tree` | Folder structure (share of root %) | Depth 2 / 20 per level |
| `flat` | List of `size share path` | Top 50 |
| `markdown` | Shareable Markdown report (tables and collapsible folders) | Depth 2 / top 10 |
| `html` | Single-file HTML (sortable tables, no external references) | Depth 2 / top 10 |
| `json` | Machine-readable JSON (whole tree) | All items |
| `csv` | Machine-readable CSV (flat rows) | All items |

```sh
dskr /var --no-tui
dskr /var --format tree --depth 2
dskr /var --format flat --top 50
dskr /var --format markdown --output report.md
dskr /var --format html --output report.html
dskr /var --no-tui --json out.json --csv out.csv
```

- `--output -` or omitting it writes to standard output.
- When `--output` specifies a file, an existing file is overwritten. Use the TUI
  export (`e`) if you do not want to overwrite.
- Specifying `--format` / `--output` / `--json` / `--csv` / `--top` enables
  headless output.
- `--json` / `--csv` write additional files in the same formats as
  `--format json` / `--format csv`. They are separate outputs and can be
  combined with another primary format.
- `--top 0` is unlimited. Be careful with huge output.
- `--depth` is measured from the root as 0.
- `--format json` and `--json`, and `--format csv` and `--csv`, cannot be
  specified together.
- Lists are sorted largest first by default. Change with `--sort name:asc`, etc.
- `--sort` applies to the order of `tree` / `flat`.
- `--ascii` makes tree borders ASCII.
- `--color auto|always|never` controls coloring.
- The "Scan: N entries" count includes entries that were excluded from totals by
  `--exclude-hidden`, `--min-size`, `--exclude`, or `--max-depth`; it is the
  number of entries examined.

JSON outputs the whole tree; CSV outputs flat rows. JSON / CSV sanitize control
characters and spreadsheet formulas. `incomplete` in JSON means some items could
not be obtained; `errors_truncated` means the error list exceeded the limit
(1,000) and was truncated. When `allocated_collected` is false, `allocated` is
not the actual allocated size. `mtime` is `null` when it cannot be obtained.
Generated timestamps shown in text / Markdown / HTML reports use the local
timezone and the OS regional date/time format (independent of `--lang`); JSON
`generated_at` remains UTC ISO-8601. TUI export filenames also use local time.
For local roots, the JSON `volume` object and the text / Markdown / HTML reports
show the filesystem name and volume capacity / available space when obtainable;
`volume` is `null` for network paths. The TUI header shows the same summary
after a scan. `schema_version` is the public schema version, and `blocked_folders` is the
number of excluded folders. Each CSV row also contains the scan-wide state:
`cancelled` / `scan_truncated` / `scan_errors` / `allocated_collected` /
`scan_blocked` / `schema_version`.

Each element of JSON `errors[]` has `path` and `code`. `code` is dskr's fixed
reason code (English snake_case), different from OS error codes and messages.
See [ACCURACY.md](ACCURACY.md) §11 for the value range. If you need
human-readable explanations, use the text / Markdown / HTML reports.

JSON / CSV are output in preorder (parent → child). Deep hierarchies are handled
with an explicit stack, not recursion. CSV `path` is the full path from the root.

Folders excluded by `-x` or `--local-only` are shown as `(skipped)` and have
`"type": "blocked"` in JSON (their contents are not counted).

## 6. Network shares

### Windows

```sh
dskr \\fileserver\share\projects
dskr \\?\UNC\fileserver\share\data
dskr Z:\data
dskr \\fileserver\share --load low --max-entries-per-sec 500
```

- `--profile auto` (default) detects UNC / network drives.
- On actual network paths (UNC / network shares), normal deletion is disabled by
  default. With `--allow-delete` and `--allow-network-delete`, dskr collects
  file identities and deletes normal files / empty folders through the
  handle-based path (see §8). `--profile network` is a performance setting; it
  does not by itself disable deletion on a local root. Recursive deletion
  remains available with warnings (see §8).
- Over the network, apparent size is the default. Switch with
  `--metric allocated` (in the Windows network profile, the `a` key cannot
  switch unless `--metric allocated` is specified).
- `--metric shared-once` requires `--shared-blocks` and shows the size with
  shared blocks counted once within the scanned tree. When
  `shared_blocks_once` cannot be published, the TUI falls back to apparent
  size with a note, and headless output exits with an error.
- Junctions / symbolic links are not followed by default. With
  `--follow-links`, only within the same volume.
- Authentication uses only the existing OS session. dskr never prompts for or
  stores passwords.
- OneDrive and similar placeholders are not downloaded. Use
  `--skip-cloud-placeholders` to exclude them from totals.
- `--local-only` prevents scanning network locations.
- **Only specify shares you trust.**

### macOS / Linux

```sh
dskr /Volumes/nas --profile network --load low     # macOS
dskr /mnt/nas --profile network --load low         # Linux
dskr /mnt/nas --profile network --local-only
```

- `--profile auto` normally treats paths as local. For NFS / SMB and similar
  mounts, specify `--profile network` explicitly.
- `--local-only` avoids access to network filesystems detected by the OS.
- On actual network paths / network filesystems, normal TUI deletion is
  unavailable. `--profile network` alone does not disable deletion on a local
  root. Recursive deletion remains available with warnings.
- Even without `--profile network`, network mounts under a local filesystem are
  detected and identities are not collected below them.
- Network FUSE (sshfs, rclone, etc.), 9p, and autofs whose type alone cannot
  prove they are local are treated as `Unknown` and deletion is refused. FUSE
  backed by a local block device (for example ntfs-3g) is treated as local.
- If a network share cannot be detected as a network filesystem, deletion
  follows the server's permissions. Detected network mounts are refused for
  normal deletion because identities are not collected.

### Links and `--local-only`

- `--follow-links` follows symbolic links. Loop detection is provided.
- With `-x` / `--local-only`, links are not followed.
- If the root volume ID cannot be obtained, boundary checks conservatively
  restrict the scan and record an error.
- On Windows, even with `--follow-links`, only link targets within the same
  volume are followed.

## 7. Load control

### `--load` presets

| Preset | Threads (local) | Threads (network) | nice | I/O priority | Rate limit |
|---|---|---|---|---|---|
| `low` | logical CPUs / 4 (1–8) | base / 4 (2–8) | +10 | idle | local: unlimited / network: 2,000 entries/s |
| `normal` | logical CPUs | 8–32 | none | none | unlimited |
| `max` | logical CPUs × 2 (2–64) | base × 2 (16–64) | none | none | unlimited |

- The network base thread count is `clamp(logical CPUs × 4, 8, 32)`. `low` /
  `max` divide or double this base.
- `max` increases threads for SSDs/NVMe and high-latency networks. On HDDs it may
  be counterproductive due to seek contention.
- `--threads` takes precedence over presets and is limited to 1–256.
- `--max-entries-per-sec` takes precedence over presets and has a minimum of 50.
- Individual options override the contents of `--load`.

### OS differences

- Windows: `--nice` has no effect. `--io-priority` lowers process priority and
  EcoQoS.
- macOS: `--io-priority` is unsupported (a warning is shown; only nice is
  applied).
- Linux: `--io-priority` sets ioprio. Supported architectures are x86_64 /
  aarch64.
- Other Unix: I/O priority may be unsupported.

```sh
dskr /data --load low
dskr /data --max-entries-per-sec 500 --threads 1
dskr /data --load low --max-entries-per-sec 500
```

`--pause-on-start` lets you confirm in the TUI before resuming the scan. In
headless output it is ignored with a warning.

## 8. Deletion (`--allow-delete`)

Deletion is disabled by default. Only when `--allow-delete` is specified at
startup can you delete items with `d` in the TUI.

`--allow-delete` only expresses the intent to delete; it does not guarantee
deletion. Targets that fail safety verification are not deleted (fail-closed).
`--allow-delete` is TUI-only; headless output (`--json`, `--format`, reports)
never deletes.

```sh
dskr /data --allow-delete
```

### Operation

- Pressing `d` on the selected item opens a confirmation dialog.
- Files / links are confirmed with `y`.
- Empty folders are confirmed by typing `yes` and pressing `Enter`.
- `Esc` cancels.

### Network deletion (`--allow-network-delete`)

On Windows network shares (UNC paths / mapped network drives), normal file /
empty-folder deletion is disabled by default even with `--allow-delete`.
`--allow-network-delete` (which requires `--allow-delete`) enables it as an
explicit opt-in.

```sh
dskr \\server\share --allow-delete --allow-network-delete
```

When enabled, dskr still opens the target with a deletion handle and re-verifies
FileId, kind, attributes, hard-link count, and filesystem on the same handle,
then sets the delete disposition and confirms the target is gone after closing
the handle. If verification fails, deletion is refused. dskr does not fall back
to path-based deletion for network targets.

The safety model is server-enforced. When the share exposes the read-only
attribute, read-only files and folders are refused. When it does not (for
example Samba with DOS attribute support disabled), the confirmation dialog
shows a warning and dskr follows the share's server-side ACL / permissions.
The "read-only items are never deleted" guarantee is therefore weaker on network
shares than on local NTFS / ReFS.

- Only Windows UNC paths and network drives are supported. Other network
  filesystems (NFS, SMB mounts on Unix, and so on) remain refused for deletion.
- The share must report a filesystem that passes dskr's existing NTFS check.
  Otherwise deletion is refused (a share reporting another filesystem name is
  not treated as NTFS just because it is SMB).
- With `--allow-network-delete`, the scan also collects file identities on the
  share, which adds network round trips. `--profile network`/`--load` still
  control the scan performance.
- Verification covered SMB shares. Other network redirectors on Windows use the
  same handle-based checks and server-enforced policy, but are not verified.
- Symbolic links, junctions, and other reparse points are not deleted on network
  shares.
- `--allow-network-delete` is TUI-only and does not affect headless output.

### Recursive deletion (`--allow-recursive-delete`)

`--allow-recursive-delete` requires `--allow-delete` and is TUI-only. The safety
checks, confirmation, actual deletion, and mandatory rescan are implemented.

- Non-empty folders use the OS recursive deletion API (`remove_dir_all`) and
  require typing `delete`.
- Hard refusals: root / administrator, existing protected paths (OS root,
  system directories, home directory itself), target symlink / reparse point,
  target mount point, the scan root, and a target on a read-only filesystem
  (Unix; local volumes on Windows). If Windows administrator status cannot be
  determined, the confirmation shows a warning.
- Network / `Unknown` filesystems and filtered scans are allowed with prominent
  warnings. Counts and sizes may be lower than the actual deletion.
- Unix may cross mount points and delete the contents of mounted filesystems,
  even if removing the mount point itself fails. This depends on traversal
  order; the contents may remain.
- Windows removes reparse links (junctions / symlinks) themselves; the target is
  not deleted in the current implementation. Untested reparse types are not
  guaranteed.
- File IDs are not checked for recursive deletion; the target may be replaced
  between confirmation and execution.
- No progress or cancellation. If the operation hangs, terminate the process.
  After a forced termination, run `reset` / `stty sane` (Linux / macOS) or
  reopen the terminal (Windows).
- After success or failure, dskr rescans. During the rescan the previous tree is
  not shown. If the rescan fails, the tree stays cleared and is not treated as
  current.
- Partial deletion is possible; deleted items are not restored.

### Behavior and limitations (normal deletion)

- Deletion is **permanent, not a move to the trash**. It cannot be undone.
- Without `--allow-recursive-delete`, folders can be deleted **only when
  empty**. Folders with contents are not deleted. Excluded items that are not
  shown (for example with `--exclude-hidden`) also prevent deletion.
- Symbolic links / junctions are not followed; only the link itself is deleted.
- Immediately before deletion, dskr re-reads the file identity recorded during
  the scan (Unix: device / inode, Windows: 128-bit `FILE_ID_INFO` FileId or the
  tagged 64-bit file index fallback) and the link kind, and compares them. If
  they do not match, deletion is refused. Local ReFS requires the 128-bit FileId
  and does not fall back to the 64-bit index.
- A directory that is a mount point is refused before the OS removal call, even
  when the parent directory is not writable. On Unix, a target on a read-only
  filesystem is refused without attempting deletion where the mount reports it;
  Linux also detects read-only bind mounts. On Windows, local read-only volumes
  are checked before deletion, and network paths report the write-protect error
  with the same reason.
- On Windows 11 / local NTFS, ReFS, exFAT, and FAT32, regular files are opened
  with a deletion handle and re-verified on the same handle (FileId matched to
  the recorded source, kind, attributes, hard-link count, filesystem) before
  the delete request is issued. Local ReFS requires the 128-bit FileId; exFAT /
  FAT32 use the tagged 64-bit file index.
- File symbolic links, directory symbolic links, and junctions on Windows 11 /
  local NTFS and local ReFS are opened with a handle to the link itself and
  re-verified on the same handle (FileId, volume, reparse tag, DIRECTORY
  attribute, READONLY, hard-link count, filesystem) before the delete request
  is issued. The link target is not opened.
- Windows link deletion accepts only the reparse tags
  `IO_REPARSE_TAG_SYMLINK` (file / directory) and
  `IO_REPARSE_TAG_MOUNT_POINT` (junction with the DIRECTORY attribute). Unknown
  reparse tags such as OneDrive placeholders, links whose attribute combination
  does not match, links with a hard-link count other than 1, READONLY links, and
  links on unsupported filesystems are refused. Network shares never allow link
  deletion, including SMB ReFS shares.
- Windows 11 handle-based deletion refuses regular files whose hard-link count
  is not 1, read-only files, directories, and unsupported filesystems (network
  ReFS / exFAT / FAT32 shares are refused).
- On Windows local NTFS / ReFS / exFAT / FAT32, empty directories are also
  verified and deleted on the same handle. Other local filesystems keep the
  existing non-recursive directory path.
- Windows 10 handle-based deletion is not verified. It is not guaranteed to work
  on Windows 10.
- Normal Windows directories are also deleted only when empty. Non-Windows links
  keep the existing deletion path. If handle acquisition, verification, or the
  delete request fails on a Windows link, dskr does not fall back to path-based
  deletion such as `DeleteFileW` / `RemoveDirectoryW`.
- If the file identity cannot be obtained, or cannot be obtained during either
  the scan or the delete attempt, deletion is refused.
- On actual network paths, identity collection and normal deletion depend on the
  platform. Windows network shares require `--allow-network-delete`; without it
  deletion is unavailable even when `--profile local` is specified. Other
  network filesystems (NFS, SMB mounts on Unix, and so on) are still refused.
  `--profile network` is a performance setting; it does not by itself disable
  deletion on a local root.
- When the root is a local filesystem, network mounts such as NFS / SMB under it
  are detected and identities are not collected below them.
- Network FUSE (sshfs, rclone, etc.), 9p, and autofs whose type alone cannot
  prove they are local are treated as `Unknown` and deletion is refused. FUSE
  backed by a local block device (for example ntfs-3g) is treated as local.
- Deletion is also unavailable on special filesystems that do not provide
  identities.
- Without `--allow-recursive-delete`, folder deletion is non-recursive: only
  empty folders are deleted, and folders containing contents, mount points, or
  mount boundaries are not deleted.
- Link nodes reached with `--follow-links` are deleted as the link itself only
  on Windows 11. The link target's files, directories, and contents are not
  deleted. On non-Windows platforms, deletion is still refused to avoid
  inconsistent counts.
- Descendants reached through a link with `--follow-links` are not deleted. To
  delete items under the link target, scan the link target directly as the root.
- Protected paths such as the OS root, system directories, and the home directory
  itself are not deleted. Regular files and projects under the home directory
  can be deleted.
- If the scan root is a symbolic link / junction, `--allow-delete` is disabled.
  Specify the real path. Deletion mode is also disabled when the scan root
  contains `..`.
- Links in the middle of the scan root are treated as the specified path. To
  inspect the real path, specify the real path.
- Without `--allow-recursive-delete`, folders containing mount points or mount
  boundaries are not deleted. With it, Unix may cross mount points.
- After a successful normal deletion, the list and totals on screen are updated
  immediately. Recursive deletion always triggers a rescan.
- On Unix, when one side of a hard link is deleted, the allocated size is
  transferred to the remaining link.
- Only children of the currently open folder can be deleted. The scan root
  itself cannot be deleted.
- Items cannot be deleted while scanning.
- Without `--allow-recursive-delete`, items not shown in the list
  (`--exclude` / `--exclude-hidden` / `--min-size` / `--max-depth` /
  `--max-nodes` / cloud placeholders, etc.) prevent folder deletion because the
  folder is not empty. With it, the OS recursive deletion also removes those
  hidden items.
- If deletion fails, dskr shows "not deleted". If the final state cannot be
  confirmed, it shows "rescan" and does not retry automatically. The tree is not
  rescanned automatically; restart dskr if needed.
- The file ID and link kind captured during the scan are re-checked immediately
  before deletion. The parent directory identity captured during the scan is
  also re-checked. On Windows, the parent is opened through a handle; a
  non-directory or reparse-point parent is refused. A missing parent identity is
  also refused.
- Deletion results are reported separately as success / refused / failed
  (partial deletion is possible) / pending delete / unknown final state. A
  pending or unknown final state is not shown as success.
- On Windows, if another process holds the file / link open with
  `FILE_SHARE_DELETE`, the delete request may become a pending delete. dskr
  reports it as pending, does not treat it as success, and asks for a rescan.
- Normal deletion does not delete files / links with the Windows read-only
  attribute, and does not change the attribute. Recursive deletion delegates to
  the OS: Windows 11 local NTFS / ReFS can delete read-only files, while
  exFAT / FAT32 and the tested SMB NTFS / ReFS shares can fail and leave them
  behind (known limitation). On Windows network shares, the recursive-delete
  confirmation warns about this, and an access-denied failure includes a hint
  that read-only files on SMB can cause failure and are not changed.
- Windows link deletion is verified on Windows 11 / local NTFS and local ReFS
  (file / directory symlinks, dangling symlinks, and junctions). Windows 10,
  FAT / exFAT, and UNC / network drives are out of scope.
- On Windows local exFAT / FAT32, VHDX tests confirmed that the tagged 64-bit
  file index is available and stable, and normal file / parent-aware empty
  directory deletion succeeds and is revalidated on the deletion handle.
- On Windows 11 local ReFS, tests confirmed that 128-bit `FILE_ID_INFO` FileId
  is available and stable, normal file and empty-directory deletion (including
  parent-ID checks) succeed, wrong IDs are refused, read-only files are refused
  without changing attributes, links and junctions are deleted while keeping
  their targets, nested recursive deletion succeeds, and recursive deletion
  removes a read-only file. A 64-bit-only identity is refused for local ReFS
  deletion. Sparse files and files with ReFS integrity streams keep OS
  `AllocationSize`, can be deleted, and read-only integrity files are refused
  without changing attributes. ReFS allocation size uses OS `AllocationSize`
  (8-byte rounding up to one cluster, cluster rounding above). On local NTFS, the native directory
  enumeration path keeps tagged 64-bit IDs and deletion revalidates them with
  the same source. A remote SMB ReFS share still returns `ReFS`, reports
  `FileRemoteProtocolInfo` unavailable (998), and refuses handle-based
  normal-file / empty-directory deletion with `unsupported_fs`.
- `IO_REPARSE_TAG_MOUNT_POINT` is treated as a junction with the DIRECTORY
  attribute. Volume mount points are not individually verified. Only the
  reparse point itself is deleted; the target volume and contents are not
  deleted.
- If handle acquisition, verification, or the delete request fails on a Windows
  link, dskr does not fall back to path-based deletion.
- Normal deletion is refused on actual network paths / network filesystems.
  Recursive deletion allows network / `Unknown` targets with a prominent
  warning.
- Neither deletion mode can be combined with headless output such as
  `--no-tui` / `--format` / `--json`.

> **Note**: Back up important data beforehand.

## 9. Troubleshooting

### Few or no results

- If permissions are insufficient, check the error list with `E`.
- Files whose allocated size cannot be obtained use apparent size and are
  recorded in the error list.
- Hidden and system files are included by default. Use `--exclude-hidden` if they
  are not wanted.
- Check whether `--min-size` is excluding small files.
- Check whether `--max-depth` is cutting off deep levels.
- When the `--max-nodes` limit is reached, children are omitted and `truncated`
  is shown.

### The scan is slow or stuck

- On networks, try `--load low` or `--max-entries-per-sec 500`.
- `Esc` cancels. If it does not respond, press `q` → `y` to force quit.
- `allocated` over the network can be slow. Consider `--metric logical`.

### Handling long paths on Windows

- dskr automatically converts long paths to extended-length notation.
- To specify explicitly, use `\\?\UNC\server\share\...`.

### Excluding OneDrive items

- On Windows, specify `--skip-cloud-placeholders`.
- On macOS / Linux this option is not shown.

### An I/O priority warning appears on macOS

- macOS does not support `--io-priority`.
- Use `--nice` or `--load low`.

### An I/O priority warning appears on Linux

- ioprio is supported on x86_64 / aarch64.
- On other architectures, use `--nice`.

### Colors are not shown

- Specify `--color always`.
- On Windows, use a color-capable terminal such as Windows Terminal.

### Cannot delete

- Check that dskr was started with `--allow-delete`. For non-empty folders,
  also check `--allow-recursive-delete`.
- On actual network paths / network filesystems, normal deletion is unavailable
  unless the target is a Windows network path and dskr was started with
  `--allow-network-delete`. Unix network mounts are still refused; copy to a
  local filesystem first. `--profile network` is a performance setting; it does
  not by itself disable local deletion.
- Normal deletion refuses filesystems such as FUSE / 9p / autofs treated as
  `Unknown`. Recursive deletion allows them with warnings.
- For normal deletion, if a file was replaced after the scan, or its identity
  cannot be obtained, deletion is refused for safety. Restart dskr to check the
  latest state.
- Without `--allow-recursive-delete`, non-empty folders are not deleted. The
  same applies when there are excluded items that are not shown (for example
  with `--exclude-hidden`). With it, recursive deletion is allowed with the
  documented warnings.
- Check the Windows read-only attribute, permissions, and network share
  permissions.
- On Windows exFAT / FAT32 and on the tested SMB NTFS / ReFS shares, recursive
  deletion can fail with access denied when the tree contains a read-only file.
  dskr does not clear the read-only attribute; the read-only file may remain
  (known limitation). Clear the attribute before deleting if necessary.
- If the final state of a deletion is unknown, restart dskr to check the latest
  state. No automatic retry is performed.

### Cannot specify a network path

- UNC paths are supported on Windows only.
- On macOS / Linux, specify the mounted path (`/Volumes/...`, `/mnt/...`, etc.).
- For network mounts, specify `--profile network`.

### `--allow-delete` causes an error

- `--allow-delete` is TUI-only.
- It cannot be combined with `--no-tui` / `--format` / `--json` / `--csv` /
  `--output` / `--top`.

## 10. Security and privacy

- dskr itself has no network client code and sends no telemetry. It accesses
  only the paths you give it.
- If a path is on an OS-mounted network filesystem (UNC path / network drive,
  NFS, SMB/CIFS, WebDAV, AFP, FTP, FUSE, 9p, etc.), the OS performs the network
  I/O. `--local-only` avoids network filesystems that dskr can detect;
  detection is OS-dependent and not complete. On Unix, use `--profile network`
  for NFS / SMB and similar mounts when automatic detection is not available.
- Network-backed block devices such as iSCSI, NBD, and Ceph RBD appear as local
  filesystems. dskr cannot distinguish them, so scanning and deletion may treat
  them as local.
- Read-only by default. Unless `--allow-delete` is specified, dskr does not
  delete, move, or change attributes, and does not open file contents.
- Hidden files (`.ssh`, `.env`, etc.) and Windows system files are included in
  lists, totals, and output by default. Use `--exclude-hidden` to exclude them.
- With `--allow-delete`, deletion goes through a confirmation dialog and is
  permanent.
- Control characters in file names and error messages are sanitized before
  display (to prevent terminal control and clipboard operations).
- Markdown / HTML escape file names; HTML does not reference external CSS / JS /
  images.
- JSON / CSV sanitize control characters and spreadsheet formulas. On Unix,
  files are created with mode 0600 and symbolic links are not followed.
- The TUI `e` key confirms the settings before saving and does not overwrite
  existing files.

## 11. Appendix: default values

| Item | Default |
|---|---|
| `--load` | `normal` |
| `--profile` | `auto` |
| `--threads` | Preset / adjusted automatically on networks |
| `--nice` | none |
| `--io-priority` | none |
| `--max-entries-per-sec` | unlimited (`low` is 2,000 on networks only) |
| `--max-nodes` | 5,000,000 (`0` is effectively unlimited) |
| `--min-size` | 0 |
| `--max-depth` | none |
| `--follow-links` | disabled |
| `--local-only` | disabled |
| `-x`, `--one-file-system` | disabled |
| `--exclude` | none |
| `--exclude-hidden` | disabled (hidden and system files are included) |
| `--skip-cloud-placeholders` | disabled (shown on Windows only) |
| `--metric` | `auto` |
| `--format` | none (TUI; `report` when headless) |
| `--output` | standard output |
| `--depth` | format-specific default |
| `--sort` | `size:desc` |
| `--units` | `iec` |
| `--unit` | `auto` |
| `--ascii` | disabled |
| `--color` | `auto` |
| `--json` / `--csv` | none |
| `--top` | format-specific default |
| `--no-tui` | disabled |
| `--pause-on-start` | disabled |
| `--allow-delete` | disabled |
| `--allow-network-delete` | disabled (requires `--allow-delete`) |
| `--allow-recursive-delete` | disabled (requires `--allow-delete`) |
| `--lang` | resolved from the environment / OS (English if unresolved) |
| `--config` | none (user config path is loaded if it exists) |
| `--no-config` | disabled |

## 12. Installing Linux packages

Linux packages are static musl binaries and do not depend on the glibc version.

```sh
# Debian / Ubuntu
sudo apt install ./dskr_0.7.11-1_amd64.deb

# RHEL / Fedora / openSUSE
sudo dnf install ./dskr-0.7.11-1.x86_64.rpm
```

Using the tar.gz:

```sh
tar -xzf dskr-0.7.11-linux-x86_64.tar.gz
cd dskr-0.7.11-linux-x86_64
./dskr --version
```

Packages are unsigned. Verify the SHA-256 of the downloaded file before
installing. Licenses are included in each package's `LICENSE`, `LICENSE-MUSL`,
`LICENSE-RUST-MIT`, `LICENSE-RUST-APACHE`, and `THIRD-PARTY-LICENSES.md`. These
are for the project's download distribution, not for official repositories.

The packages bundle both the English documents (`README.md`, `USAGE.md`,
`ACCURACY.md`) and the Japanese documents (`README.ja.md`, `USAGE.ja.md`,
`ACCURACY.ja.md`).

## 13. Installing macOS packages

macOS packages are universal2 tar.gz files containing both Apple Silicon and
Intel binaries.

```sh
tar -xzf dskr-0.7.11-macos-universal2.tar.gz
cd dskr-0.7.11-macos-universal2
xattr -d com.apple.quarantine ./dskr   # if downloaded with a browser
./dskr --version
```

`xattr` removes the Gatekeeper quarantine attribute. Packages are not notarized
by Apple. Licenses are included in `LICENSE`, `LICENSE-RUST-MIT`,
`LICENSE-RUST-APACHE`, and `THIRD-PARTY-LICENSES.md`.

The packages bundle both the English documents (`README.md`, `USAGE.md`,
`ACCURACY.md`) and the Japanese documents (`README.ja.md`, `USAGE.ja.md`,
`ACCURACY.ja.md`).

## Related documents

- [README.md](README.md): overview and quick start
- [ACCURACY.md](ACCURACY.md): measurement specification and accuracy
- [DEVELOPMENT.md](https://github.com/QuunQuickKick/dskr/blob/main/DEVELOPMENT.md): build, packaging, release, and CI
- [BENCHMARKS.md](https://github.com/QuunQuickKick/dskr/blob/main/BENCHMARKS.md): performance reference data
- [README.ja.md](README.ja.md) / [USAGE.ja.md](USAGE.ja.md) / [ACCURACY.ja.md](ACCURACY.ja.md):
  Japanese documents
- `dskr --help`: option list for the running OS
