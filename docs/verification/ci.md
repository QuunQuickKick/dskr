# CI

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
