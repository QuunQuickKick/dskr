# CI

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
