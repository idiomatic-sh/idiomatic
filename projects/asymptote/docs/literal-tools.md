# Proposed Asymptote 0.2.0 tool contract

1. **No variables.** One `[[tools]]` entry declares one tool ID and one command. Asymptote passes `run` and `fix` arguments verbatim. Braces in a regex, a shell argument or a filename have no substitution meaning to Asymptote.
2. **Use `target` to identify changes.** A tool can declare one manifest-relative Git glob. It matches changed paths to the tool. Even when several paths match, that ID is selected only once.
3. **Declare group memberships with `groups`.** Every tool declares one or more names in an array, such as `groups = ["local", "test"]` or `groups = ["lint"]`. The former singular `group` key and an empty array are invalid. A check passes the group filter when any of its memberships is requested. In a changed-path run, its target must also match if it has one. Each selected tool runs once, even if several groups match. The same rule applies to groups configured for a hook.

| Invocation | Selection |
| --- | --- |
| `asymptote check --groups local --diff origin/main` | Select local checks whose target matches a path changed from the merge base to HEAD, plus local checks without a target. Keep the existing accepted-findings comparison for that revision. |
| `asymptote check --hook pre-commit` | Select checks in the hook’s configured groups whose target matches a staged path, and run them against the staged snapshot. |
| `asymptote check --groups local` | Select every local check. |
| `asymptote check --groups local,test` | Select every check in either group once. |

Commit as you go and run `asymptote check --groups local --diff HEAD~1` from the crate directory to check targets changed by your latest commit, or use the PR’s actual base ref to cover the full branch.

**Selection and execution.** There is no `inputs` key in 0.2.0. Asymptote rejects that field. Every selected check executes, including on a repeated run. Cargo and other tools can still use their usual build caches. The optional `target` controls selection alone. Untargeted checks run in full and revision comparisons when their groups match. Positional paths, working-tree and staged checks require a matching target. See [how to choose the paths](working-tree-checks.md).

### Where published crates declare their checks

Each published crate keeps its own `asymptote.toml` beside `Cargo.toml`. Install the CLI once per repository environment or CI job at the version pinned in the topmost repository manifest. CI invokes that binary from each crate directory. The repository root declares repository-wide checks. The project’s Tastemaker spec requires the crate manifest and the runner entries appropriate to that crate.

