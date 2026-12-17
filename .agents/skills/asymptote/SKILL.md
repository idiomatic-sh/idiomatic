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

- Run `asymptote down` after verifying which accepted findings have cleared. `asymptote down` also records new in-source ignores (`// ignore: ...`) and re-keys shifted in-source ignores in one operation (no `asymptote up --reason` needed).
- A plain `asymptote check` tightens a performance baseline when the whole measured range improves.
- Get explicit user approval before every `asymptote up --reason "<why>"`, including accepting a finding or creating or loosening a performance baseline.
- **Line fingerprints & edits:** Line-located findings are fingerprinted by the reported line's non-whitespace text plus its enclosing item name. Ignore syntax and scope are defined by each underlying tool (for example, Tastemaker scopes an inline `// ignore:` to that single line, so editing the comment shifts the line's fingerprint, whereas a `// ignore:` on its own line suppresses the entire next item — choose inline when you want single-line scope and run `asymptote down` if its fingerprint shifts). If refactoring shifts an accepted finding's line fingerprint (`1 new, 1 resolved` on the same rule/file), either fix the finding, keep the baselined line text intact, or get approval to re-baseline with `asymptote up --reason "<why>"` and `asymptote down`.

## Where checks are defined

Our convention is to keep an `asymptote.toml` at three levels.

- **Repository** manifests own checks that apply to the whole repository.
- **Workspace** manifests own checks shared across the crates in a project.
- **Crate** manifests own checks specific to that crate.

Run Asymptote from the directory whose checks you want. A workspace can pin one CLI version for all its members.

## The asymptote.toml contract

Declare one `[[tools]]` entry per check. This crate-local entry runs the package’s tests.

```toml
[[tools]]
id = "test"
groups = ["local", "test", "ci"]
target = "**"
run = ["cargo", "test", "--locked"]
```

### Required tool keys

- `id` is a nonempty name unique within the manifest.
- `groups` contains one or more labels. A check runs once if any selected group matches, even when several match.
- `run` is a literal argument list, with the executable first. The command runs from the manifest’s directory.

### Optional tool keys

- `target` is one Git `:(glob)` relative to the manifest (Git pathspecs do **not** support `{a,b}` brace alternation — use separate patterns or a broader prefix instead). An untargeted check participates in full and revision checks. Explicit paths, `--diff working-tree`, and `--diff staged` select only checks with a matching target.
- `output` accepts `"sarif"` for findings or `"bmf"` for measurements. Omit it for pass/fail commands.
- `fix` is a literal command that `check --fix` runs before `run`.
- `timeout-seconds` limits execution time and defaults to 600 seconds.
- `tolerance-percent` maps each BMF measure name to a whole percentage over its recorded best. An unspecified measure has zero tolerance.

### Workspace settings

- `asymptote` pins the CLI version shared across workspace members.
- `members` lists the member directory patterns the workspace includes.
- `[hooks]` maps Git hook names to groups, for example `pre-commit = ["local", "test"]`.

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
