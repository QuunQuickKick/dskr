# dskr Measurement Specification and Accuracy

This document explains how dskr counts "size" and when it does not match tools
such as `du`.

> Japanese: [ACCURACY.ja.md](ACCURACY.ja.md) · Overview: [README.md](README.md) ·
> Usage: [USAGE.md](USAGE.md)

Target version: 0.7.10

## 1. Two kinds of size

dskr counts the following two sizes separately.

| Name | Meaning | Main source |
|---|---|---|
| allocated (disk usage) | The amount actually occupied on disk | Unix: `st_blocks × 512` / Windows: allocation size |
| logical (apparent size) | The size visible as the file length | The length in the file metadata |
| shared-once (experimental) | Allocated size with clone / reflink extents counted once inside the scan | Linux `--shared-blocks` (FIEMAP), Windows local ReFS (`FSCTL_GET_RETRIEVAL_POINTERS_AND_REFCOUNT`), baseline fallback |

The report's "Total" uses the one selected with `--metric`. JSON / CSV contain
both. The experimental `--metric shared-once` requires `--shared-blocks`; it
uses the per-node `shared_once` value and the JSON `metric` field becomes
`shared-once`. When the value cannot be published, the TUI falls back to
logical and headless output exits with an error.

### Unix

- `st_blocks` is the number of allocated blocks reported by the filesystem.
- For sparse files, allocated is smaller than logical.
- On compressed filesystems, the post-compression occupancy is reflected in
  allocated.

### Windows

- For NTFS-compressed and sparse files, the compressed / actual occupied size
  is treated as allocated.
- NTFS uses the same allocated size as `GetCompressedFileSizeW`, including
  NTFS-compressed and sparse files.
- exFAT and FAT32 use `FILE_STANDARD_INFO.AllocationSize`, which is the
  cluster-rounded allocation. `GetCompressedFileSizeW` returns the apparent
  size on those filesystems and is not used for the allocation value.

### When the size cannot be obtained

If allocated cannot be obtained, the apparent size is used instead and the item
is recorded in the error list. When JSON `allocated_collected` is `false`,
`allocated` is not the actual allocated size.

In the Windows network profile, allocated is not obtained by default to avoid
extra requests to the server. `allocated_collected` is also `false` in that
case.

## 2. Hard links

Multiple paths that refer to the same underlying file are called hard links.

- allocated is counted once per underlying file within the scan scope.
- logical is added per path. When the same content has multiple names, the
  logical total becomes larger than the actual amount of data.
- The key is `(device, inode)` on Unix and `(volume serial, file index)` on
  Windows.
- The representative path used for allocated is chosen deterministically by
  path order from the root. Per-folder allocated is aggregated to this
  representative path; the overall total does not change.
- In the Windows network profile, hard-link detection is not performed to avoid
  additional handle opens.
- If another hard link exists outside the scan scope, the link inside the scope
  is counted as an ordinary file.

If you use `--allow-delete` in the TUI and delete the hard link that was counted
for allocated, the allocated size is transferred to a remaining link.

## 3. Directories

dskr's totals focus on file and link sizes.

- Blocks occupied by the directory's own metadata are in principle not included
  in totals.
- `du -s` includes the directory's own blocks, so in places with many small
  files or directories dskr may report a smaller value. On FAT / exFAT with
  large clusters, each directory can occupy a whole cluster, so the difference
  can be larger.
- The folder count is the number of directories in the aggregation; the
  directory's own size is not included.

## 4. Symbolic links and junctions

- By default, link targets are not followed.
- The link itself is treated as `other`; allocated is 0, and logical is the
  link's metadata length (the meaning differs by OS).
- With `--follow-links`, link targets are followed. On Windows and in the
  network profile, only targets within the same volume are followed.
- Loops and duplicates of the same directory are detected and counted once.
- With `-x` / `--local-only`, links are not followed.
- On Windows 11 / local NTFS and local ReFS, link nodes whose contents were
  followed with `--follow-links` can also be deleted from the TUI as the link
  itself only.
  The link target's files, directories, and contents are not deleted. On
  non-Windows platforms, TUI deletion is still refused to avoid inconsistent
  counts.

## 5. Sparse, compressed, clone / reflink

| Kind | allocated | logical | Notes |
|---|---:|---:|---|
| Regular file | Actual occupancy | File length | |
| Sparse file | Occupancy excluding holes | File length | Unix `st_blocks`, Windows allocation size (compressed size for NTFS) |
| NTFS compression | Post-compression occupancy | Original file length | |
| APFS clone | Value reported per file | File length | Shared blocks are not deduplicated |
| Btrfs / XFS reflink | Value reported per file | File length | Deduplicated with `--shared-blocks` on verified Linux Btrfs; otherwise not |
| ReFS block clone | Value reported per file | File length | Deduplicated with `--shared-blocks` on Windows local ReFS |

APFS clones and Btrfs / XFS reflinks allow multiple files to share the same
physical blocks. dskr does not detect these sharing relationships, so the
allocated total may be larger than the actual physical usage.

The experimental `--shared-blocks` adds `shared_blocks_once`, which counts
shared blocks once inside the scanned tree. The meaning of `allocated` does not
change. `shared_blocks_exact=true` means every namespace is exact: a
filesystem classified as non-sharing (including Windows local exFAT / FAT32),
the verified Linux Btrfs single-device profile (data profile single, no mixed
block groups, non-zoned, 4096-byte sectorsize, and regular written extents), or
Windows local ReFS. On Windows local ReFS, `FSCTL_GET_RETRIEVAL_POINTERS_AND_REFCOUNT`
returns VCN -> LCN extents; dskr multiplies LCNs by the volume cluster size and
deduplicates physical ranges within the `(volume serial, cluster size)`
namespace. Sparse holes (`LCN = -1`) are skipped. Before querying, the handle's
FileId (from `FILE_ID_INFO`) must match the 128-bit scan-time FileId
(`WindowsFileId128`, taken from the native directory record on local ReFS); a
mismatch returns `changed_during_scan`, and a missing or non-128-bit FileId on
either side returns `query_failed`. The handle snapshot must also match the
scanned size, creation / last-write time, and attributes (else `query_failed`).
After the query the same handle is checked again including the change time, so
a changed file yields `changed_during_scan`. Resident files whose allocated
size is not a cluster multiple, extent queries that fail, FileId identity
failures, and range-union mismatches fall back to baseline (`unsupported_extent`
/ `query_failed` / `changed_during_scan`).
Windows local NTFS (which has no block-cloning API queried here) and network
paths report `UnverifiedAddressSpace` / `shared_blocks_exact=false` and use the
baseline; network paths never issue the FSCTL. Other Btrfs profiles and
optional/unknown filesystems report `shared_blocks_exact=false` and use a
baseline. SquashFS and NTFS are treated as optional because they may deduplicate
internally. Concurrent extent-map changes such as Btrfs balance, Windows ReFS
snapshots, or out-of-band dedupe during the scan are not detected; exact refers
to a stable snapshot. A namespace containing a file whose extents cannot be
analysed, an unsupported extent, or an exceeded resource limit falls back to
the sum of `own_alloc` and sets `shared_blocks_baseline=true`. If the filesystem
type or the allocated size cannot be obtained at all, `shared_blocks_once` is
null and the report shows the value as unavailable. Clones or snapshots outside
the scan are not included. Per-node `shared_once` attributes each shared extent
to the first file in path order, so a subtree that shares extents with files
outside it can show less than its own `allocated`. It is not a subtree-local
dedup. Windows hard links are counted once before this attribution; exFAT /
FAT32 have no shared-block mechanism and report exact equal to `allocated`.

