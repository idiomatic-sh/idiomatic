---
name: asymptote
description: Use Asymptote to select crate checks and interpret their results against the project's baseline.
---

Start with `asymptote --help` and `asymptote check --help`. With Asymptote 0.2.0, run fast checks from the crate that declares the `local` group.

| When | What to run |
| --- | --- |
| While editing since your last commit | `asymptote check --groups local` runs every local check against the current working tree. `git diff HEAD --name-only` lists staged and unstaged tracked changes. Use `git status --short` to see new untracked files. |
| Before committing | If the project maps the pre-commit hook, `asymptote check --hook pre-commit` selects targeted checks by staged paths. The commands read the working tree. |
| After every commit | `asymptote check --groups local --since HEAD~1` selects checks for the completed commit. With another ref, `--since <ref>` uses committed changes from the merge base to HEAD. |

Run Rust checks directly with Cargo. CI runs the full lint and test suites plus slower API, integration, replay and performance checks.

Before or when using a local quality script, including a shell helper, record its path, invocation, purpose and registration decision in the existing project tracker. Raise unregistered candidates there for the user to consider. Get explicit user approval before adding **any** check, script or tool to Asymptote, then declare approved runners in the project’s `asymptote.toml`. Prefer Rust for approved Rust-specific checks that Cargo cannot express directly.

| Tool | Manifest setting | How Asymptote judges it |
| --- | --- | --- |
| Code quality | `output = "sarif"` | Report individual findings against the accepted baseline |
| Benchmarks | `output = "bmf"` | Compare numeric measures such as wall time or peak memory with their accepted baselines |
| Pass/fail commands such as `cargo test` | Omit `output` | Exit successfully on every run, with no accepted failures |

You may run `asymptote down` after verifying improvements or cleared findings, but run `asymptote up --reason "<why>"` only with explicit user permission, including when accepting a new finding or seeding or loosening a performance baseline.
