# Verification records

This directory records dskr verification results from each environment.
The same policy applies to Windows, WSL, Linux, and macOS.

## Purpose

- Share real-machine, WSL, and CI results with environment, date, and version.
- Keep PASS, FAIL, SKIP, and not-run items distinguishable.
- Keep details here; release summaries stay in `CHANGELOG.md`.

## Files

- One file per environment when records exist (for example, `windows.md`,
  `wsl.md`, `linux.md`, `macos.md`, `ci.md`).
- Add new records at the top of the environment file.
- Use [TEMPLATE.md](TEMPLATE.md) for the record format. Entries may be written
  in Japanese or English.

| Environment | Record |
|---|---|
| Windows 11 / NTFS, ReFS, exFAT, FAT32 | [windows.md](windows.md) |
| WSL | [wsl.md](wsl.md) |
| Linux (native) | not recorded |
| macOS | not recorded |
| CI (GitHub Actions) | [ci.md](ci.md) |

## Required fields

| Field | Content |
|---|---|
| Date | `YYYY-MM-DD` (JST) |
| Environment | OS name, version / build, architecture |
| Filesystem | NTFS, ext4, APFS, etc. |
| Privilege | Standard user / administrator / root |
| dskr | Version (commit when not a release tag) |
| Command | Minimal reproducible command |
| Result | PASS / FAIL / SKIP counts and key facts |
| Not run | Items not executed |
| Limitations | Known limits or environment differences |

## Sanitization

- Do not write user names, host names, machine names, IP / MAC addresses,
  serial numbers, or license keys.
- Replace absolute paths with `<root>`, `%TEMP%`, `$TMPDIR`, or `~`.
- Do not commit logs, transcripts, or raw command output.
- Record only counts, results, and error categories.
- Do not include screenshots with private information.
- CI run IDs are public and may be recorded.
- Write `unknown` or "not verified" when a value is unavailable.

## Adding a record

1. Copy [TEMPLATE.md](TEMPLATE.md).
2. Add it to the top of the environment file. Create the file if needed.
3. Update the table above.
4. Run `cargo test --test privacy` and `cargo test --test docs_links`.