## 6. Filesystem boundaries

- `-x` / `--one-file-system` scans only volumes with the same root.
- `--local-only` does not scan network filesystems that dskr can detect.
  Detection is OS-dependent and not complete.
- Directories that are not scanned are shown as `blocked` and have size 0.
- If the root volume ID cannot be obtained, boundary checks are conservatively
  restricted and recorded in the error list.

## 7. Exclusions, limits, and cancellation

The following are intentional exclusions / limits, not errors.

- Hidden and system files (`--exclude-hidden`)
- Items matching `--exclude`
- Files smaller than `--min-size`
- Items deeper than `--max-depth`
- Items beyond `--max-nodes`

When `--max-depth` / `--max-nodes` omit items, `truncated` is set. When the scan
is cancelled, `cancelled` is set and partial results are shown.

## 8. Errors and incomplete results

In the following cases, items that could not be obtained are recorded as
errors.

- A directory cannot be opened
- An I/O error occurs during directory enumeration
- File type / metadata cannot be obtained
- The link target of `--follow-links` cannot be obtained
- The allocated size cannot be obtained

When `error_count > 0`, dskr treats the result as "incomplete". Text / Markdown
/ HTML show a warning, and JSON sets `incomplete` to `true`.

The error list keeps at most 1,000 entries to protect memory. If the total
number of errors exceeds that, JSON `errors_truncated` becomes `true`.

## 9. mtime

If the modification time cannot be obtained, the UI shows `-` and JSON shows
`null`. It is not treated as 0 (1970).

## 10. Comparison with du

Even for the same directory, the following differences can prevent matching
`du`.

| Item | `du` | dskr |
|---|---|---|
| Directory's own blocks | Included | Not included |
| Hard-link allocated | Deduplicated | Deduplicated |
| Hard-link logical | Usually deduplicated | Added per path |
| Sparse files | Uses `st_blocks` | Uses `st_blocks` |
| Symbolic links | Not followed by default | Not followed by default |
| Filesystem boundaries | Restricted with `-x` | Restricted with `-x` |
| clone / reflink | Tool / FS dependent | Shared blocks are not detected |

When comparing `--metric logical` with `du --apparent-size`, the treatment of
directories and hard-link logical values also differs.

## 11. State fields and JSON / CSV schema

JSON example:

```json
{
  "schema_version": 5,
  "dskr_version": "0.7.10",
  "generated_at": "2026-11-25T00:30:04.357Z",
  "root": "\\\\fileserver\\share",
  "root_kind": "unc",
  "volume": null,
  "profile": "network",
  "metric": "logical",
  "allocated_collected": false,
  "cancelled": false,
  "truncated": false,
  "incomplete": true,
  "errors_truncated": false,
  "blocked_folders": 0,
  "shared_blocks": false,
  "shared_blocks_once": null,
  "shared_blocks_exact": false,
  "shared_blocks_baseline": false,
  "shared_blocks_status": ["disabled"],
  "stats": { "entries": 4, "dirs": 3, "errors": 1, "elapsed_ms": 51, "threads": 12 },
  "options": { "load": "normal", "...": "..." },
  "errors": [ { "path": "...", "code": "read_dir_failed" } ],
  "tree": { "name": "…", "type": "dir", "allocated": 0, "logical": 0, "files": 0, "dirs": 0, "children": [ … ] }
}
```

`type` in `tree` is one of `dir` / `file` / `other` (links and special files) /
`blocked` (a folder not scanned because of `-x` or `--local-only`; its contents
are not counted).

`incomplete` means some items could not be obtained because of permission
errors or enumeration errors. `errors_truncated` means the error list exceeded
the limit (1,000) and was truncated. When `allocated_collected` is false,
`allocated` is not the actual allocated size (for example, in the Windows
network profile). `mtime` is `null` when it cannot be obtained.
`generated_at` is always UTC ISO-8601 in JSON; text / Markdown / HTML reports
show the generated time in the local timezone using the OS regional date/time
format.
`truncated` means the node's children were omitted by scan limits such as
`--max-depth` or `--max-nodes`; `cancelled` means the scan was cancelled.
`schema_version` is the public JSON / CSV schema version, and
`blocked_folders` is the number of folders excluded by `-x` / `--local-only`.
`volume` is `null` for network paths or when volume information is unavailable;
for local volumes it is an object with `filesystem` (string or `null`),
`total_bytes` (number or `null`), and `available_bytes` (number or `null`).
Text, Markdown, and HTML reports also show the local filesystem and free space
when available, and the TUI header shows them after a scan.
`options` is informational; its keys are not part of the stable schema. Hidden
items are included in the tree by default, and individual nodes are not marked
as hidden. Use `--exclude-hidden` when they must not appear at all.

Each element of `errors[]` has `path` and `code`. `code` is a fixed reason code
assigned by dskr (English snake_case) and is different from OS error codes and
error messages. The schema 5 (unchanged from schema 4) `code` values are:

| code | Meaning |
|---|---|
| `read_dir_failed` | Could not start enumerating the directory |
| `readdir_iter_failed` | An error occurred during directory enumeration |
| `file_type_failed` | Could not obtain the entry type |
| `metadata_failed` | Could not obtain entry metadata |
| `link_target_failed` | Could not obtain the link target metadata |
| `allocated_unavailable` | Could not obtain the allocated size; apparent size was used instead |
| `root_volume_unavailable` | Could not obtain the root volume; the `-x` / `--local-only` boundary check could not be applied |
| `worker_spawn_failed` | Could not create a worker thread |
| `worker_panicked` | A scan worker terminated abnormally |

