---
name: asymptote
description: Run Asymptote checks and ratchet the project's checked-in baseline for findings and performance.
---

# Asymptote

## Run the same checks locally and in CI

Install the pinned CLI with `uv run --script tools/install.py --profile pull-request`. Use the tool IDs and groups in the project manifest. Repeat `--tool` to focus on several checks during development.

### Ryo checks during a migration

**Stay out of the compiler until the crate has zero TM findings and suppressions.** Run from the repository root. For TM alone, select one tool. For individual rule edits, use [focused TM validation](../enforce-with-tools/SKILL.md#fast-local-checks-and-full-verification).

```sh
asymptote check --root projects/ryo --tool tastemaker
```

**For one crate**, run `tm check crates/kernel/operators` from `projects/ryo`. This filters reported findings. Analysis can still span the workspace. Asymptote uses positional paths to select tools. Adding a path to `--tool tastemaker` skips this untargeted tool. Confirm selection with `--plan`.

Check the crate’s actual findings even when the baseline passes. Compile early at your discretion only for a concrete blocker, such as confirming a lifetime before repeating a pattern or reproducing a defect. Explain why, run the smallest relevant check and return to TM.

| Group | Compiles Rust? | Scope |
|---|---|---|
| `no-compile` | No | Formatting, TM, unused dependencies and dependency policy. Also tagged `lint`. |
| `pr-clippy` | Yes | Libraries, binaries, tests and examples. |
| `pr-test` | Yes | Affected tests, changed benchmarks, replays, resource checks and API boundaries. |
| `pr` | Yes | All three groups together. CI runs this on every PR. |

At the crate checkpoint, set `PR_BASE` to the PR’s actual base branch. Run both stages on the same clean revision. Repeat the first stage if the code changes.

```sh
git fetch origin "$PR_BASE"
asymptote check --root projects/ryo --groups no-compile
# Once TM is clear, run the remaining PR checks.
GITHUB_BASE_REF="$PR_BASE" asymptote check --root projects/ryo --groups pr-clippy,pr-test --diff "origin/$PR_BASE"
```

To reproduce CI in one pass, use the combined group instead. `GITHUB_BASE_REF` selects the base for affected tests.

```sh
GITHUB_BASE_REF="$PR_BASE" asymptote check --root projects/ryo --groups pr --diff "origin/$PR_BASE" --format github
```

Both Clippy scopes use all features and invoke the compiler. `--no-deps` skips linting dependencies and can still build them. Release checks also cover default features.

```sh
# PR scope
asymptote check --root projects/ryo --tool cargo-clippy-pr
# All targets including benchmarks
asymptote check --root projects/ryo --tool cargo-clippy
```

Within the selected groups, `--diff "origin/$PR_BASE"` includes tools whose targets changed from the merge base to `HEAD`, tools whose lock records changed from the merge base to the working tree, and tools without targets. It judges results against the working-tree lock. Add `--plan` to inspect selection.

## How checks pass or fail

Asymptote runs project checks against a checked-in baseline.

- **SARIF findings** use `output = "sarif"`, and any new finding fails the check.
- **BMF benchmarks** with `output = "bmf"` fail when a measurement has no baseline or its lower bound exceeds the recorded best plus its tolerance.
- **JUnit tests** use `output = "junit"`. Write the XML report to stdout and diagnostics to stderr.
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

- `target` is one Git `:(glob)` relative to the manifest (Git pathspecs do **not** support `{a,b}` brace alternation — use separate patterns or a broader prefix instead). An untargeted check participates in full and revision checks. Explicit paths, `--diff working-tree`, and `--diff staged` select checks with matching targets or changed lock records.
- `output` accepts `"sarif"` for findings, `"bmf"` for measurements or `"junit"` for test reports. Omit it for pass/fail commands.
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
| While editing since the last commit | `asymptote check --diff working-tree --groups local` | Configured local checks for changes on disk since HEAD, including nonignored untracked files |
| After staging | `asymptote check --diff staged --groups commit` | Checks against staged contents, also available through a mapped `--hook pre-commit` |
| After each commit or on a PR | `asymptote check --diff HEAD~1 --groups local` or `asymptote check --diff origin/main --groups ci` | Local checks for the latest commit or CI checks for committed changes since the merge base |
| Full suite | `asymptote check` | Every declared check once, even on a clean tree. In CI, `--groups ci` runs the full lint and test suites and any API, integration, replay or performance checks the project assigns to that group. |

## Adding a check

Use Cargo directly for Rust checks. If a check needs custom code, write it in Rust.

When you use a local quality script, record its path, command, and purpose in the project tracker. Ask for approval before adding any check, script, or tool to `asymptote.toml`, and record the decision in the tracker.
