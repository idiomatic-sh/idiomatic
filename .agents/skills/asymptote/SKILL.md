---
name: asymptote
description: Run Asymptote checks and ratchet the project's checked-in baseline for findings and performance.
---

# Asymptote

## How checks pass or fail

Asymptote runs project checks against a checked-in baseline.

- **SARIF findings** use `output = "sarif"`, and any new finding fails the check.
- **BMF benchmarks** with `output = "bmf"` fail when a measurement has no baseline or its lower bound exceeds the recorded best plus its tolerance.
- **Pass/fail commands** such as `cargo test` omit `output` and must succeed every run.

## Ratcheting the baseline

- Run `asymptote down` after verifying which accepted findings have cleared.
- A plain `asymptote check` tightens a performance baseline when the whole measured range improves.
- Get explicit user approval before every `asymptote up --reason "<why>"`, including accepting a finding or creating or loosening a performance baseline.

## Where checks are defined

Our convention is to keep an `asymptote.toml` at three levels.

- **Repository** manifests own checks that apply to the whole repository.
- **Workspace** manifests own checks shared across the crates in a project.
- **Crate** manifests own checks specific to that crate.

Run Asymptote from the directory whose checks you want. A workspace can pin one CLI version for all its members.

## When to run checks

Start with `asymptote --help` and `asymptote check --help` using the repository’s pinned Asymptote. Use the group names declared in your manifest for the examples below.

| When | Command | What runs |
| --- | --- | --- |
| After saving | `asymptote check src/lib.rs --groups edit` | Checks matching the supplied paths or a quoted Git glob such as `'src/**/*.rs'` |
| While editing since the last commit | `asymptote check --diff working-tree --groups local` | Fast lint and tests for changes on disk since HEAD, including nonignored untracked files |
| After staging | `asymptote check --diff staged --groups commit` | Checks against staged contents, also available through a mapped `--hook pre-commit` |
| After each commit or on a PR | `asymptote check --diff HEAD~1 --groups local` or `asymptote check --diff origin/main --groups ci` | Fast checks for the latest commit or CI checks for committed changes since the merge base |
| Full suite | `asymptote check` | Every declared check once, even on a clean tree. In CI, `--groups ci` runs the full lint and test suites and any API, integration, replay or performance checks the project assigns to that group. |

## Adding a check

Use Cargo directly for Rust checks. If a check needs custom code, write it in Rust.

When you use a local quality script, record its path, command, and purpose in the project tracker. Ask for approval before adding any check, script, or tool to `asymptote.toml`, and record the decision in the tracker.