Schema history: 1 (up to 0.5.x) used `path` + `message` in `errors[]`; 2 uses
`path` + `code`; 4 adds shared-block fields and CSV columns; 5 adds the root
`volume` object to JSON (CSV columns are unchanged; 3 is reserved for the design
drafts). Consumers should read `schema_version` and treat unknown values as an
unknown schema.

CSV header:
`path,is_dir,allocated,logical,file_count,dir_count,error_count,truncated,cancelled,scan_truncated,scan_errors,allocated_collected,scan_blocked,schema_version,shared_once,shared_blocks_exact,shared_blocks_baseline`

- `scan_blocked` is the number of folders excluded from the whole scan, and
  `schema_version` is the public schema version. JSON and CSV share the same
  number.
- Path separators use the native notation of the running OS.
- Each CSV row also contains the scan-wide state: `cancelled` /
  `scan_truncated` / `scan_errors` / `allocated_collected` / `scan_blocked` /
  `schema_version`.

## 12. Known accuracy limitations

- Shared blocks of APFS clones are not deduplicated. Btrfs / XFS reflinks and
  Windows local ReFS block clones are deduplicated only with `--shared-blocks`
  (and Btrfs only on the verified profile; Windows NTFS / network paths use
  baseline).
- The directory's own allocated blocks are not included in totals.
- Hard-link logical values are added per path.
- Allocated is not obtained on Windows networks.
- If files change during the scan, the result is a snapshot taken at each
  metadata read.
- dskr cannot exceed the accuracy of the metadata reported by the filesystem or
  OS.

## 13. Decisions as of 0.3.0

The following were fixed as the specification as of 0.3.0.

| Item | Decision |
|---|---|
| Directory's own allocated blocks | Not included in totals |
| APFS clone / Btrfs / XFS reflink | Shared blocks are not deduplicated |
| Hard-link allocated | Once per underlying file |
| Hard-link logical | Added per path |
| Deletion of links followed with `--follow-links` | Refused |
| Windows network allocated | Not obtained (`allocated_collected=false`) |

These changes alter the meaning of the numbers, so any future change is treated
as a minor version upgrade.

> This table is history as of 0.3.0. Currently, on Windows 11 / local NTFS and
local ReFS, link nodes followed with `--follow-links` can be deleted as the
link itself only. On non-Windows platforms, deletion is refused as in 0.3.0. See
"15. Identity verification during deletion" for details.

## 14. Changes in 0.4.0

- JSON / CSV output was made iterative. The output order and schema did not
  change.
- Hard-link allocated is aggregated to a deterministic representative path in
  path order from the root. The overall total does not change, but the folder to
  which allocated is attributed may change.
- Regression tests were added for TUI deletion failure, partial deletion, scan
  in progress, and root refusal.
- gdu / dua / ncdu can optionally be compared in benchmarks. External tools are
  not bundled and are never installed automatically.

## 15. Identity verification during deletion

When `--allow-delete` is specified in the TUI, dskr records each node's file
identity during the scan and re-reads it immediately before deletion for
comparison.

- Unix uses `(device, inode)`; Windows uses `(volume serial, file index)`.
- Links / junctions record the identity of the link itself and are not compared
  with the target's identity. Only the link itself is deleted. The link kind
  recorded during the scan is also kept, so a change between link and regular
  file is refused even if the identity is reused.
- File identities are collected only with `--allow-delete`. Normal TUI scans and
  headless output do not collect them. Identities and link kinds are kept per
  node, so `--allow-delete` uses about 17 MiB of additional memory per million
  nodes.
- Deletion is refused in the following cases. The errors are shown separately.
  - The file identity could not be obtained during the scan
  - The file identity could not be obtained during deletion
  - The file identity during the scan and during deletion did not match
- In the network profile (`--profile network`, or Windows UNC / network drives),
  file identities are not collected even with `--allow-delete`. The root,
  directories, files, and links all become `UNKNOWN`, and deletion is refused.
  This avoids extra network round trips and server-dependent unstable
  identities. The same applies to Windows network paths even when
  `--profile local` is specified.
- On Unix / macOS, mount boundaries under the root are detected even when the
  root is a local filesystem. When a child's `st_dev` differs from its parent,
  that filesystem is classified, and identities of the root, directories,
  files, and links under network filesystems are not collected. Under a network
  filesystem, identity collection is not re-enabled even if a local mount exists
  further inside.
- `st_dev` is not a unique identifier of a mount point; it is used only as a
  cache key for filesystem classification. When multiple mount points such as
  bind mounts share the same `st_dev`, they are the same filesystem entity and
  share the classification. For the same `st_dev`, the first determined
  `FsInfo` (the pair of `class` and `local_only_network`) is used for the rest
  of the scan.
- Linux classifies using `statfs().f_type` network lists and a local-filesystem
  allowlist. A FUSE mount backed by a local block device (for example ntfs-3g)
  is classified as local; network FUSE such as sshfs / rclone and autofs remain
  `Unknown` and deletion is refused. macOS first checks well-known network
  names, then treats macFUSE / osxfuse by source (`/dev/*` is local, otherwise
  `Unknown`), then `MNT_LOCAL`, and finally `Unknown`. Filesystems that cannot be
  determined from the type alone are treated as `Unknown` and deletion is
  refused.
- A target directory that is a mount point is refused before the OS removal
  call, so the reason is stable even when the parent directory is not writable.
  On Unix, a target on a read-only filesystem is refused with a dedicated reason
  before the call where the mount reports it; Linux also detects read-only bind
  mounts. On Windows, local volumes are checked before deletion; UNC / mapped
  network drives are not checked, and the write-protect error is mapped to the
  same reason.
- `--local-only` keeps its existing network detection separately. Network FUSE
  / 9p / autofs are still excluded; a FUSE mount backed by a local block device
  is scanned and is not removed by `--local-only`. Network FUSE remains
  `Unknown` for identity collection.
- Network-backed block devices (iSCSI, NBD, Ceph RBD, etc.) are presented as
  local filesystems. This classification cannot detect them, so scanning and
  deletion may treat them as local.
- Special filesystems that do not return identities are also treated as
  `UNKNOWN` and deletion is refused.

### Recursive deletion (0.7.0)

With both `--allow-delete` and `--allow-recursive-delete`, non-empty folders can
be deleted recursively in the TUI by typing `delete`. This path delegates to the
OS standard `std::fs::remove_dir_all`; it does not use the file-identity checks
described above.

