---
name: asymptote
description: Run Asymptote checks and ratchet the project's checked-in baseline for findings and performance.
---

Asymptote runs project checks against a checked-in baseline.

- **SARIF findings** use `output = "sarif"`, and any new finding fails the check.
- **BMF benchmarks** with `output = "bmf"` fail when a measurement has no baseline or its lower bound exceeds the recorded best plus its tolerance.
- **Pass/fail commands** such as `cargo test` omit `output` and must succeed every run.

Run `asymptote down` after verifying which accepted findings have cleared. A plain check tightens a performance baseline when the whole measured range improves. Get explicit user approval before every `asymptote up --reason "<why>"`, including accepting a finding or creating or loosening a performance baseline.

From the crate directory, start with `asymptote --help` and `asymptote check --help` using the repository’s pinned Asymptote. Group names below are project-defined.

| When | Command | What runs |
| --- | --- | --- |
| After saving | `asymptote check src/lib.rs --groups edit` | Checks matching the supplied paths or a quoted Git glob such as `'src/**/*.rs'` |
| While editing since the last commit | `asymptote check --diff working-tree --groups local` | Fast local checks for changes on disk since HEAD, including nonignored untracked files |
| After staging | `asymptote check --diff staged --groups commit` | Checks against staged contents, also available through a mapped `--hook pre-commit` |
| After each commit or on a PR | `asymptote check --diff HEAD~1 --groups local` or `asymptote check --diff origin/main --groups ci` | Fast checks for the latest commit or CI checks for committed changes since the merge base |
| Full suite | `asymptote check` | Every declared check in the current context once, even on a clean tree (use `--groups ci` for the full CI group) |

Run Rust checks directly with Cargo and write custom Rust-project checks in Rust. CI runs full lint and test suites plus slower API, integration, replay and performance checks.

- Record each local quality script’s path, command, purpose, and registration decision in the project tracker. Ask for approval before adding any check, script, or tool to `asymptote.toml`.