For example, these two files live beside their respective Cargo manifests on the [Ryo refactor branch](https://github.com/idiomatic-sh/idiomatic/tree/d85849bebefead541e25bf880080911bc62bdcb4/crates/ryo/crates/domain). In each file, `**` matches paths under that crate and Cargo selects its package from the current directory.

```toml
# crates/ryo/crates/domain/idiomatic-sh-ryo-table/asymptote.toml
[[tools]]
id = "test/table"
groups = ["local", "test"]
target = "**"
run = ["cargo", "test", "--locked", "--offline"]
```

```toml
# crates/ryo/crates/domain/idiomatic-sh-ryo-symbols/asymptote.toml
[[tools]]
id = "test/symbols"
groups = ["local", "test"]
target = "**"
run = ["cargo", "test", "--locked", "--offline"]
```

**Cold cache, table-only PR.** CI runs `asymptote check --groups local,test --diff <base>` from each crate. When the only change is `idiomatic-sh-ryo-table/src/lib.rs`, table’s check runs once and symbols’ check skips. A warm checkout selects and launches the same command. In 0.1.3, `--diff` selects the findings baseline only.

On the pinned public main revision, the following proposed file works in both `crates/asymptote/crates/values/` and `crates/tastemaker/crates/values/`. Each crate owns a copy, and its package tests run from that directory.

```toml
[[tools]]
id = "test/values"
groups = ["local", "test"]
target = "**"
run = ["cargo", "test", "--lib", "--locked", "--offline"]
```

## Public repository manifests before and after

The proposed diffs below apply to all four tracked Asymptote manifests at [public main f4ae3bd802](https://github.com/idiomatic-sh/idiomatic/tree/f4ae3bd802f030ef4a65e593c979723a1962d564). Each links to the complete original. To reconstruct the four proposed manifests at that revision, apply the shared membership conversion and then the zero-context patch below. Every proposed manifest omits `inputs` and places each existing membership in a singleton `groups` array. The current manifests declare 96 effective tool IDs after expansion. The proposed versions retain all 96. The four crate-local examples above are separate additions.

| Manifest | Tool entries on main | Proposed entries | Change |
| --- | ---: | ---: | --- |
| [Repository root](https://github.com/idiomatic-sh/idiomatic/blob/f4ae3bd802f030ef4a65e593c979723a1962d564/asymptote.toml) | 12 | 12 | Pin 0.2.0 and target the existing workflow linter to workflow and configuration edits under `.github/`. |
| [Asymptote](https://github.com/idiomatic-sh/idiomatic/blob/f4ae3bd802f030ef4a65e593c979723a1962d564/crates/asymptote/asymptote.toml) | 20 | 20 | Keep the existing product gates. |
| [Tastemaker](https://github.com/idiomatic-sh/idiomatic/blob/f4ae3bd802f030ef4a65e593c979723a1962d564/crates/tastemaker/asymptote.toml) | 20 | 20 | Keep the existing product gates. |
| [Ryo](https://github.com/idiomatic-sh/idiomatic/blob/f4ae3bd802f030ef4a65e593c979723a1962d564/crates/ryo/asymptote.toml) | 30 | 44 | Spell out 18 previously expanded tool IDs in place of four input patterns. Preserve the commands and IDs of the other 26. |

The product manifests below illustrate the existing broad workspace gates. Their tests and lints omit `target` and run even for edits to a shared toolchain or cross-product dependency.

**Version bootstrap.** The repository installer reads the CLI version from the [root pin](https://github.com/idiomatic-sh/idiomatic/blob/f4ae3bd802f030ef4a65e593c979723a1962d564/tools/install.py). Make the 0.2.0 binary available before activating 0.2.0 manifests. The root pin and the Asymptote Cargo workspace version are both 0.1.3 at this revision. The 0.1.3 reader rejects the proposed tool fields `groups` and `target`. The proposed 0.2.0 reader rejects the former `group` and `inputs` fields and runs literal commands.

Public main contains nine provider directories with Cargo packages: css, go, html, json, markdown, python, rust, toml, typescript. The three linter benchmark packages are python/ruff, rust/clippy, typescript/oxlint. The prior runner discovers directories, so the inventory was checked against both the tracked directory tree and its Cargo manifests. The four entries being replaced are `test-language` (nine IDs), `test-bench`, `bench` and `bench-timing` (three IDs each). The published main manifest has no `profile` capture.

The Ryo entries below retain their original groups, timeouts, nextest filters, affinity, collector arguments, BMF output and tolerances. They intentionally stay eligible on shared-code edits: for instance, each language job builds the whole workspace and its conformance tests read the CLI defaults.

**Step 1 · Convert existing memberships.** From the root of a checkout at the pinned revision, convert the old scalar fields to singleton arrays. For example, `group = "check"` becomes `groups = ["check"]`.

```sh
sed -E -i 's/^group = "([^"]+)"$/groups = ["\1"]/' \
  asymptote.toml crates/asymptote/asymptote.toml \
  crates/tastemaker/asymptote.toml crates/ryo/asymptote.toml
```

<details><summary>Step 2 · Apply the four TOML diffs with git apply --unidiff-zero</summary>

```diff
--- a/asymptote.toml
+++ b/asymptote.toml
@@ -2 +2 @@
-asymptote = "0.1.3"
+asymptote = "0.2.0"
@@ -21 +20,0 @@
-inputs = ["."]
@@ -70,0 +70 @@
+target = ".github/**"
@@ -75 +74,0 @@
-inputs = [".github"]
@@ -86 +84,0 @@
-inputs = ["cz.toml", "ci/src/ci/core/lint_code/outbound/messages/adapters/commitizen/adapter.py"]
@@ -114 +111,0 @@
-inputs = ["."]
--- a/crates/asymptote/asymptote.toml
+++ b/crates/asymptote/asymptote.toml
@@ -7 +6,0 @@
-inputs = [".", "../../rustfmt.toml", "../../rust-toolchain.toml"]
@@ -17 +15,0 @@
-inputs = [".", "../../tastemaker", "../.."]
@@ -39 +36,0 @@
-inputs = [".", "../../clippy.toml", "../../rust-toolchain.toml", "../../.cargo", "../../ci/src/ci/core/lint_code/outbound/diagnostics/adapters/cargo/adapter.py"]
@@ -47 +43,0 @@
-inputs = [".", "../../clippy.toml", "../../rust-toolchain.toml", "../../.cargo", "../../ci/src/ci"]
@@ -53 +49 @@
-# beyond the workspace (ci/src/ci/core/changed_scope/workflows_test.py RUN_TIME_READS), so its inputs name all of that. The BDD runners and the doctests,
+# beyond the workspace (ci/src/ci/core/changed_scope/workflows_test.py RUN_TIME_READS). The BDD runners and the doctests,
@@ -57 +52,0 @@
-inputs = ["Cargo.toml", "Cargo.lock", ".config", "crates", "../../rust-toolchain.toml", "../../.cargo", ".", "../tastemaker", "../.."]
@@ -65 +59,0 @@
-inputs = [".", "../../rust-toolchain.toml", "../../.cargo", "../tastemaker", "../.."]
@@ -73 +66,0 @@
-inputs = [".", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo", "../tastemaker", "../.."]
@@ -80 +72,0 @@
-inputs = [".", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo", "../tastemaker", "../.."]
@@ -88 +79,0 @@
-inputs = [".", "../../rust-toolchain.toml", "../../.cargo"]
@@ -97 +87,0 @@
-inputs = [".", "../../clippy.toml", "../../rust-toolchain.toml", "../../.cargo", "../../ci/src/ci/core/lint_code/outbound/diagnostics/adapters/cargo/adapter.py"]
@@ -106 +95,0 @@
-inputs = [".", "../../rust-toolchain.toml", "../../.cargo", "../tastemaker", "../.."]
@@ -114 +102,0 @@
-inputs = [".", "../../clippy.toml", "../../rust-toolchain.toml", "../../.cargo"]
@@ -121 +108,0 @@
-inputs = [".", "../../tools/lints", "../../rust-toolchain.toml", "../../.cargo"]
@@ -129 +115,0 @@
-inputs = [".", "../../rust-toolchain.toml", "../../.cargo", "../tastemaker", "../.."]
@@ -137 +122,0 @@
-inputs = [".", "../../rust-toolchain.toml", "../../.cargo"]
@@ -146 +130,0 @@
-inputs = [".", "../../rust-toolchain.toml", "../../.cargo", "../tastemaker", "../.."]
@@ -155 +138,0 @@
-inputs = [".", "../../rust-toolchain.toml", "../../.cargo"]
@@ -165 +147,0 @@
-inputs = [".", "../../clippy.toml", "../../rust-toolchain.toml", "../../.cargo", "../tastemaker", "../.."]
--- a/crates/tastemaker/asymptote.toml
+++ b/crates/tastemaker/asymptote.toml
@@ -8 +7,0 @@
-inputs = [".", "../ryo", "../../rustfmt.toml", "../../rust-toolchain.toml"]
@@ -18 +16,0 @@
-inputs = [".", "../../tastemaker", "../.."]
@@ -26 +23,0 @@
-inputs = [".", "../ryo"]
@@ -36 +32,0 @@
-inputs = [".", "../ryo", "../../clippy.toml", "../../rust-toolchain.toml", "../../.cargo", "../../ci/src/ci/core/lint_code/outbound/diagnostics/adapters/cargo/adapter.py"]
@@ -44 +39,0 @@
-inputs = [".", "../ryo", "../../clippy.toml", "../../rust-toolchain.toml", "../../.cargo", "../../ci/src/ci"]
@@ -50 +45 @@
-# beyond the workspace (ci/src/ci/core/changed_scope/workflows_test.py RUN_TIME_READS), so its inputs name all of that. The BDD runners and the doctests,
+# beyond the workspace (ci/src/ci/core/changed_scope/workflows_test.py RUN_TIME_READS). The BDD runners and the doctests,
@@ -54 +48,0 @@
-inputs = ["Cargo.toml", "Cargo.lock", ".config", "crates", "../ryo/Cargo.toml", "../ryo/crates", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo", "../.."]
@@ -62 +55,0 @@
-inputs = [".", "../ryo", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo", "../.."]
@@ -70 +62,0 @@
-inputs = [".", "../ryo", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo", "../.."]
@@ -79 +70,0 @@
-inputs = [".", "../ryo", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo", "../.."]
@@ -87 +77,0 @@
-inputs = [".", "../ryo", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo"]
@@ -96 +85,0 @@
-inputs = [".", "../ryo", "../../clippy.toml", "../../rust-toolchain.toml", "../../.cargo", "../../ci/src/ci/core/lint_code/outbound/diagnostics/adapters/cargo/adapter.py"]
@@ -105 +93,0 @@
-inputs = [".", "../ryo", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo", "../.."]
@@ -113 +100,0 @@
-inputs = [".", "../ryo", "../../clippy.toml", "../../rust-toolchain.toml", "../../.cargo"]
@@ -120 +106,0 @@
-inputs = [".", "../ryo", "../../tools/lints", "../../rust-toolchain.toml", "../../.cargo"]
@@ -128 +113,0 @@
-inputs = [".", "../ryo", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo", "../.."]
@@ -136 +120,0 @@
-inputs = [".", "../ryo", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo"]
@@ -145 +128,0 @@
-inputs = [".", "../ryo", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo", "../.."]
@@ -154 +136,0 @@
-inputs = [".", "../ryo", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo"]
@@ -169 +150,0 @@
-inputs = [".", "../ryo/crates", "../ryo/languages", "../../rust-toolchain.toml", "../../.cargo", "../../tastemaker/benchmarks"]
@@ -179 +159,0 @@
-inputs = [".", "../ryo", "../../clippy.toml", "../../rust-toolchain.toml", "../../.cargo", "../.."]
--- a/crates/ryo/asymptote.toml
+++ b/crates/ryo/asymptote.toml
@@ -7 +6,0 @@
-inputs = [".", "../../rustfmt.toml", "../../rust-toolchain.toml"]
@@ -17 +15,0 @@
-inputs = [".", "../../tastemaker", "../.."]
@@ -43 +40,0 @@
-inputs = [".", "../../clippy.toml", "../../rust-toolchain.toml", "../../.cargo", "../../ci/src/ci/core/lint_code/outbound/diagnostics/adapters/cargo/adapter.py"]
@@ -51 +47,0 @@
-inputs = [".", "../../clippy.toml", "../../rust-toolchain.toml", "../../.cargo", "../../ci/src/ci"]
@@ -56,3 +52 @@
-# The tests of every package under crates/, every feature on. `--workspace` builds every member whatever the filter names, so
-# the inputs are the whole workspace (`.`), with what ryo's tests read beyond it (../tastemaker, ../../tastemaker) and the
-# template's entries first. Every test tool of ryo names the same: inputs are coarse and safe. The BDD runners and the doctests,
+# Check the package filter with all workspace features. The BDD runners and the doctests,
@@ -62 +55,0 @@
-inputs = ["Cargo.toml", "Cargo.lock", ".config", "crates", "../../rust-toolchain.toml", "../../.cargo", "../../tastemaker", ".", "../tastemaker"]
@@ -70 +62,0 @@
-inputs = [".", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo", "../tastemaker"]
@@ -78 +69,0 @@
-inputs = [".", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo", "../tastemaker"]
@@ -87 +77,0 @@
-inputs = [".", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo", "../tastemaker"]
@@ -95 +84,0 @@
-inputs = [".", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo"]
@@ -103 +91,0 @@
-inputs = [".", "../tastemaker", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo"]
@@ -111 +98,0 @@
-inputs = [".", "../tastemaker", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo"]
@@ -120,9 +107,18 @@
-inputs = [".", "../tastemaker", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo"]
-
-[[tools]]
-id = "test-bench"
-groups = ["check"]
-# Each linter bench package's own tests (tests.rs), one tool per bench.
-run = ["cargo", "nextest", "run", "--workspace", "--locked", "--all-features", "--no-tests=fail", "-E", "package(=idiomatic-sh-ryo-{lang}-{linter}-benchmark)"]
-timeout-seconds = 3600
-inputs = ["languages/{lang}", "languages/{lang}/benchmarks/linters/{linter}", ".", "../tastemaker", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo"]
+
+[[tools]]
+id = "test-bench/python/ruff"
+groups = ["check"]
+run = ["cargo", "nextest", "run", "--workspace", "--locked", "--all-features", "--no-tests=fail", "-E", "package(=idiomatic-sh-ryo-python-ruff-benchmark)"]
+timeout-seconds = 3600
+
+[[tools]]
+id = "test-bench/rust/clippy"
+groups = ["check"]
+run = ["cargo", "nextest", "run", "--workspace", "--locked", "--all-features", "--no-tests=fail", "-E", "package(=idiomatic-sh-ryo-rust-clippy-benchmark)"]
+timeout-seconds = 3600
+
+[[tools]]
+id = "test-bench/typescript/oxlint"
+groups = ["check"]
+run = ["cargo", "nextest", "run", "--workspace", "--locked", "--all-features", "--no-tests=fail", "-E", "package(=idiomatic-sh-ryo-typescript-oxlint-benchmark)"]
+timeout-seconds = 3600
@@ -140 +135,0 @@
-inputs = [".", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo", "../tastemaker"]
@@ -149 +143,0 @@
-inputs = [".", "../../clippy.toml", "../../rust-toolchain.toml", "../../.cargo", "../../ci/src/ci/core/lint_code/outbound/diagnostics/adapters/cargo/adapter.py"]
@@ -158 +151,0 @@
-inputs = [".", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo", "../tastemaker"]
@@ -166 +158,0 @@
-inputs = [".", "../../clippy.toml", "../../rust-toolchain.toml", "../../.cargo"]
@@ -173 +164,0 @@
-inputs = [".", "../../tools/lints", "../../rust-toolchain.toml", "../../.cargo"]
@@ -181 +171,0 @@
-inputs = [".", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo", "../tastemaker"]
@@ -189 +178,0 @@
-inputs = [".", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo"]
@@ -198 +186,0 @@
-inputs = [".", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo", "../tastemaker"]
@@ -207,12 +195,55 @@
-inputs = [".", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo"]
-
-
-[[tools]]
-id = "test-language"
-groups = ["check"]
-# Each language's tests, one tool per directory of `languages` (the capture), each reported on its own. `--workspace` builds
-# every member, and the conformance reads the command line's default features (cli/Cargo.toml), so its inputs are the
-# whole workspace: an edit anywhere in ryo reruns every language.
-run = ["cargo", "nextest", "run", "--workspace", "--locked", "--all-features", "-E", "package(=idiomatic-sh-ryo-{lang})"]
-timeout-seconds = 3600
-inputs = ["languages/{lang}", ".", "../tastemaker", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo"]
+
+
+[[tools]]
+id = "test-language/css"
+groups = ["check"]
+run = ["cargo", "nextest", "run", "--workspace", "--locked", "--all-features", "-E", "package(=idiomatic-sh-ryo-css)"]
+timeout-seconds = 3600
+
+[[tools]]
+id = "test-language/go"
+groups = ["check"]
+run = ["cargo", "nextest", "run", "--workspace", "--locked", "--all-features", "-E", "package(=idiomatic-sh-ryo-go)"]
+timeout-seconds = 3600
+
+[[tools]]
+id = "test-language/html"
+groups = ["check"]
+run = ["cargo", "nextest", "run", "--workspace", "--locked", "--all-features", "-E", "package(=idiomatic-sh-ryo-html)"]
+timeout-seconds = 3600
+
+[[tools]]
+id = "test-language/json"
+groups = ["check"]
+run = ["cargo", "nextest", "run", "--workspace", "--locked", "--all-features", "-E", "package(=idiomatic-sh-ryo-json)"]
+timeout-seconds = 3600
+
+[[tools]]
+id = "test-language/markdown"
+groups = ["check"]
+run = ["cargo", "nextest", "run", "--workspace", "--locked", "--all-features", "-E", "package(=idiomatic-sh-ryo-markdown)"]
+timeout-seconds = 3600
+
+[[tools]]
+id = "test-language/python"
+groups = ["check"]
+run = ["cargo", "nextest", "run", "--workspace", "--locked", "--all-features", "-E", "package(=idiomatic-sh-ryo-python)"]
+timeout-seconds = 3600
+
+[[tools]]
+id = "test-language/rust"
+groups = ["check"]
+run = ["cargo", "nextest", "run", "--workspace", "--locked", "--all-features", "-E", "package(=idiomatic-sh-ryo-rust)"]
+timeout-seconds = 3600
+
+[[tools]]
+id = "test-language/toml"
+groups = ["check"]
+run = ["cargo", "nextest", "run", "--workspace", "--locked", "--all-features", "-E", "package(=idiomatic-sh-ryo-toml)"]
+timeout-seconds = 3600
+
+[[tools]]
+id = "test-language/typescript"
+groups = ["check"]
+run = ["cargo", "nextest", "run", "--workspace", "--locked", "--all-features", "-E", "package(=idiomatic-sh-ryo-typescript)"]
+timeout-seconds = 3600
@@ -228 +258,0 @@
-inputs = [".", "../tastemaker", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo"]
@@ -241 +270,0 @@
-inputs = [".", "../../rust-toolchain.toml", "../../.cargo"]
@@ -250,4 +279,3 @@
-inputs = [".", "../../clippy.toml", "../../rust-toolchain.toml", "../../.cargo", "../tastemaker", "../../tastemaker"]
-
-[[tools]]
-id = "bench"
+
+[[tools]]
+id = "bench/python/ruff"
@@ -255,7 +283 @@
-# Each linter bench over every project of its language: every default verified against its cases, then ryo and the pinned
-# reference over each project, any difference a failure, and the run's deterministic measures as one BMF document: what the
-# cold run leaves in its store (`store-bytes`, `store-files`, held exactly) and the peak memory of each run. The pull request's
-# `bench` job judges these alone: a shared runner moves the run's times from run to run, so they are `bench-timing`'s,
-# which no pull request is judged by. The whole process tree runs on processors 0-3 with RAYON_NUM_THREADS=4, and the collector refuses any
-# processor count but four. benchmarks.yml's hand-run bench-seed job seeds the lock on the runner that judges it.
-run = ["taskset", "-c", "0-3", "env", "RAYON_NUM_THREADS=4", "cargo", "run", "--locked", "--release", "-p", "idiomatic-sh-ryo-benchmark", "--bin", "ryo-benchmark-collector", "--", "bench", "languages/{lang}/benchmarks/linters/{linter}"]
+run = ["taskset", "-c", "0-3", "env", "RAYON_NUM_THREADS=4", "cargo", "run", "--locked", "--release", "-p", "idiomatic-sh-ryo-benchmark", "--bin", "ryo-benchmark-collector", "--", "bench", "languages/python/benchmarks/linters/ruff"]
@@ -265,4 +287,19 @@
-inputs = ["languages/{lang}", "languages/{lang}/benchmarks/linters/{linter}", ".", "../../tools/install.py", "../../rust-toolchain.toml", "../../.cargo"]
-
-[[tools]]
-id = "bench-timing"
+
+[[tools]]
+id = "bench/rust/clippy"
+groups = ["bench"]
+run = ["taskset", "-c", "0-3", "env", "RAYON_NUM_THREADS=4", "cargo", "run", "--locked", "--release", "-p", "idiomatic-sh-ryo-benchmark", "--bin", "ryo-benchmark-collector", "--", "bench", "languages/rust/benchmarks/linters/clippy"]
+output = "bmf"
+tolerance-percent = { peak-rss-bytes = 5, warm-peak-rss-bytes = 5, edited-peak-rss-bytes = 5, store-bytes = 1 }
+timeout-seconds = 21600
+
+[[tools]]
+id = "bench/typescript/oxlint"
+groups = ["bench"]
+run = ["taskset", "-c", "0-3", "env", "RAYON_NUM_THREADS=4", "cargo", "run", "--locked", "--release", "-p", "idiomatic-sh-ryo-benchmark", "--bin", "ryo-benchmark-collector", "--", "bench", "languages/typescript/benchmarks/linters/oxlint"]
+output = "bmf"
+tolerance-percent = { peak-rss-bytes = 5, warm-peak-rss-bytes = 5, edited-peak-rss-bytes = 5, store-bytes = 1 }
+timeout-seconds = 21600
+
+[[tools]]
+id = "bench-timing/python/ruff"
@@ -270,6 +307 @@
-# The same run as `bench`, publishing its timing measures alone: the cold, warm and edited runs' CPU and wall seconds, each
-# rule's verification times and each shape's growth. A shared runner moves them from run to run, so no pull request is judged
-# by them. It repeats the whole bench, so no workflow runs it (no job runs the bench twice): a developer runs it alone to
-# read a change's cost. The one pin of every timed measure: the whole process tree runs on processors 0-3 with
-# RAYON_NUM_THREADS=4.
-run = ["taskset", "-c", "0-3", "env", "RAYON_NUM_THREADS=4", "cargo", "run", "--locked", "--release", "-p", "idiomatic-sh-ryo-benchmark", "--bin", "ryo-benchmark-collector", "--", "bench-timing", "languages/{lang}/benchmarks/linters/{linter}"]
+run = ["taskset", "-c", "0-3", "env", "RAYON_NUM_THREADS=4", "cargo", "run", "--locked", "--release", "-p", "idiomatic-sh-ryo-benchmark", "--bin", "ryo-benchmark-collector", "--", "bench-timing", "languages/python/benchmarks/linters/ruff"]
@@ -279 +311,16 @@
-inputs = ["languages/{lang}", "languages/{lang}/benchmarks/linters/{linter}", ".", "../../tools/install.py", "../../rust-toolchain.toml", "../../.cargo"]
+
+[[tools]]
+id = "bench-timing/rust/clippy"
+groups = ["bench-timing"]
+run = ["taskset", "-c", "0-3", "env", "RAYON_NUM_THREADS=4", "cargo", "run", "--locked", "--release", "-p", "idiomatic-sh-ryo-benchmark", "--bin", "ryo-benchmark-collector", "--", "bench-timing", "languages/rust/benchmarks/linters/clippy"]
+output = "bmf"
+tolerance-percent = { cpu-s = 10, wall-s = 15, warm-cpu-s = 10, edited-cpu-s = 10, total-ms = 10, max-case-ms = 10, compile-ms = 10, doubling-ratio = 10, larger-ms = 10 }
+timeout-seconds = 21600
+
+[[tools]]
+id = "bench-timing/typescript/oxlint"
+groups = ["bench-timing"]
+run = ["taskset", "-c", "0-3", "env", "RAYON_NUM_THREADS=4", "cargo", "run", "--locked", "--release", "-p", "idiomatic-sh-ryo-benchmark", "--bin", "ryo-benchmark-collector", "--", "bench-timing", "languages/typescript/benchmarks/linters/oxlint"]
+output = "bmf"
+tolerance-percent = { cpu-s = 10, wall-s = 15, warm-cpu-s = 10, edited-cpu-s = 10, total-ms = 10, max-case-ms = 10, compile-ms = 10, doubling-ratio = 10, larger-ms = 10 }
+timeout-seconds = 21600
```

</details>