- Unix may cross mount points and delete the contents of mounted filesystems,
  even if removing the mount point itself fails. Depending on traversal order,
  the contents may remain.
- Windows removes the reparse link itself in the current implementation; the
  target volume / directory contents remain.
- Root / administrator execution, existing protected paths, symlink / reparse
  roots, mount-point roots, and the scan root are refused. If Windows
  administrator status cannot be determined, the confirmation shows a warning
  instead of silently treating the process as non-elevated.
- On Linux, mount-point roots are detected with the `statx` mount ID, falling
  back to `st_dev`.
- On Unix, a target on a read-only filesystem is refused before
  `remove_dir_all` where the mount reports it. On Windows, local read-only
  volumes are refused; network paths rely on the OS error.
- Network / `Unknown` filesystems and filtered scans are allowed with warnings.
- On Windows 11, local NTFS and local ReFS can delete read-only files through
  `remove_dir_all`. On exFAT / FAT32, recursive deletion can fail with access
  denied when the tree contains a read-only file. On remote SMB NTFS / ReFS
  shares in the 2026-12-17 probe, recursive deletion failed with access denied
  (OS error 5) when the tree contained a read-only file; the read-only file and
  directory contents remained. dskr does not change attributes, so the
  read-only file may remain (known limitation). On Windows network shares, the
  recursive-delete confirmation warns about this, and a PermissionDenied
  failure includes an SMB / read-only hint.
- Child file identities are not verified. The target may be replaced between
  confirmation and deletion.
- Partial deletion is possible. Progress and cancellation are not provided.
- After success or failure, dskr rescans in a worker thread. The previous tree
  is not shown during the rescan. If the rescan fails at the root, the tree stays
  cleared and is not treated as current.

### Windows 11 handle-based deletion

Regular files on Windows 11 / local NTFS, ReFS, exFAT, and FAT32 are opened
with a deletion handle via `CreateFileW`, verified on the same handle, and then
`SetFileInformationByHandle(FileDispositionInfo)` is executed.

- Matches the FileId recorded during the scan using the same identity source:
  128-bit `FILE_ID_INFO` (`WindowsFileId128`) or the tagged 64-bit file index
  (`WindowsFileIndex64`). Local ReFS requires `WindowsFileId128`; a 64-bit-only
  identity is refused. exFAT / FAT32 use `WindowsFileIndex64`.
- Has no DIRECTORY attribute
- Has no reparse point attribute
- Has no `FILE_ATTRIBUTE_READONLY`
- `nNumberOfLinks == 1`
- The filesystem name is `NTFS`, `ReFS`, `exFAT`, or `FAT32` for local paths.
  On network paths only `NTFS` is accepted; network ReFS / exFAT / FAT32 shares
  are refused.

The handle is opened under the following conditions:

- `DELETE | FILE_READ_ATTRIBUTES`
- `FILE_SHARE_READ | FILE_SHARE_WRITE`
- `FILE_FLAG_OPEN_REPARSE_POINT`
- No `FILE_FLAG_BACKUP_SEMANTICS`
- No `FILE_FLAG_DELETE_ON_CLOSE`

For local paths, dskr checks whether the volume is read-only before opening the
deletion handle and refuses with `ReadOnlyFilesystem`. Extended-length local
paths (`\\?\C:\...`) are normalized for the volume check; UNC and network paths
skip the local volume check. If disposition reports `ERROR_WRITE_PROTECT`, it is
also mapped to `ReadOnlyFilesystem`.

If handle acquisition, information retrieval, verification, or disposition
fails, deletion is refused and dskr does not fall back to path-based deletion.
If `CloseHandle` fails after a successful disposition, it is distinguished as
"delete request succeeded, handle-release state unknown".

Even after `CloseHandle` succeeds, dskr re-checks the target path with
`symlink_metadata`. Deletion is complete only on `NotFound`; the following cases
are `Unknown`.

- The same FileId remains (including pending delete with another open handle)
- It was replaced by a different FileId
- The FileId cannot be obtained
- The target kind has changed
- The state cannot be determined (Access Denied / Sharing Violation, etc.)

This is a best-effort check so that pending delete is not treated as success; it
does not completely eliminate TOCTOU.

The regular-file path excludes hard links, read-only files, links / reparse
points, directories, and unsupported filesystems. Local ReFS is supported with
128-bit FileId verification; local exFAT / FAT32 are supported with tagged
64-bit file-index verification. Network ReFS / exFAT / FAT32 remain refused as
`UnsupportedFs`; Windows 10 is not verified. UNC / network NTFS shares are
verified with the same handle path only when `--allow-network-delete` is
specified (see §22). Local empty directories on NTFS / ReFS / exFAT / FAT32 are
also deleted on the same handle; other local filesystems and non-Windows links
keep the existing path-based path.

### Windows 11 handle-based deletion of links / junctions

File symbolic links, directory symbolic links, and junctions on Windows 11 /
local NTFS and local ReFS are opened with a deletion handle to the link itself,
verified on the same handle, and then
`SetFileInformationByHandle(FileDispositionInfo)` is executed. The link target is
not opened.

The handle is opened under the following conditions:

- `DELETE | FILE_READ_ATTRIBUTES`
- `FILE_SHARE_READ | FILE_SHARE_WRITE`
- `FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS`
- No `FILE_FLAG_DELETE_ON_CLOSE`

The local read-only volume precheck and `ERROR_WRITE_PROTECT` mapping apply to
links as well; the check uses the link's parent directory.

The same handle is used to verify:

- Matches the FileId recorded during the scan using the same identity source
  (128-bit `FILE_ID_INFO` or tagged 64-bit file index; local ReFS requires
  128-bit)
- Has `FILE_ATTRIBUTE_REPARSE_POINT`
- The combination of reparse tag and `FILE_ATTRIBUTE_DIRECTORY` is one of:
  - `IO_REPARSE_TAG_SYMLINK` + no DIRECTORY (file symbolic link)
  - `IO_REPARSE_TAG_SYMLINK` + DIRECTORY (directory symbolic link)
  - `IO_REPARSE_TAG_MOUNT_POINT` + DIRECTORY (junction)
- Has no `FILE_ATTRIBUTE_READONLY`
- `nNumberOfLinks == 1`
- The filesystem name is `NTFS` or `ReFS` (local only; network link deletion is
  not allowed, including SMB ReFS)
- For links recorded as `File` / `Dir` with `--follow-links`, the kind recorded
  during the scan matches `FILE_ATTRIBUTE_DIRECTORY` (`NodeKind::Other` links
  may be a file link / directory link / junction)

