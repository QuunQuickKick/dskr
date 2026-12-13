# CI

## 2026-12-13 - shared-block benchmark harness

- Environment: GitHub Actions
- Workflow: CI (PR #35)
- Run: `49121055990`
- Commit: `29df485`
- Result: 11 / 11 jobs PASS
  - `shared-blocks-btrfs`: 4 tests PASS; the benchmark smoke also PASS
    (small / partial fixtures, preflight exact, plain / shared / shared-once,
    report / json)
  - `test (ubuntu-latest)` / `test (macos-latest)` / `test (windows-latest)`、
    `lint`、`msrv`、各パッケージ、Windows UNC も PASS
- Notes:
  - CI smoke numbers are not reference values
  - ext4 reference (0.7.6 static musl release): 10,000 × 16 KiB, plain /
    `--shared-blocks` / `--metric shared-once` = 23 ms, RSS 2.8–2.9 MiB
  - WSL2 Btrfs loop reference requires sudo and is recorded separately
- Logs: not committed (GitHub Actions)

## 2026-12-13 - dskr 0.7.6

- Environment: GitHub Actions
- Workflow: CI (PR #34 / main) and Release (tag `v0.7.6`)
- Runs: `49114815055` (PR), `49115044858` (main), `49115060658` (Release)
- Commit: `c191e16` (release merge), `4a85505` (release prep)
- Result: CI 11 / 11 jobs PASS; Release workflow PASS
  - `shared-blocks-btrfs`: 4 tests PASS。`--metric shared-once` の CLI / JSON
    を含み、exact=true
  - `test (ubuntu-latest)` / `test (macos-latest)` / `test (windows-latest)`、
    `lint`、`msrv`、各パッケージ、Windows UNC も PASS
  - Release assets: Linux tar.gz / .deb / .rpm、macOS universal2 tar.gz、
    Windows zip、各 SHA-256
- Release: <https://github.com/QuunQuickKick/dskr/releases/tag/v0.7.6>
- Notes: `--shared-blocks` は実験的。exact は検証済み Btrfs profile と非共有 FS
  のみで、未検証 profile は baseline / 判定不能。詳細は CHANGELOG と
  リリースノートを参照
- Logs: not committed (GitHub Actions)

## 2026-12-13 - shared-once の exact 表示と Btrfs CLI 検証

- Environment: GitHub Actions
- Workflow: CI (PR #33)
- Run: `49113070087`
- Commit: `97d6d80`
- Result: 11 / 11 jobs PASS
  - `shared-blocks-btrfs`: 4 tests PASS。追加した
    `btrfs_cli_shared_once_metric_is_exact` が実 Btrfs 上で
    `--metric shared-once` の JSON を検証（`shared_once < allocated`、
    `exact=true`、root の値一致）
  - `test (ubuntu-latest)` / `test (macos-latest)` / `test (windows-latest)`、
    `lint`、`msrv`、各パッケージ、Windows UNC も PASS
- Notes:
  - TUI は非 exact の shared-once でも `!` 注記を表示
  - HTML の Total カードに選択中の指標名を表示
  - ファイルシステム種別 / 割当サイズ不明時は baseline ではなく判定不能
- Logs: not committed (GitHub Actions)

## 2026-12-13 - 共有ブロックのメモリ上限とハードリンク帰属

- Environment: GitHub Actions
- Workflow: CI (PR #32)
- Run: `49111273081`
- Commit: `779b1cf`
- Result: 11 / 11 jobs PASS
  - `shared-blocks-btrfs`: Btrfs 1 GiB loop image 上で 3 tests PASS。
    `shared_blocks_exact=true` を維持
  - `test (ubuntu-latest)` / `test (macos-latest)` / `test (windows-latest)`、
    `lint`、`msrv`、各パッケージ、Windows UNC も PASS
- Notes:
  - FIEMAP extent の per-file / total 上限を追加し、超過時は baseline
  - ハードリンクの `shared_once` を allocated の代表パスに揃えた
  - Linux 専用 import を cfg 化し、Windows / macOS ターゲットの
    `cargo check` が warning なし
- Logs: not committed (GitHub Actions)

## 2026-12-13 - 共有ブロック会計の追加レビュー

- Environment: GitHub Actions
- Workflow: CI (PR #31)
- Run: `49107874172`
- Commit: `2307406`
- Result: 11 / 11 jobs PASS
  - `shared-blocks-btrfs`: Btrfs 1 GiB loop image 上で 3 tests PASS。
    `shared_blocks_exact=true` を維持
  - `test (ubuntu-latest)` / `test (macos-latest)` / `test (windows-latest)`、
    `lint`、`msrv`、各パッケージ、Windows UNC も PASS
- Notes:
  - 共有ブロック公開時の削除は、非共有ファイルでも再スキャンする
  - SquashFS / NTFS (ntfs3) は内部 dedup があり得るため optional
    (baseline / `shared_blocks_exact=false`)
  - ハードリンクが `shared_once` で二重計上されない回帰テストを追加
- Logs: not committed (GitHub Actions)

## 2026-12-13 - `--shared-blocks` exact ゲートのレビュー反映

- Environment: GitHub Actions
- Workflow: CI (PR #30)
- Run: `49104094197`
- Commit: `0590131`
- Result: 11 / 11 jobs PASS
  - `shared-blocks-btrfs`: Btrfs 1 GiB loop image (single-device、data profile
    single、非 zoned、sectorsize 4096) 上で 3 tests PASS。`exact=true` を維持
  - `test (ubuntu-latest)` / `test (macos-latest)` / `test (windows-latest)`、
    `lint`、`msrv`、各パッケージ、Windows UNC も PASS
- Notes: profile 条件と未検証側の挙動は単体テストで確認
  - single-device / data single / mixed なし / 非 zoned / sectorsize 4096
  - 非共有 FS は exact=true、共有し得る未検証 profile は baseline かつ
    exact=false
- Logs: not committed (GitHub Actions)

## 2026-12-13 - `--shared-blocks` profile 別 exact ゲート

- Environment: GitHub Actions
- Workflow: CI (PR #29)
- Run: `49102296572`
- Commit: `3854bb1`
- Result: 11 / 11 jobs PASS
  - `shared-blocks-btrfs`: Btrfs 1 GiB loop image (single-device、data profile
    single、sectorsize 4096) 上で 3 tests PASS。`shared_blocks_exact=true` と
    dedup 値を確認
  - `test (ubuntu-latest)` / `test (macos-latest)` / `test (windows-latest)`、
    `lint`、`msrv`、各パッケージ、Windows UNC も PASS
- Notes: 未検証 profile (multi-device / RAID / mixed block group / 16 KiB
  sectorsize / XFS など) は engine 単体テストで baseline かつ
  `shared_blocks_exact=false` を確認
- Logs: not committed (GitHub Actions)

## 2026-12-13 - dskr 0.7.5

- Environment: GitHub Actions
- Workflow: CI (PR #26) and Release (tag `v0.7.5`)
- Runs: `49078218757` (CI), `49078622808` (Release)
- Commit: `13d8a6b` (release merge), `b5fff72` (version bump)
- Result: CI 10 / 10 jobs PASS; Release workflow PASS
  - `lint` (including `--features probe`, musl dependency check, and static
    musl network symbol check)
  - `msrv` (including the musl target check)
  - `test (ubuntu-latest)` / `test (macos-latest)` / `test (windows-latest)`
  - `linux-packages` / `macos-packages`
  - `windows-build-script` / `windows-unc-error-handling` / `windows-unc-smoke`
  - Release assets: Linux tar.gz / .deb / .rpm, macOS universal2 tar.gz,
    Windows zip, each with SHA-256
- Release: <https://github.com/QuunQuickKick/dskr/releases/tag/v0.7.5>
- Notes: release notes use the template (Japanese body with the supported
  environment first, plus an English summary). The notes include the Windows
  native directory enumeration measurements (1M empty files: 409 ms /
  99.1 MiB; 1M × 1 KiB: 442 ms / 122.2 MiB). The tag was initially created
  as a lightweight tag and was replaced with an annotated tag; the final
  Release run is `49078622808`.
- Logs: not committed (GitHub Actions)

## 2026-12-12 - dskr 0.7.4

- Environment: GitHub Actions
- Workflow: CI (PR #22) and Release (tag `v0.7.4`)
- Runs: `48986862474` (CI), `48987069316` (Release)
- Commit: `8221855` (release merge), `99d7159` (version bump)
- Result: CI 10 / 10 jobs PASS; Release workflow PASS
  - `lint` (including `--features probe`, musl dependency check, and static
    musl network symbol check)
  - `msrv` (including the musl target check)
  - `test (ubuntu-latest)` / `test (macos-latest)` / `test (windows-latest)`
  - `linux-packages` / `macos-packages`
  - `windows-build-script` / `windows-unc-error-handling` / `windows-unc-smoke`
  - The Ubuntu test job ran the tmpfs / bind / read-only / ntfs-3g mount
    fixtures and passed.
  - Release assets: Linux tar.gz / .deb / .rpm, macOS universal2 tar.gz,
    Windows zip, each with SHA-256
- Notes: release notes use the template (Japanese body with the supported
  environment first, plus an English summary). The notes include the 0.7.4
  static musl and local glibc measurements.
- Logs: not committed (GitHub Actions)

## 2026-12-12 - dskr 0.7.3

- Environment: GitHub Actions
- Workflow: CI (PR #19) and Release (tag `v0.7.3`)
- Runs: `48946170438` (CI), `48946395420` (Release)
- Commit: `0114ef9` (release merge), `fde3469` (version bump),
  `d88072a` (screenshots)
- Result: CI 10 / 10 jobs PASS; Release workflow PASS
  - `lint` (including `--features probe`)
  - `msrv` (including `--features probe`)
  - `test (ubuntu-latest)` / `test (macos-latest)` / `test (windows-latest)`
  - `linux-packages` / `macos-packages`
  - `windows-build-script` / `windows-unc-error-handling` / `windows-unc-smoke`
  - Release assets: Linux tar.gz / .deb / .rpm, macOS universal2 tar.gz,
    Windows zip, each with SHA-256
- CI speedup: Rust cache enabled; warm-cache run completed in about 1m16s
  (Windows test 1m24s, Linux test 44s, macOS test 33s).
- Notes: release notes use the template (Japanese body with the supported
  environment first, plus an English summary).
- Logs: not committed (GitHub Actions)

## 2026-12-12 - dskr 0.7.2

- Environment: GitHub Actions
- Workflow: CI (PR #14) and Release (tag `v0.7.2`)
- Runs: `48826806196` (CI), `48828146927` (Release)
- Commit: `8fc8921` (release), `55e21af` (version bump)
- Result: CI 10 / 10 jobs PASS; Release workflow PASS
  - `lint` (including `--features probe`)
  - `msrv` (including `--features probe`)
  - `test (ubuntu-latest)` / `test (macos-latest)` / `test (windows-latest)`
  - `linux-packages` / `macos-packages`
  - `windows-build-script` / `windows-unc-error-handling` / `windows-unc-smoke`
  - Release assets: Linux tar.gz / .deb / .rpm, macOS universal2 tar.gz,
    Windows zip, each with SHA-256
- Notes: release notes use the template (Japanese body with the supported
  environment first, plus an English summary).
- Logs: not committed (GitHub Actions)

## 2026-12-11 - dskr 0.7.1

- Environment: GitHub Actions
- Workflow: CI
- Run: `48598308402` (attempt 2)
- Commit: `0c0afec`
- Result: 10 / 10 jobs PASS
  - `lint`
  - `msrv`
  - `test (ubuntu-latest)`
  - `test (macos-latest)`
  - `test (windows-latest)`
  - `linux-packages`
  - `macos-packages`
  - `windows-build-script`
  - `windows-unc-error-handling`
  - `windows-unc-smoke`
- Notes: attempt 1 cancelled the two macOS jobs before a runner was assigned
  (`runner_id: 0`, no steps). The rerun passed.
- Logs: not committed (GitHub Actions)
