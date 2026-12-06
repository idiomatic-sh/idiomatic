---
name: asymptote
description: Use Asymptote to select crate checks and interpret their results against the project's baseline.
---

Start with `asymptote --help` and `asymptote check --help`. These commands target Asymptote 0.2.0. Use the repository’s pinned executable from the crate you are checking. The example group names are project-defined.

| When | What to run |
| --- | --- |
| After saving | `asymptote check src/lib.rs --groups edit` runs matching checks for that file. Supply several paths or a quoted Git glob such as `'src/**/*.rs'`. |
| While editing, since your last commit | `asymptote check --diff working-tree --groups commit` checks on-disk differences from HEAD, including nonignored untracked files. |
| After staging | `asymptote check --diff staged --groups commit` runs matching checks against the staged contents. A mapped `--hook pre-commit` does the same using the hook’s groups. |
| On a pull request | `asymptote check --diff origin/main --groups ci` selects committed changes since the merge base. For fast checks after each commit, use `asymptote check --diff HEAD~1 --groups local` where the crate declares `local`. |
| Full suite | `asymptote check` runs every declared check in the current context, even on a clean tree. Add `--groups ci` for the full CI group. |

Run Rust checks directly with Cargo. CI runs the full lint and test suites plus slower API, integration, replay and performance checks.

Before or when using a local quality script, including a shell helper, record its path, invocation, purpose and registration decision in the existing project tracker. Raise unregistered candidates there for the user to consider. Get explicit user approval before adding **any** check, script or tool to Asymptote, then declare approved runners in the project’s `asymptote.toml`. Prefer Rust for approved Rust-specific checks that Cargo cannot express directly.

| Tool | Manifest setting | How Asymptote judges it |
| --- | --- | --- |
| Code quality | `output = "sarif"` | Report individual findings against the accepted baseline |
| Benchmarks | `output = "bmf"` | Compare numeric measures such as wall time or peak memory with their accepted baselines |
| Pass/fail commands such as `cargo test` | Omit `output` | Exit successfully on every run, with no accepted failures |

You may run `asymptote down` after verifying improvements or cleared findings, but run `asymptote up --reason "<why>"` only with explicit user permission, including when accepting a new finding or seeding or loosening a performance baseline.