Tags other than `IO_REPARSE_TAG_SYMLINK` / `IO_REPARSE_TAG_MOUNT_POINT`,
combinations whose DIRECTORY attribute does not match, links with a hard-link
count other than 1, READONLY links, and links on unsupported filesystems
(including network ReFS) are refused. Unknown reparse points such as OneDrive
placeholders are also refused.

If handle acquisition, information retrieval, verification, or disposition
fails, deletion is refused and dskr does not fall back to path-based deletion
such as `DeleteFileW` / `RemoveDirectoryW`. If `CloseHandle` fails after a
successful disposition, it is distinguished as "delete request succeeded,
handle-release state unknown".

For links / junctions too, after `CloseHandle` succeeds, dskr re-checks the path
of the link itself. Deletion is complete only on `NotFound`; if the link remains
or the state cannot be determined, it is `Unknown`. The link target's actual
data is not deleted. This check is best-effort and does not completely eliminate
TOCTOU.

`IO_REPARSE_TAG_MOUNT_POINT` is treated as a junction with the DIRECTORY
attribute. Volume mount points are not individually verified. Only the reparse
point itself is deleted; the target volume and contents are not deleted.

Local ReFS link deletion (file / directory symlinks, dangling symlinks, and
junctions) is verified on Windows 11. Windows 10 and FAT / exFAT are not
verified for link deletion. UNC / network shares are not deleted as link nodes.
Special files not recorded as Windows links keep the existing path-based path.

### Scope of normal directory deletion

Without `--allow-recursive-delete`, dskr does not perform recursive deletion of
normal directories. Only empty directories can be deleted. dskr uses
`fs::remove_dir` (Unix `rmdir` / Windows `RemoveDirectoryW`) and does not use
`remove_dir_all`.

- Non-empty directories, and directories containing excluded items (for example
  with `--exclude-hidden`) or items outside the scan limit, are not deleted.
  Even if they are not displayed, if an item exists on the filesystem, deletion
  fails and nothing is deleted.
- Mount points fail to delete with `EBUSY` and similar. Directories containing
  mount points are non-empty and are not deleted. This prevents the deletion
  scope from expanding into mounts or other volumes that were not visible
  during the scan.
- Descendants reached through a link with `--follow-links` are not deleted.
  Deleting the link itself is allowed only through the existing verified paths
  (Windows 11 / local NTFS and ReFS links, Unix empty links).
- Protected paths such as the OS root, system directories, and the home
  directory itself are not deleted. The protection scope distinguishes Exact
  (the path itself) from Subtree (everything below it).

With `--allow-recursive-delete`, these normal-deletion restrictions are replaced
by the recursive-deletion rules above. In particular, Unix may cross mount
points and filtered items are also deleted.

### Remaining TOCTOU risks

File identity verification and the actual deletion are separate operations. It
is impossible to completely eliminate the possibility that the target is
replaced between verification and deletion.

For regular files and links / junctions on Windows 11 / local NTFS and ReFS,
identity verification and `SetFileInformationByHandle` are performed on the same
handle
opened with `CreateFileW`, so replacement through path re-resolution after the
open is prevented. However, if a FileId is reused between the scan and opening
the handle, an identity match alone cannot detect it.

Unix has no portable API to "atomically unlink the same target after comparing
identities". Special files not recorded as Windows directories / links are also
path-based. These minimize the race window by deleting immediately after
verification. The normal deletion path does not use `remove_dir_all`; mount
crossing is a risk specific to recursive deletion (see above).

Link ancestors of `--follow-links` are refused both by the record from the scan
and by the ancestor check at deletion time. However, it is impossible to
completely eliminate races where the target or an ancestor is replaced between
the ancestor check and `unlink` / `rmdir`. Normal directory deletion is
empty-only, so recursive crossing does not occur on that path, but file deletion
may fail to detect a path swap to the same inode. Intermediate links contained
in the scan root path are treated as the path specified by the user. Recursive
deletion does not re-check child identities.

Normal deletion removes a single target and does not produce a partial deletion
of multiple targets. Recursive deletion can leave a partial state, as described
above. Unknown final states can occur due to Windows `CloseHandle` failure or
pending delete.

Also, if the OS reuses the same inode / file index immediately after deletion,
comparing identities alone cannot distinguish the new file from the original.
Changes in link kind or file kind are refused by the kind check, but there is a
remaining risk if the target is replaced by the same kind of file and the
identity is reused.

Filesystem classification is based on `statfs` and `st_dev` at scan time. If
mounts are added, removed, or replaced during the scan, later classification may
differ from the start of the scan. Normal deletion re-verifies file identities,
so a replacement with a different entity is refused; recursive deletion does not
perform this check. Mount changes during the scan are not themselves detected.

## 16. Deep JSON / CSV output

JSON / CSV output uses an explicit stack rather than recursion, in preorder.
Memory usage is proportional to the number of nodes, and stack overflow from
deep hierarchies does not occur.

- JSON `tree` stores children in the parent node's `children` array.
- Sibling order in the `children` array follows the scan registration order;
  the text/TUI views sort by size. Large directories are registered in chunks,
  so do not rely on sibling order as a stable contract.
- CSV outputs one node per line after the header, starting with the root and
  then children.
- CSV `path` is the full path from the root. Path building reuses a single
  buffer to avoid reallocating with `join` per row. The output content is
  unchanged.
- JSON is fully re-parsed with typed structures to verify types, parent-child
  relationships, sibling order, special characters, `incomplete` /
  `errors_truncated`. A 10,000-level hierarchy is fully parsed with a dedicated
  64 MiB stack, and reaching the deepest node is also verified.
- CSV verifies the row count and the deepest path.
- In deep hierarchies each CSV row becomes longer, so the output size can be on
  the order of `nodes × depth`. This is a property of the output format.
- If a file name is not UTF-8, JSON / CSV use `to_string_lossy`, which produces
  replacement characters. The path itself is not changed on the OS.

## 17. Changes in 0.5.0

- Before TUI deletion, dskr now re-verifies the file identity and link kind
  recorded during the scan. Replacement, identity retrieval failure, and kind
  changes refuse deletion.
- Documented that directory deletion verifies only the directory's own identity
  and deletes the state of its contents at the time of deletion.
- Strengthened deep-hierarchy tests for JSON / CSV, verifying re-reading
  10,000-level JSON and the CSV row count / deepest path.
- Changed CSV path building to reuse a buffer. Output content is unchanged.
- Added downloadable Linux tar.gz / .deb / .rpm and macOS universal2 packages.
  These are not for official distribution repositories.
- Added musl libc / Rust standard library license notices to distribution
  packages.

