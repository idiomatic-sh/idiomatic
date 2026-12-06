# Proposed Asymptote 0.2.0 tool contract

1. **No variables.** One `[[tools]]` entry declares one tool ID and one command. Asymptote passes `run` and `fix` arguments verbatim. Braces in a regex, a shell argument or a filename have no substitution meaning to Asymptote.
2. **Use `target` to identify changes.** A tool can declare one manifest-relative Git glob. It matches changed paths to the tool. Even when several paths match, that ID is selected only once.

| Invocation | Selection inside the requested group |
| --- | --- |
| `asymptote check --groups local --since origin/main` | Match paths changed from the merge base to HEAD. Keep the existing accepted-findings comparison for that revision. |
| `asymptote check --hook pre-commit` | Match staged paths against the tools in the hook’s configured groups. |
| `asymptote check --groups local` | Select every tool in the group. |

A tool without `target` stays eligible on every run of its group. After selection, `inputs` determines whether a cached result is valid. A shared dependency listed only in `inputs` invalidates a selected tool’s cached result. Changing it alone does not match a crate-only `target`. Keep full CI gates eligible for those shared edits.

### Example on the refactor branch

Run from `crates/ryo` at the [symbols PR revision](https://github.com/idiomatic-sh/idiomatic/blob/d85849bebefead541e25bf880080911bc62bdcb4/crates/ryo/tmp/Cargo.toml). These optional local checks use the temporary workspace that actually owns the two packages on that branch.

```toml
[[tools]]
id = "test/table"
group = "local"
target = "crates/domain/idiomatic-sh-ryo-table/**"
run = ["cargo", "test", "--manifest-path", "crates/domain/idiomatic-sh-ryo-table/Cargo.toml", "--locked", "--offline"]
inputs = ["crates/domain/idiomatic-sh-ryo-table", "tmp/Cargo.toml", "tmp/Cargo.lock", "tools/benchmark", "../../tools/instrumentation", "../../rust-toolchain.toml", "../../.cargo"]

[[tools]]
id = "test/symbols"
group = "local"
target = "crates/domain/idiomatic-sh-ryo-symbols/**"
run = ["cargo", "test", "--manifest-path", "crates/domain/idiomatic-sh-ryo-symbols/Cargo.toml", "--locked", "--offline"]
inputs = ["crates/domain/idiomatic-sh-ryo-symbols", "tmp/Cargo.toml", "tmp/Cargo.lock", "tools/benchmark", "../../tools/instrumentation", "../../rust-toolchain.toml", "../../.cargo"]
```

**Cold cache, table-only PR.** If only `crates/domain/idiomatic-sh-ryo-table/src/lib.rs` changes, the table glob selects `test/table`. With `--groups local --since <base>`, Asymptote selects only table. An empty cache executes its full package test command once; a valid warm result can be reused. Under 0.1.3, `--since` selects the findings baseline only. The refactor example is separate from the four manifests below.

## Public repository manifests before and after

The proposed diffs below apply to all four tracked Asymptote manifests at [public main f4ae3bd802](https://github.com/idiomatic-sh/idiomatic/tree/f4ae3bd802f030ef4a65e593c979723a1962d564). Each links to the complete original. Lines outside a diff keep their existing values. The current manifests declare 96 effective tool IDs after expansion. The examples retain those 96 and add two local values tests.

| Manifest | Tool entries on main | Proposed entries | Change |
| --- | ---: | ---: | --- |
| Repository root | 12 | 12 | Pin 0.2.0 and target the existing workflow linter at its declared `.github` input. |
| Asymptote | 20 | 21 | Keep all full gates. Add an optional local Rust unit-test command for the values crate. |
| Tastemaker | 20 | 21 | Keep all full gates. Add the equivalent optional local check in its own workspace. |
| Ryo | 30 | 44 | Spell out 18 previously expanded tool IDs in place of four input patterns. Keep the other 26 exact. |

Run the local group from the owning product directory. A values-only target is appropriate for quick feedback on those source files. Existing workspace tests, formatting, Clippy and full CI retain their original inputs and scope, including shared toolchain configuration and cross-product dependencies.

**Version bootstrap.** The repository installer reads the CLI version from the [root pin](https://github.com/idiomatic-sh/idiomatic/blob/f4ae3bd802f030ef4a65e593c979723a1962d564/tools/install.py). Make the 0.2.0 binary available before activating 0.2.0 manifests. The root pin and the Asymptote Cargo workspace version are both 0.1.3 at this revision. The 0.1.3 reader rejects the new `target` field. The proposed 0.2.0 reader executes literal entries and does not expand old argument placeholders.

<details>
<summary>asymptote.toml — runner pin and workflow linter</summary>

[Current asymptote.toml](https://github.com/idiomatic-sh/idiomatic/blob/f4ae3bd802f030ef4a65e593c979723a1962d564/asymptote.toml)

```diff
--- a/asymptote.toml
+++ b/asymptote.toml
@@ -1,4 +1,4 @@
 # The asymptote this repository needs: every run of another stops, and `tools/install.py` installs this one.
-asymptote = "0.1.3"
+asymptote = "0.2.0"

 # The repository root is the asymptote workspace: its members are the products, each with an asymptote.toml and a lock of its own,
@@ -69,4 +69,5 @@
 [[tools]]
 id = "actionlint"
+target = ".github/**"
 group = "repository"
 # GitHub's own schema and expressions in the workflows.
```

</details>

<details>
<summary>crates/asymptote/asymptote.toml — optional local values tests</summary>

[Current crates/asymptote/asymptote.toml](https://github.com/idiomatic-sh/idiomatic/blob/f4ae3bd802f030ef4a65e593c979723a1962d564/crates/asymptote/asymptote.toml)

```diff
--- a/crates/asymptote/asymptote.toml
+++ b/crates/asymptote/asymptote.toml
@@ -164,2 +164,9 @@
 timeout-seconds = 7200
 inputs = [".", "../../clippy.toml", "../../rust-toolchain.toml", "../../.cargo", "../tastemaker", "../.."]
+
+[[tools]]
+id = "test/values"
+group = "local"
+target = "crates/values/**"
+run = ["cargo", "test", "--manifest-path", "crates/values/Cargo.toml", "--lib", "--locked", "--offline"]
+inputs = ["crates/values", "Cargo.toml", "Cargo.lock", "../../rust-toolchain.toml", "../../.cargo"]
```

</details>

<details>
<summary>crates/tastemaker/asymptote.toml — optional local values tests</summary>

[Current crates/tastemaker/asymptote.toml](https://github.com/idiomatic-sh/idiomatic/blob/f4ae3bd802f030ef4a65e593c979723a1962d564/crates/tastemaker/asymptote.toml)

```diff
--- a/crates/tastemaker/asymptote.toml
+++ b/crates/tastemaker/asymptote.toml
@@ -178,2 +178,9 @@
 timeout-seconds = 7200
 inputs = [".", "../ryo", "../../clippy.toml", "../../rust-toolchain.toml", "../../.cargo", "../.."]
+
+[[tools]]
+id = "test/values"
+group = "local"
+target = "crates/values/**"
+run = ["cargo", "test", "--manifest-path", "crates/values/Cargo.toml", "--lib", "--locked", "--offline"]
+inputs = ["crates/values", "Cargo.toml", "Cargo.lock", "../../rust-toolchain.toml", "../../.cargo"]
```

</details>

### Ryo’s existing tool IDs

Public main contains nine provider directories with Cargo packages: css, go, html, json, markdown, python, rust, toml, typescript. The three linter benchmark packages are python/ruff, rust/clippy, typescript/oxlint. The prior runner discovers directories, so the inventory was checked against both the tracked directory tree and its Cargo manifests. The four entries being replaced are `test-language` (nine IDs), `test-bench`, `bench` and `bench-timing` (three IDs each). The published main manifest has no `profile` capture.

The Ryo entries below retain their original groups, inputs, timeouts, nextest filters, affinity, collector arguments, BMF output and tolerances. They intentionally stay eligible on shared-code edits: for instance, each language job builds the whole workspace and its conformance tests read the CLI defaults.

<details>
<summary>crates/ryo/asymptote.toml — all four capture entries replaced by explicit TOML</summary>

[Current crates/ryo/asymptote.toml](https://github.com/idiomatic-sh/idiomatic/blob/f4ae3bd802f030ef4a65e593c979723a1962d564/crates/ryo/asymptote.toml)

```diff
--- a/crates/ryo/asymptote.toml
+++ b/crates/ryo/asymptote.toml
@@ -121,10 +121,23 @@

 [[tools]]
-id = "test-bench"
-group = "check"
-# Each linter bench package's own tests (tests.rs), one tool per bench.
-run = ["cargo", "nextest", "run", "--workspace", "--locked", "--all-features", "--no-tests=fail", "-E", "package(=idiomatic-sh-ryo-{lang}-{linter}-benchmark)"]
-timeout-seconds = 3600
-inputs = ["languages/{lang}", "languages/{lang}/benchmarks/linters/{linter}", ".", "../tastemaker", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo"]
+id = "test-bench/python/ruff"
+group = "check"
+run = ["cargo", "nextest", "run", "--workspace", "--locked", "--all-features", "--no-tests=fail", "-E", "package(=idiomatic-sh-ryo-python-ruff-benchmark)"]
+timeout-seconds = 3600
+inputs = ["languages/python", "languages/python/benchmarks/linters/ruff", ".", "../tastemaker", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo"]
+
+[[tools]]
+id = "test-bench/rust/clippy"
+group = "check"
+run = ["cargo", "nextest", "run", "--workspace", "--locked", "--all-features", "--no-tests=fail", "-E", "package(=idiomatic-sh-ryo-rust-clippy-benchmark)"]
+timeout-seconds = 3600
+inputs = ["languages/rust", "languages/rust/benchmarks/linters/clippy", ".", "../tastemaker", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo"]
+
+[[tools]]
+id = "test-bench/typescript/oxlint"
+group = "check"
+run = ["cargo", "nextest", "run", "--workspace", "--locked", "--all-features", "--no-tests=fail", "-E", "package(=idiomatic-sh-ryo-typescript-oxlint-benchmark)"]
+timeout-seconds = 3600
+inputs = ["languages/typescript", "languages/typescript/benchmarks/linters/oxlint", ".", "../tastemaker", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo"]

 [[tools]]
@@ -209,12 +222,65 @@

 [[tools]]
-id = "test-language"
-group = "check"
-# Each language's tests, one tool per directory of `languages` (the capture), each reported on its own. `--workspace` builds
-# every member, and the conformance reads the command line's default features (cli/Cargo.toml), so its inputs are the
-# whole workspace: an edit anywhere in ryo reruns every language.
-run = ["cargo", "nextest", "run", "--workspace", "--locked", "--all-features", "-E", "package(=idiomatic-sh-ryo-{lang})"]
-timeout-seconds = 3600
-inputs = ["languages/{lang}", ".", "../tastemaker", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo"]
+id = "test-language/css"
+group = "check"
+run = ["cargo", "nextest", "run", "--workspace", "--locked", "--all-features", "-E", "package(=idiomatic-sh-ryo-css)"]
+timeout-seconds = 3600
+inputs = ["languages/css", ".", "../tastemaker", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo"]
+
+[[tools]]
+id = "test-language/go"
+group = "check"
+run = ["cargo", "nextest", "run", "--workspace", "--locked", "--all-features", "-E", "package(=idiomatic-sh-ryo-go)"]
+timeout-seconds = 3600
+inputs = ["languages/go", ".", "../tastemaker", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo"]
+
+[[tools]]
+id = "test-language/html"
+group = "check"
+run = ["cargo", "nextest", "run", "--workspace", "--locked", "--all-features", "-E", "package(=idiomatic-sh-ryo-html)"]
+timeout-seconds = 3600
+inputs = ["languages/html", ".", "../tastemaker", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo"]
+
+[[tools]]
+id = "test-language/json"
+group = "check"
+run = ["cargo", "nextest", "run", "--workspace", "--locked", "--all-features", "-E", "package(=idiomatic-sh-ryo-json)"]
+timeout-seconds = 3600
+inputs = ["languages/json", ".", "../tastemaker", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo"]
+
+[[tools]]
+id = "test-language/markdown"
+group = "check"
+run = ["cargo", "nextest", "run", "--workspace", "--locked", "--all-features", "-E", "package(=idiomatic-sh-ryo-markdown)"]
+timeout-seconds = 3600
+inputs = ["languages/markdown", ".", "../tastemaker", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo"]
+
+[[tools]]
+id = "test-language/python"
+group = "check"
+run = ["cargo", "nextest", "run", "--workspace", "--locked", "--all-features", "-E", "package(=idiomatic-sh-ryo-python)"]
+timeout-seconds = 3600
+inputs = ["languages/python", ".", "../tastemaker", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo"]
+
+[[tools]]
+id = "test-language/rust"
+group = "check"
+run = ["cargo", "nextest", "run", "--workspace", "--locked", "--all-features", "-E", "package(=idiomatic-sh-ryo-rust)"]
+timeout-seconds = 3600
+inputs = ["languages/rust", ".", "../tastemaker", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo"]
+
+[[tools]]
+id = "test-language/toml"
+group = "check"
+run = ["cargo", "nextest", "run", "--workspace", "--locked", "--all-features", "-E", "package(=idiomatic-sh-ryo-toml)"]
+timeout-seconds = 3600
+inputs = ["languages/toml", ".", "../tastemaker", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo"]
+
+[[tools]]
+id = "test-language/typescript"
+group = "check"
+run = ["cargo", "nextest", "run", "--workspace", "--locked", "--all-features", "-E", "package(=idiomatic-sh-ryo-typescript)"]
+timeout-seconds = 3600
+inputs = ["languages/typescript", ".", "../tastemaker", "../../tastemaker", "../../rust-toolchain.toml", "../../.cargo"]

 [[tools]]
@@ -251,29 +317,54 @@

 [[tools]]
-id = "bench"
+id = "bench/python/ruff"
 group = "bench"
-# Each linter bench over every project of its language: every default verified against its cases, then ryo and the pinned
-# reference over each project, any difference a failure, and the run's deterministic measures as one BMF document: what the
-# cold run leaves in its store (`store-bytes`, `store-files`, held exactly) and the peak memory of each run. The pull request's
-# `bench` job judges these alone: a shared runner moves the run's times from run to run, so they are `bench-timing`'s,
-# which no pull request is judged by. The whole process tree runs on processors 0-3 with RAYON_NUM_THREADS=4, and the collector refuses any
-# processor count but four. benchmarks.yml's hand-run bench-seed job seeds the lock on the runner that judges it.
-run = ["taskset", "-c", "0-3", "env", "RAYON_NUM_THREADS=4", "cargo", "run", "--locked", "--release", "-p", "idiomatic-sh-ryo-benchmark", "--bin", "ryo-benchmark-collector", "--", "bench", "languages/{lang}/benchmarks/linters/{linter}"]
+run = ["taskset", "-c", "0-3", "env", "RAYON_NUM_THREADS=4", "cargo", "run", "--locked", "--release", "-p", "idiomatic-sh-ryo-benchmark", "--bin", "ryo-benchmark-collector", "--", "bench", "languages/python/benchmarks/linters/ruff"]
 output = "bmf"
 tolerance-percent = { peak-rss-bytes = 5, warm-peak-rss-bytes = 5, edited-peak-rss-bytes = 5, store-bytes = 1 }
 timeout-seconds = 21600
-inputs = ["languages/{lang}", "languages/{lang}/benchmarks/linters/{linter}", ".", "../../tools/install.py", "../../rust-toolchain.toml", "../../.cargo"]
-
-[[tools]]
-id = "bench-timing"
+inputs = ["languages/python", "languages/python/benchmarks/linters/ruff", ".", "../../tools/install.py", "../../rust-toolchain.toml", "../../.cargo"]
+
+[[tools]]
+id = "bench/rust/clippy"
+group = "bench"
+run = ["taskset", "-c", "0-3", "env", "RAYON_NUM_THREADS=4", "cargo", "run", "--locked", "--release", "-p", "idiomatic-sh-ryo-benchmark", "--bin", "ryo-benchmark-collector", "--", "bench", "languages/rust/benchmarks/linters/clippy"]
+output = "bmf"
+tolerance-percent = { peak-rss-bytes = 5, warm-peak-rss-bytes = 5, edited-peak-rss-bytes = 5, store-bytes = 1 }
+timeout-seconds = 21600
+inputs = ["languages/rust", "languages/rust/benchmarks/linters/clippy", ".", "../../tools/install.py", "../../rust-toolchain.toml", "../../.cargo"]
+
+[[tools]]
+id = "bench/typescript/oxlint"
+group = "bench"
+run = ["taskset", "-c", "0-3", "env", "RAYON_NUM_THREADS=4", "cargo", "run", "--locked", "--release", "-p", "idiomatic-sh-ryo-benchmark", "--bin", "ryo-benchmark-collector", "--", "bench", "languages/typescript/benchmarks/linters/oxlint"]
+output = "bmf"
+tolerance-percent = { peak-rss-bytes = 5, warm-peak-rss-bytes = 5, edited-peak-rss-bytes = 5, store-bytes = 1 }
+timeout-seconds = 21600
+inputs = ["languages/typescript", "languages/typescript/benchmarks/linters/oxlint", ".", "../../tools/install.py", "../../rust-toolchain.toml", "../../.cargo"]
+
+[[tools]]
+id = "bench-timing/python/ruff"
 group = "bench-timing"
-# The same run as `bench`, publishing its timing measures alone: the cold, warm and edited runs' CPU and wall seconds, each
-# rule's verification times and each shape's growth. A shared runner moves them from run to run, so no pull request is judged
-# by them. It repeats the whole bench, so no workflow runs it (no job runs the bench twice): a developer runs it alone to
-# read a change's cost. The one pin of every timed measure: the whole process tree runs on processors 0-3 with
-# RAYON_NUM_THREADS=4.
-run = ["taskset", "-c", "0-3", "env", "RAYON_NUM_THREADS=4", "cargo", "run", "--locked", "--release", "-p", "idiomatic-sh-ryo-benchmark", "--bin", "ryo-benchmark-collector", "--", "bench-timing", "languages/{lang}/benchmarks/linters/{linter}"]
+run = ["taskset", "-c", "0-3", "env", "RAYON_NUM_THREADS=4", "cargo", "run", "--locked", "--release", "-p", "idiomatic-sh-ryo-benchmark", "--bin", "ryo-benchmark-collector", "--", "bench-timing", "languages/python/benchmarks/linters/ruff"]
 output = "bmf"
 tolerance-percent = { cpu-s = 10, wall-s = 15, warm-cpu-s = 10, edited-cpu-s = 10, total-ms = 10, max-case-ms = 10, compile-ms = 10, doubling-ratio = 10, larger-ms = 10 }
 timeout-seconds = 21600
-inputs = ["languages/{lang}", "languages/{lang}/benchmarks/linters/{linter}", ".", "../../tools/install.py", "../../rust-toolchain.toml", "../../.cargo"]
+inputs = ["languages/python", "languages/python/benchmarks/linters/ruff", ".", "../../tools/install.py", "../../rust-toolchain.toml", "../../.cargo"]
+
+[[tools]]
+id = "bench-timing/rust/clippy"
+group = "bench-timing"
+run = ["taskset", "-c", "0-3", "env", "RAYON_NUM_THREADS=4", "cargo", "run", "--locked", "--release", "-p", "idiomatic-sh-ryo-benchmark", "--bin", "ryo-benchmark-collector", "--", "bench-timing", "languages/rust/benchmarks/linters/clippy"]
+output = "bmf"
+tolerance-percent = { cpu-s = 10, wall-s = 15, warm-cpu-s = 10, edited-cpu-s = 10, total-ms = 10, max-case-ms = 10, compile-ms = 10, doubling-ratio = 10, larger-ms = 10 }
+timeout-seconds = 21600
+inputs = ["languages/rust", "languages/rust/benchmarks/linters/clippy", ".", "../../tools/install.py", "../../rust-toolchain.toml", "../../.cargo"]
+
+[[tools]]
+id = "bench-timing/typescript/oxlint"
+group = "bench-timing"
+run = ["taskset", "-c", "0-3", "env", "RAYON_NUM_THREADS=4", "cargo", "run", "--locked", "--release", "-p", "idiomatic-sh-ryo-benchmark", "--bin", "ryo-benchmark-collector", "--", "bench-timing", "languages/typescript/benchmarks/linters/oxlint"]
+output = "bmf"
+tolerance-percent = { cpu-s = 10, wall-s = 15, warm-cpu-s = 10, edited-cpu-s = 10, total-ms = 10, max-case-ms = 10, compile-ms = 10, doubling-ratio = 10, larger-ms = 10 }
+timeout-seconds = 21600
+inputs = ["languages/typescript", "languages/typescript/benchmarks/linters/oxlint", ".", "../../tools/install.py", "../../rust-toolchain.toml", "../../.cargo"]
```

</details>
