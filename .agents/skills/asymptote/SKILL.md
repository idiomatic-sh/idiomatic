---
name: asymptote
description: Run Asymptote checks and ratchet the project's checked-in baseline for findings and performance.
---

# Asymptote

## When to run checks

**Run fast checks first.** Use the pinned CLI (`uv run --script tools/install.py --profile pull-request`). Read the project's `asymptote.toml` and confirm the selection with `asymptote check --plan` and the flags you intend to use.

1. **While editing**, repeat the smallest relevant checks that avoid compilation. Use `asymptote check --tool tastemaker` for TM alone, repeat `--tool` for several checks, or use `asymptote check --groups no-compile` where defined. Inspect actual findings even when the baseline passes.
2. **Once fast checks are clear**, run the slower checks, including Clippy, tests and replays. Clippy invokes the compiler even with `--no-deps`. Compile earlier only for a specific blocker. Explain why and run the smallest check that answers the question.
3. **Before marking a change ready**, verify the complete CI selection on the same revision. After edits, start with fast checks again. Keep all required CI checks enabled on every PR.

## Selecting tools by path

Choose tools by cost first. Group names such as `local` and `commit` say nothing about compilation. To focus on a file or directory, preview the matching tools and run only the fast ones.

```sh
asymptote check --groups no-compile src/lib.rs --plan
asymptote check --groups no-compile src/lib.rs
```

Read the matching tool’s `run` command. A file can select a whole-package check. If the plan skips every tool, nothing was checked.

| Filter | Scope |
| --- | --- |
| A path or quoted glob such as `'src/**/*.rs'` | Selects tools by target. Asymptote does not append paths to tool commands. |
| `--diff working-tree` | Changes since HEAD, including nonignored untracked files |
| `--diff staged` | Staged contents |
| `--diff origin/<base>` | Committed changes since the merge base, changed lock records and untargeted tools |

Explicit paths, working-tree and staged filters can skip untargeted tools. For filtered TM findings, use `tm check <path>`. Analysis can still span the workspace. With no filters, `asymptote check` runs every declared check once.

## How checks pass or fail

Asymptote runs project checks against a checked-in baseline.

- **SARIF findings** use `output = "sarif"`, and any new finding fails the check.
- **BMF benchmarks** with `output = "bmf"` fail when a measurement has no baseline or its lower bound exceeds the recorded best plus its tolerance.
- **JUnit tests** use `output = "junit"`. Write the XML report to stdout and diagnostics to stderr.
- **Pass/fail commands** such as `cargo test` omit `output` and must succeed every run.

## Ratcheting the baseline

- Run `asymptote down` after verifying which accepted findings have cleared. `asymptote down` also records new in-source ignores (`// ignore: ...`) and re-keys shifted in-source ignores in one operation (no `asymptote up --reason` needed).
- A plain `asymptote check` tightens a performance baseline when the whole measured range improves. Review any resulting lockfile changes before committing.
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

- `target` is one Git `:(glob)` relative to the manifest (Git pathspecs do **not** support `{a,b}` brace alternation — use separate patterns or a broader prefix instead). An untargeted check participates in full and revision checks. Explicit paths, `--diff working-tree`, and `--diff staged` select checks with matching targets or changed lock records.
- `output` accepts `"sarif"` for findings, `"bmf"` for measurements or `"junit"` for test reports. Omit it for pass/fail commands.
- `fix` is a literal command that `check --fix` runs before `run`.
- `timeout-seconds` limits execution time and defaults to 600 seconds.
- `tolerance-percent` maps each BMF measure name to a whole percentage over its recorded best. An unspecified measure has zero tolerance.

### Workspace settings

- `asymptote` pins the CLI version shared across workspace members.
- `members` lists the member directory patterns the workspace includes.
- `[hooks]` maps Git hook names to groups, for example `pre-commit = ["no-compile"]`.

## Adding a check

Put structural, layout, and crate-boundary checks in **Tastemaker**. Use Cargo and native Rust tests or binaries directly for compiled, runtime, contract, and replay checks. Never add ad-hoc Python or shell scripts that parse Rust code, crate manifests, `tm` output, or rustdoc JSON to enforce architecture or test invariants.

Ask for approval before adding any new tool to `asymptote.toml`, and record the decision in the tracker.