## 18. Changes in 0.5.1

- Strengthened filesystem classification so that file identities are not
  collected on network mounts or unknown filesystems.
- Changed Windows 11 / local NTFS regular-file deletion to verify on the same
  handle and then set `SetFileInformationByHandle(FileDispositionInfo)`.
- Changed Windows 11 / local NTFS file symbolic link, directory symbolic link,
  and junction deletion to verify on the same handle of the link itself. The
  link target is not opened or deleted.
- Verifies the target's FileId, volume, reparse tag, DIRECTORY attribute,
  READONLY, hard-link count, and filesystem, and refuses deletion when the target
  cannot be confirmed safely.
- If Windows handle-based deletion fails, dskr does not fall back to path-based
  deletion such as `DeleteFileW` / `RemoveDirectoryW`.
- Windows link nodes recorded with `--follow-links` now delete the link itself,
  not the link target.
- Environments other than Windows 11 / local NTFS, Windows 10, ReFS, FAT, exFAT,
  UNC, recursive deletion of normal directories, and unsupported reparse points
  are out of scope.

## 19. Deletion safety hardening in 0.5.2

- Stopped recursive deletion of normal directories; only empty directories are
  deleted.
- Stopped using `remove_dir_all` for normal Unix / Windows directories.
- Refuses deletion of descendants reached through links with `--follow-links`.
- Added protected paths such as the OS root, system directories, and the home
  directory itself. Regular files and projects under the home directory can be
  deleted.
- Deletion results are now distinguished as "refused", "failed", "partially
  deleted", and "unknown final state".
- In Windows handle-based deletion, pending delete is detected best-effort after
  `CloseHandle`, and cases where completion cannot be confirmed are treated as
  `Unknown`. With `Unknown`, the tree is not detached and no automatic retry is
  performed.
- Maintains refusal of UNC / network / Unknown deletion.
- Disables `--allow-delete` when the scan root is a symbolic link / junction.
- Pending-delete detection is best-effort post-checking after `CloseHandle` and
  does not completely eliminate TOCTOU.
- Verification: local fmt / clippy / test / MSRV 1.85. Tests with Linux tmpfs /
  bind mount confirmed that mount boundaries are not crossed.
- On Windows 11 Home 25H2 (10.0.26200) / NTFS, 25 PASS, 0 FAIL, 4 SKIP as both
  non-administrator and administrator. Confirmed that pending delete (regular
  file, file symlink, directory symlink, junction) is treated as `Unknown` and
  the tree is not detached.
- In the administrator environment before the fix, 21 PASS / 1 FAIL / 4 SKIP
  confirmed pending delete.
- macOS real-hardware verification has not been performed.
- CI: Run `46108609825` succeeded (Linux / macOS / Windows, MSRV, packages,
  Linux mount tests). The Windows pending-delete test also succeeded.

## 20. Deletion safety in 0.7.7 (Phase 0-2)

- Separates identity availability (the API returned a value) from trust (the
  value is safe to use for identity matching). An observable value alone is not
  sufficient to enable deletion.
- Adds a capability model and keeps network / unknown deletion disabled. The
  normal deletion path re-checks the capability at delete time; Unix also
  reclassifies the filesystem at delete time.
- Windows handle-based deletion and path-based directory deletion confirm the
  result with a fresh `FILE_READ_ATTRIBUTES` handle. Only
  `ERROR_FILE_NOT_FOUND` is treated as confirmed. `ERROR_PATH_NOT_FOUND` is
  unknown; access / sharing / lock failures and a remaining same FileId are
  reported as pending delete, not success.
- Verifies the parent directory FileId captured during the scan. Windows opens
  the parent with a handle and rejects a non-directory or reparse-point parent.
  Unix uses `symlink_metadata` as a best-effort check. Missing parent identity
  is refused.
- The parent check is detection, not path binding. The race between parent
  verification and the later target reopen remains; relative-open binding is a
  future item.
- Normal empty-directory deletion on Windows local exFAT / FAT32 was verified
  with VHDX: FileId was available, parent-aware deletion succeeded, and normal
  file deletion was refused. ReFS on a Windows 11 local VHDX (4096 bytes/cluster)
  was also verified: 64-bit FileId was available and stable, parent-aware empty
  directory deletion succeeded, wrong parent identity was refused, normal file
  deletion was refused (`unsupported_fs`), nested recursive deletion succeeded,
  and recursive deletion removed a read-only file. ReFS reports OS
  `AllocationSize` with 8-byte rounding up to one cluster and cluster rounding
  above that. TUI-level non-NTFS deletion, SMB / NFS, and network deletion
  remain out of scope or unverified unless noted in §22.
- Windows local NTFS normal-file / link deletion remains handle-based;
  path-based fallback is not used.
- Verification: `cargo test` (349 unit tests plus integration tests), fmt, and
  clippy lib/bins. The non-NTFS VHDX rerun reported `PASS: 6 FAIL: 0 SKIP: 1`;
  each filesystem passed 9 / 9 volume tests and 33 / 33 non-skipped Windows
  harness checks.

## 21. Capability scope and per-target UI in 0.7.7 (Phase G)

- `--profile network` is a performance setting. It no longer suppresses
  identity collection or deletion on a local root. Actual network roots
  (Windows UNC / mapped drives) and Unix per-volume `FsClass` classification
  determine deletion capability.
- The app evaluates `DeleteCapabilities::for_target` at delete time and blocks
  per target. `NetworkRoot` is used for actual network paths;
  `CapabilityUnavailable` is used for unknown / unverified filesystems.
- The session-level `delete_blocked_reason` remains only for root links and
  roots containing `..`, not for network profiles.
- The TUI displays the per-target reason; confirmation cannot override it.
- The tree does not store per-node capability yet. The current check is
  path-based at delete time; a Tree-side scope cache is deferred until network
  profiles are enabled.
- Network deletion remains disabled by default; see §22 for the explicit
  `--allow-network-delete` opt-in.
- Verification: 354 unit tests plus integration tests; fmt and clippy
  lib/bins.

## 22. Server-enforced network deletion in 0.7.7 (Phase I)

- `--allow-network-delete` (requires `--allow-delete`) is the explicit opt-in
  for normal file / empty-directory deletion on Windows UNC paths and network
  drives. Without it, network deletion stays refused and identity collection is
  skipped for the network root.
- The trust state is `IdentityTrust::ServerEnforced`. The existing NTFS /
  read-only / hard-link checks are still applied on the opened handle. The
  difference from `LocalVerified` is that a share which does not expose the
  read-only attribute is allowed to proceed under the server-side ACLs.
