---
name: asymptote
description: Use Asymptote to select crate checks and interpret their results against the project's baseline.
---

From the crate directory, start with `asymptote --help` and `asymptote check --help` using the repository’s pinned 0.2.0 executable. Group names below are project-defined.

| When | Command | What runs |
| --- | --- | --- |
| After saving | `asymptote check src/lib.rs --groups edit` | Checks matching the supplied paths or a quoted Git glob such as `'src/**/*.rs'` |
| While editing since the last commit | `asymptote check --diff working-tree --groups local` | Fast local checks for changes on disk since HEAD, including nonignored untracked files |
| After staging | `asymptote check --diff staged --groups commit` | Checks against staged contents, also available through a mapped `--hook pre-commit` |
| After each commit or on a PR | `asymptote check --diff HEAD~1 --groups local` or `asymptote check --diff origin/main --groups ci` | Fast checks for the latest commit or CI checks for committed changes since the merge base |
| Full suite | `asymptote check` | Every declared check in the current context once, even on a clean tree (use `--groups ci` for the full CI group) |

Run Rust checks directly with Cargo and write custom Rust-project checks in Rust. CI runs full lint and test suites plus slower API, integration, replay and performance checks.

| Decision | Rule |
| --- | --- |
| Local quality scripts, including shell helpers | Before or at first use, record path, invocation, purpose and registration decision in the existing project tracker and raise unregistered candidates for consideration |
| Registering a check, script or tool | Obtain explicit user approval for every addition, then declare the approved runner in the project’s `asymptote.toml` |
| Code quality | `output = "sarif"` for individual findings against the accepted baseline |
| Benchmarks | `output = "bmf"` for numeric measures such as wall time or peak memory against accepted baselines |
| Pass/fail commands such as `cargo test` | Omit `output` and require success every run, with no accepted failure baseline |
| Ratchet | Use `asymptote down` for verified improvements or cleared findings. Obtain explicit user permission before every `asymptote up --reason "<why>"`, including acceptance of new findings or seeding or loosening a performance baseline. |