- Before deletion, the target is opened with a deletion handle and re-verified
  on the same handle (FileId, kind, attributes, hard-link count, filesystem).
  The delete disposition is set on that handle, and after `CloseHandle` a new
  lookup confirms the target is gone. Path-based fallback is not used.
- Link / reparse-point nodes are not deleted on network shares.
- On Windows network paths, known non-NTFS filesystems are refused with
  `UnsupportedFs` for both normal files and empty directories. If the
  filesystem name is unavailable, the refusal uses `CapabilityUnavailable`.
  Path-based deletion is not used as a fallback.
- Unix network filesystems (NFS, SMB mounts, and so on) remain refused; the
  opt-in applies to Windows network paths only. Verification covered SMB
  shares; other Windows redirectors use the same checks but are unverified.
- The confirmation dialog shows a warning that read-only attributes may not be
  observable and that server permissions apply.
- The tree does not store per-node capability yet; the check is path-based at
  delete time.
- Verification: 360 unit tests plus integration tests; fmt; clippy lib/bins.
  The SMB deletion probe (see `docs/verification/windows.md`) covered scan-time
  identity collection (file and parent), the public opt-in path, opt-out
  refusal, normal files, empty directories, non-empty refusal, and read-only
  handling on OMV / Samba / Btrfs and Windows NTFS shares. The shares exposing
  DOS attributes refused read-only files; the Samba share without them did not
  expose the attribute and was treated as server-enforced. In an additional run
  on all three shares, sharing violations were refused (`handle_unavailable`)
  and pending deletes were reported as `PendingDelete` (`delete_status_unknown`)
  without being treated as success; after closing the other handle, the pending
  delete completed. Additional probes on the Samba / Btrfs share with the
  probe pause hooks (see `docs/verification/windows.md`; main at `e3c982e`)
  covered OMV SMB share disable/enable and `smbd.service` restart at
  `before-verify`, `before-disposition`, `after-disposition`, and `after-close`
  with no false success: `Ok(())` required the fixture to be gone after
  recovery, while `Refused`, `Failed`, and `Unknown` were not treated as
  success. A follow-up on the Samba / Btrfs share with a whole NAS reboot at
  `after-close` and on the Windows NTFS share with SMB share disable/re-enable
  at `after-close` returned `Ok(())` and deleted the fixture after recovery,
  with no false success (`docs/verification/windows.md`). A further Windows
  NTFS share disable/re-enable probe resumed while the share was disabled and
  re-enabled it afterward: `before-verify` returned `Refused (not_found)` and
  `before-disposition` returned `Failed (disposition_failed)`, with the fixture
  remaining; `after-disposition` and `after-close` returned
  `Unknown (status_check_failed)` and the fixture was gone after recovery. None
  reported false success. On the Windows NTFS share, immediate-resume controls
  also passed at all four stages. A loopback SMB admin share backed by ReFS
  reported `ReFS` as the filesystem name: 64-bit and 128-bit FileId were
  available, `FileRemoteProtocolInfo` was unavailable (998), and handle-based
  normal-file / empty-directory deletion was refused with `UnsupportedFs`
  (opt-in, scanned-identity, and pending-delete probes were also refused with
  `UnsupportedFs`); no deletion was reported as success. On the remote SMB
  host, the ReFS share reported `ReFS` as the filesystem name: 64-bit and
  128-bit FileId were available, `FileRemoteProtocolInfo` was unavailable (998),
  and handle-based normal-file / empty-directory deletion (including opt-in,
  scanned-identity, and pending-delete probes) was refused with
  `UnsupportedFs`; no deletion was reported as success. The remote SMB NTFS
  share passed all 11 deletion-probe tests, including normal file, empty
  directory, opt-in, scanned identity, pending delete, read-only refusal, and
  sharing-violation refusal. A recursive-delete API probe on both shares
  deleted nested directories (`Ok(())`); a directory containing a read-only
  file returned `PermissionDenied` (OS error 5) on both shares. Whole NAS
  reboot stages other than `after-close`, failover, Windows NTFS SMB service
  restart / host reboot, non-NTFS SMB shares other than ReFS (for example
  exFAT / FAT32), DFS referrals, Unix SMB mounts, and other Windows redirectors
  remain unverified.

## 23. Local ReFS support (unreleased)

- Windows file identities now record their source (`IdentitySource`). The
  preferred source is the 128-bit `FILE_ID_INFO` FileId (`WindowsFileId128`);
  the NTFS native directory-enumeration path keeps the tagged 64-bit file index
  (`WindowsFileIndex64`). Deletion re-queries the same source on the same
  handle; mixed sources or value mismatches are refused. The previous
  `64-bit`-only behavior is retained only as the tagged fallback where
  `FileIdInfo` is unavailable.
- Handle-based deletion policy is explicit and path-based:
  - Local paths: `NTFS`, `ReFS`, `exFAT`, and `FAT32` are allowed for regular
    files and empty directories. Links / reparse points are allowed only on
    `NTFS` and `ReFS`.
  - Network paths: only `NTFS` is allowed (with `--allow-network-delete`).
    Network ReFS / exFAT / FAT32 remain refused with `UnsupportedFs` /
    `LinkUnsupportedFs`.
  - Local ReFS requires `WindowsFileId128`; a 64-bit-only identity is refused
    with `FileIdUnavailable`. Local exFAT / FAT32 use tagged
    `WindowsFileIndex64`.
- Local ReFS links: file / directory symlinks, dangling symlinks, and junctions
  are verified on the link's own handle and deleted without opening the target.
  Unknown reparse tags, READONLY links, hard-link counts other than 1, and
  non-local or unsupported filesystems remain refused.
- Local ReFS verification on Windows 11 build 26300 (local ReFS volume,
  4096 bytes/cluster and local NTFS regression): `tests/windows_fs.rs` 22
  passed / 0 failed on both filesystems. Checks covered 128-bit stability,
  normal file / empty directory deletion, scanned-identity deletion, parent-ID
  matching, wrong ID / 64-bit source refusal, read-only file / directory refusal
  without attribute changes, non-empty directory refusal, symlink / dangling symlink /
  junction deletion with target preservation, recursive deletion and read-only
  recursive deletion, TUI key-flow deletion via `App::on_key`, sparse-file
  allocation / deletion, ReFS integrity-stream allocation / deletion and
  read-only refusal, and volume-root precheck refusal. Interactive terminal TUI
  operation was additionally confirmed manually on local ReFS with
  `scripts\test-windows.ps1 -Manual` (`PASS: 51 FAIL: 0 SKIP: 1`), covering
  file / empty folder / hidden / system attribute / junction /
  recursive deletion / read-only recursive deletion and link-target
  preservation. Windows 10, other ReFS cluster sizes, block cloning, and
  network ReFS share re-verification were not tested in this run.
- Local filesystem names are classified by `LocalFsKind` (`NTFS`, `ReFS`,
  `exFAT`, `FAT32`, `Other`). Allocation size selection, native directory
  enumeration, local/network handle-delete permission, and link permission use
  this shared model, and the per-volume filesystem cache stores the kind.
- Verification: `cargo test` (393 unit tests plus integration tests), fmt,
  clippy all targets (including `probe`), and the real-volume tests above
  (`windows_fs` 22 tests on each local ReFS / NTFS volume). An exFAT / FAT32
  VHDX regression after the local FS changes also passed
  (`test-windows-fs.ps1 -FileSystems NTFS,exFAT,FAT32 -Force`:
  `PASS: 10 FAIL: 0 SKIP: 0`); exFAT / FAT32 `windows_fs` each passed 22 tests
  (normal-file / empty-directory handle deletion, parent-ID and scanned-ID
  checks, read-only attribute refusal, non-empty directory refusal, wrong ID
  refusal, TUI key-flow deletion). The exFAT / FAT32 volume root has no FileId,
  so the volume-root precheck test skips with a message there; link deletion is
  not supported and recursive read-only-file deletion still fails as the known
  limitation.

## 24. Local volume information (unreleased)

- Local scan roots collect filesystem name, total capacity, and available space
  via `platform::volume_info`. Windows uses canonical `LocalFsKind` names and
  `GetDiskFreeSpaceExW`; UNC paths and network drives are skipped and return no
  volume info. Unix uses `statvfs` capacity without a filesystem name.
- JSON schema version 5 adds a root `volume` object
  (`filesystem` / `total_bytes` / `available_bytes`, each nullable) or `null`.
  CSV columns are unchanged (its `schema_version` column also reports 5).
- Text, Markdown, and HTML reports show the local filesystem and free / total
  capacity when available; the TUI header appends the same summary after a scan.
- Verification: unit tests (393) incl. local/network volume-info behavior and
  report/TUI rendering. On the local ReFS volume, JSON reported
  `schema_version=5`, `volume.filesystem=ReFS`, and positive total / available
  bytes with available <= total; a local NTFS report showed
  `Filesystem: NTFS` and free / total capacity. On a remote SMB ReFS share,
  JSON reported `schema_version=5` and `volume=null`; the network probes were
  2 passed and the ReFS network deletion probe 14 passed (deletion refused with
  `unsupported_fs`, no false success). `windows_fs` remained 22 passed on local
  ReFS / NTFS.

## 25. Read-only volume verification (unreleased)

- Added `scripts/test-windows-readonly-volume.ps1` and
  `tests/windows_readonly.rs`. The harness creates a disposable NTFS VHDX,
  places a regular file / empty directory / junction fixture, switches the
  volume read-only with `Set-Partition -IsReadOnly $true`, runs the integration
  test, and always clears the flag and tears the VHDX down.
- Verification on Windows 11 build 26300 with disposable read-only volumes:
  - NTFS: `windows_readonly` 1 passed / 0 failed; regular file, empty directory,
    and junction deletion all returned `Refused(read_only_filesystem)` and
    remained (including the junction target).
  - exFAT / FAT32: `windows_readonly` 1 passed / 0 failed on each; regular file
    and empty-directory deletion returned `Refused(read_only_filesystem)` and
    remained. Junction creation is unsupported on these filesystems and was
    skipped with a logged message.
  - On all three, `cargo test exit=0`, the read-only flag was cleared, and VHDX
    teardown succeeded.
- The VHDX helper now preserves explicit `-StatePath` / `-LogPath` parameters
  (previously they were overwritten by script-scope initialization).
- Limitations: read-only ReFS was not tested; this Windows edition cannot
  create new ReFS volumes and the existing volume was not modified.

## 26. Windows local ReFS shared-block accounting (unreleased)

- `--shared-blocks` now supports Windows 11 local ReFS in addition to the
  verified Linux Btrfs single-device profile. dskr opens the file with
  metadata-only access and queries `FSCTL_GET_RETRIEVAL_POINTERS_AND_REFCOUNT`.
  The `(volume serial, cluster size)` namespace keys physical byte ranges
  derived from LCN and VCN counts; the reference count is only a diagnostic
  shared flag, and deduplication uses the same range union as Linux.
- Before querying, the scan-time FileId recorded during directory enumeration
  is compared with the FileId obtained from the open handle using the 128-bit
  `WindowsFileId128` source (native extended directory record for the scan and
  `FILE_ID_INFO` for the handle). A mismatch returns `changed_during_scan`; a
  missing or non-128-bit FileId on either side returns `query_failed`. The
  handle snapshot must also match the scanned size, creation / last-write time,
  and attributes (else `query_failed`). After the query the same handle is
  checked again including the change time; a difference returns
  `changed_during_scan`. Sparse holes (`LCN = -1`) are ignored. Resident files
  whose allocated size is not a cluster multiple return `unsupported_extent`
  before querying; query errors and a physical-range union that differs from
  the file allocation size also fall back to baseline.
- Windows local NTFS and network paths use `unverified_address_space` baseline
  (`shared_blocks_exact=false`). Network paths skip the FSCTL and cluster-size
  lookup. Local exFAT / FAT32 are classified as non-sharing (`CannotShare`) and
  produce the exact sum of `allocated`; local hard-link duplicates are collapsed
  to the path-order representative before shared-range accounting.
- Verification on Windows 11 build 26300: `cargo test --lib` 406 passed,
  `cargo test` all targets passed, fmt / clippy (including `--features probe`)
  passed. Local ReFS / NTFS `windows_fs` each passed 28 tests: ReFS block clone
  counted once, partial rewrite keeping one private cluster, sparse holes,
  resident fallback, hard links counted once, CLI `--metric shared-once` JSON,
  plus existing deletion / integrity checks. The VHDX regression
  (`test-windows-fs.ps1 -FileSystems NTFS,exFAT,FAT32 -Force`) reported
  `PASS: 10 FAIL: 0 SKIP: 0`; NTFS / exFAT / FAT32 `windows_fs` each passed
  28 tests, including exact non-sharing classification on exFAT / FAT32.
- Not verified: ReFS cluster sizes other than 4096 bytes, SMB network path
  baseline runs, ReFS snapshots, and concurrent extent-map changes.
