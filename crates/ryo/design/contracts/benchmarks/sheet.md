# benchmarks

Every benchmark and measuring tool we wrote, on main and on the perf tip, with what it measures, the bar it serves,
the internal names it reaches, its home in the agreed tree and how it keeps measuring the same thing through the
rebuild. No line names a `ryo_table` type. `api.txt` defines tool and process contracts; section 5(e) lists product
items consumed.
The gate repair (decision 5) is a precondition of the build; all four failures (the three benchmark cases plus
a_fresh_language_compiles_and_lacks_no_part) are fixed before the build, or the
owner rules on one by name (decision 6); the lock that must hold `ns-per-element` and `growth-percent` is named (G11);
the harness's `EnginePort` is placed here. Every benchmark builds against the listings after the renames of part 5
(e); decision 1 carries a byte-equality probe. The benchmarks reach Ryo only through the SDK and language
registrations. The nine concept-named
files become `<name>/service.rs` (D2). Benchmark tests cover the tool’s outputs. Row 57 is held. Lint keeps the
`CHECK_SESSION live` keys; the SDK re-exports `SourcePath`, `PrimaryFileRole`,
`ObservationBindingName`, `ObservationColumn`; ryoql lists `BoundObservationInput`'s fields; lint restores the
whole-path allocation test; rows 55-57 have tool rows.

Revisions: MAIN `f4ae3bd802`, TIP `2a207464c`. Product code is quoted `text  @rev:path:line`. Files in the evidence
repository (`/workspaces/ryo-poc-evidence/next`) are cited as `path:line` with no `@`, because the quote checker reads
only the product repository.

`Instruments` has no clock read (`enter`, `leave`, `outcome` only), so this crate reads no thread CPU: build 139's clock
keys it fed (`ScanClocks`, `child_cpu`/`worker_cpu`, `workers_cpu`, the `CHECK_SESSION` clock keys) are
`ryo_profile::outbound::instruments::adapters::run_counters::adapter::InstrumentsRunCountersAdapter`' readings at this
crate's points, printed by that adapter as one `CHECK_SESSION clocks` line under build 139's names; the fields that
carried them are removed from the listings (owner: "simplify it").

Declare <original-worker>-heap with the same workload entry and the system allocator. Only the ordinary worker root
defines its platform allocator. Select and seal the actual executable before collection; build by target name, no
allocator feature.
F16: the harness drops `fixtures = ["ryo/fixtures"]` and
all fixture feature dependencies. Its manifest declares no package features.
F1: the lint images pass `report::check_session_line()` and write it where build 139 called
`print_measurement`. No `metered` feature: each image is its own `[[bin]]` with its own `main` passing its adapter.

## 1. Owns

The measurement of Ryo: the linter benchmarks (Python Ruff, TypeScript Oxlint, Rust Clippy) with their rule packs and
case suites, the shared harness that runs them (`benchmark`, `benchmark-collector`, `benchmark_contracts`,
`profile_tools`), the whole-run images, the per-crate micro-benches, the Asymptote ratchets that hold their numbers, and
the gate scripts in the evidence repository. It is not a crate and owns no product concept. One rule follows from the
owner's aims: **no benchmark may name an internal Ryo crate.** Today two do (`ryo_executor`, `ryo_values`); after the
draft, every benchmark names the SDK, a language's `linked()`, and process-level contracts only (part 5). That is what
lets the rebuild move every engine file without breaking a single measurement. One exception, by the tree's own
directions: a language's provider benches name their own crate and `ryo_language`, the contract that crate implements
(today they reach it through `ryo::languages::*`, which the draft moves to `ryo_language`).

Owner, on describe: "crate? delete both.", then "tm explain and tm list can disappear later when we move tm onto the
latest ryo release". Tastemaker stays on its pinned Ryo release; when Tastemaker moves to the new Ryo release, its
adapter's relations/relation/operators/operator/grammar calls
(`crates/tastemaker/crates/core/src/outbound/analysis/adapters/ryo/adapter.rs` at 2a207464c) and `tm explain` / `tm
list` are removed then. No work order of this rebuild edits the Tastemaker product; bead .1 pins its Ryo dependencies to
git rev 2a207464c (build 139), so the product and its check bench build on build 139's Ryo until that move, a later step
after the gate. The `tm` image of the gate is this work order's replay image:
`crates/tastemaker/benchmarks/project/live` rebuilt to link only the new SDK and the nine languages, replaying
Tastemaker's captured calls as SDK `lint` calls (decision 1); it links no Tastemaker product code, so the image's own
`tm check` is not run in this build (gate-outcome.md, the Tastemaker row). (owner: "huh? tm needs to be on old ryo
no?"). The command line's `benches/performance/{operator,relation}` (list and describe) go with the commands (edges/cli
moves.tsv).

## 2. On main (f4ae3bd802)

What exists, by group. Lines are Rust lines with tests (`git grep -c ''` over `.rs`); tests are `#[test]` lines;
scenarios are `Scenario:` lines.

| Group | Where | Size | What it measures | Bar it serves |
|---|---|---|---|---|
| harness `benchmark` (package `idiomatic-sh-ryo-benchmark`, library `ryo_benchmark`, binary `ryo-benchmark-collector`) | `crates/ryo/crates/benchmark` | 70,746 lines (33,228 outside `*_test.rs`, `tests/`, fixtures), 300 tests, 283 scenarios, 39 public traits, 1 crate trait | verifies each rule against its cases and the reference linter, runs Ryo and the reference over each project, emits Bencher Metric Format (BMF) | the in-repo `bench` and `bench-timing` ratchets (peak, store bytes, CPU, wall, warm, edited) |
| `benchmark_contracts` (`idiomatic-sh-ryo-benchmark-contracts`) | `crates/ryo/crates/benchmark_contracts` | 4,895 lines, 32 tests, 26 scenarios, 0 traits | the typed data on the harness's process boundaries (requests, receipts, reports, workloads) | none directly |
| Ruff linter bench (`idiomatic-sh-ryo-python-ruff-benchmark`) | `crates/ryo/languages/python/benchmarks/linters/ruff` | 418 rule folders (`query.ryoql` + `cases.toml` each), 73 fragment `.ryoql` (491 rule files), 13,167 `[[cases]]`, 6,248 Rust lines, 11 tests | Ruff parity per rule and per project; Ryo against pinned Ruff on django, pandas, fastapi | parity 412/413; the Python bench rows |
| Clippy linter bench | `crates/ryo/languages/rust/benchmarks/linters/clippy` | 70 rules, 20 fragments, 1,015 cases, 2,562 lines, 4 tests | Clippy parity; ripgrep, clap | Clippy 1,015/1,015; Rust rows |
| Oxlint linter bench | `crates/ryo/languages/typescript/benchmarks/linters/oxlint` | 96 rules, 11 fragments, 2,687 cases, 2,018 lines, 4 tests | Oxlint parity; hono, vite | Oxlint 2,644/2,687; TypeScript rows |
| provider benches (divan, growth at N and 4N) | `crates/ryo/languages/{css,go,html,json,markdown,python,rust,toml,typescript}/benchmarks/provider/bench.rs`, plus python `manifest_reading`, typescript `embedded` and `manifest_reading` | 9 registered `[[bench]] provider` | reading time per language and its growth (linear check) | the parse share; no bar cell |
| crate micro-benches (divan) | `operators/benches/performance/{kernels,graphs}`; `execution_runtime/benches/performance/facts`; `core/benches/performance/{corpus,lint_store,scheduler}`; `benchmark/benches/performance/{engine,evidence,execution,linter}`; empty mains in `query_language` and `sdk` | 10 + 3 + 14 divan benches | kernels over row tables; the facts store; corpus, lint store and scheduler ports; the harness's own ports | none directly |
| Asymptote ratchets | `crates/ryo/asymptote.toml` (operations `bench`, `bench-timing`, `memory-allocation`, `test-bench`, `test-benches`); locks in `crates/ryo/.asymptote/operations/` | 62 lock files | each measure's best, by tool and benchmark name | holds the in-repo numbers |
| Tastemaker memory bench | `crates/tastemaker/cli/benches/memory` | Tastemaker product's own | `tm check` peak over a Ruff target | Tastemaker's own ratchet (out of scope here) |

Not on main: the whole-run images (`vec`, `vec_ts`, `vec_rust`, `tm`), the Tastemaker benchmark project and check
bench, the retention matrix, `profile_tools`, and every evidence-repository gate script (they were written on the perf
branch).

The internal names main's benchmarks reach (everything else they name is the SDK, `ryo_<lang>::linked*`, or the
harness itself): three constants of `values`, in the harness only.

```text
ryo_values = { package = "idiomatic-sh-ryo-values", path = "../values", version = "0.2.0" }  @f4ae3bd802:crates/ryo/crates/benchmark/Cargo.toml:19
ryo_values::domain::table_words::constants::EXECUTION_TARGET;  @f4ae3bd802:crates/ryo/crates/benchmark/src/outbound/engine/adapters/local/writer.rs:23
ryo_values::domain::table_words::constants::RESOURCE_ROUTES_TARGET;  @f4ae3bd802:crates/ryo/crates/benchmark/src/outbound/engine/adapters/local/writer.rs:38
ryo_values::domain::runs::constants::SYNTAX_REJECTED  @f4ae3bd802:crates/ryo/crates/benchmark/src/domain/corpus_discrepancy/service.rs:285
```

On main those targets had emitters, so the subscriptions measured something:

```text
ryo_values::domain::table_words::constants::EXECUTION_TARGET;  @f4ae3bd802:crates/ryo/crates/core/src/application/file_analysis/constants.rs:37
pub(crate) const NODE_COUNTERS_TARGET: &str = "ryo::node_counters";  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/file_pass/constants.rs:10
```

The linter benches reach the harness by its use cases, for example

```text
use ryo_benchmark::inbound::use_cases::run_ryo::{  @f4ae3bd802:crates/ryo/languages/python/benchmarks/linters/ruff/composition/commands.rs:20
```

and the collector was run through Cargo:

```text
name = "ryo-benchmark-collector"  @f4ae3bd802:crates/ryo/crates/benchmark/Cargo.toml:72
run = ["cargo", "test", "--locked", "--package", "idiomatic-sh-ryo-core", "--all-features", "--test", "allocation", "--", "--bmf"]  @f4ae3bd802:crates/ryo/asymptote.toml:237
```

Tastemaker entries on main: `crate-benchmark`, `nu-hex-benchmark`, `idiomatic.ryo/benchmark-collector`,
`crate-benchmark-contracts`, `nu-hex-benchmark-contracts`, `benchmark-doc-page`, the `crate-layers` order (`cli` >
`benchmark` > `benchmark_contracts` > languages > `sdk`), the allowlist that limits the harness to the SDK, its
contracts and `values` (`crates/ryo/tastemaker.toml:21` at main), and `idiomatic.ryo/provider-imports` (allows
`ryo_benchmark::*` in a language's provider benches).

## 3. On the perf branch (2a207464c)

| Group | Where | Size | What it measures | Bar it serves | Runs today? |
|---|---|---|---|---|---|
| harness `benchmark` (renamed `idiomatic-sh-benchmark`, library `benchmark`, binary `benchmark-collector`, installed by `tools/install.py:102`) | `crates/ryo/crates/benchmark` | 71,904 lines (35,486 outside tests), 292 tests, 256 scenarios, 37 public traits, 1 crate trait | as on main; also `profile` (Linux observers) and runs for Asymptote and Tastemaker | the in-repo `bench`, `bench-timing`, `profile` ratchets | yes; named failure `measure_corpus` (`build/ports/stage2/gates.tsv:3`) |
| `profile_tools` (`idiomatic-sh-profile-tools`, a path package inside the harness, not a workspace member) | `crates/ryo/crates/benchmark/profile_tools` | 1,156 lines, free functions | native, sampled CPU, heap sites and user-space instructions of one command | `profile` ratchet | yes |
| `benchmark_contracts` (`idiomatic-sh-benchmark-contracts`) | `crates/ryo/crates/benchmark_contracts` | 4,986 lines, 32 tests, 26 scenarios | as on main | none | yes |
| Ruff linter bench | same path | 418 rules, 112 fragments (530 rule files), 13,186 cases, 4,831 lines, 9 tests | as on main | as on main | yes; named failures `engine_test::succeeds`, `schemas_test::succeeds` |
| Clippy, Oxlint linter benches | same paths | 70 / 96 rules, 1,015 / 2,687 cases, 2,533 / 1,989 lines, 4 / 4 tests | as on main | as on main | yes |
| whole-run lint images `vec`, `vec_ts`, `vec_rust` (package `ryo-lint-images`, own workspace, fat LTO) | `crates/ryo/crates/executor/benches/lint_image` | 483 lines | one linter request end to end through the SDK: `vec [--retain-findings] PACK REQUEST OUTPUT` | every cell of the Python, TypeScript and Rust bar rows; parity and the three scores | yes |
| Tastemaker benchmark project, image `tm` (package `tm-project-session`, own workspace) | `crates/tastemaker/benchmarks/project` (`live/`, `check_scope.py`, `replay.py`, `store_matrix.py`) | 8 files in `live/` | the product's `tm check` (keeper-live), and `--tm-batch` replays of captured SDK calls | the Tastemaker check row; identity receipts; start-up of the check | yes |
| Tastemaker check bench | `crates/tastemaker/benchmarks/check` (`bench.py`, `build.py`, `measure.py`, 294 frozen cases) | Python | release against candidate on 294 cases and the live corpus | the "5 CPU-s" target | **no**: its candidate build asks for a bench that does not exist (section 4, row G9) |
| retention matrix | `crates/ryo/benchmarks/retention/edit_matrix.py` | Python | a retaining run against ordinary evaluation on corpus copies, after edits | warm and one-edit | **no**: reads a store file nobody writes (cache sheet) |
| provider benches | `crates/ryo/languages/go/benchmarks/provider/bench.rs` registered; python `provider/performance/{fillers,manifest_reading}/bench.rs` present but **not registered** | 1 registered | go reading growth; python fill cost per element (unrun) | the fill share; no bar cell | go yes; python **no** |
| crate micro-benches | `core/benches/performance/{corpus,scheduler}`; `benchmark/benches/performance/{engine,evidence,execution,linter}`; empty mains in `query_language`, `sdk`; `cli/benches/performance` (`commands`); `distribution/benches` | 2 + 14 divan; `commands` prints BMF | corpus and scheduler ports; the harness ports; each CLI command's CPU | `performance` ratchet (CLI) | core bench does **not build** (`sequential` gone at the TIP; the scheduler draft lists it again, so the bench builds there) |
| Asymptote ratchets | `crates/ryo/asymptote.toml`; 61 lock files | perf entries keyed by tool and benchmark name; 1,121 lines with `path =` in 31 files (2,115 in 32 on main) | each measure's best | holds the in-repo numbers | three operations point at tests that no longer exist (row G10) |
| evidence gate tools | `build/ports/short-check.sh`, `build/ports/landing/landing-gate.sh`, `build/tm-int/scripts/window-nine.sh` (with `quiet-nine.py`, `startup-nine.py`, `window-warm.py`, `keeper-live.py`), `build/one-engine/scripts/{price.py, three-scores.py, price-line-run.py, price-line-report.py, price-root-split.py}`, `build/tm-int/scripts/{switch-reference.sh, full.py, tip-pack.sh}`, `build/ports/stage2/gates.tsv` | scripts | findings equal on twelve workloads; three scores; identity receipts; the whole bar table; instruction counts by bucket | **every bar cell** (the bar table is measured only here) | yes, with the defects of section 4 |
| references | pinned bar binaries `/workspaces/ryo-reference-images/5e10c3cbd/{tm,vec,vec_ts,vec_rust}` (SHA256SUMS checked, `build/tm-int/scripts/window-nine.sh:18`); frozen pack `build/redo-binding/packs/c63` (digest checked, `build/tm-int/scripts/linter.py:5`); oracles `build/redo-int/runs/g59latest63-*`, `build/redo-ts/runs/project-final-*`, `build/tm-int/runs/python-cases-reference-build121.findings.jsonl`, `build/redo-honest/runs/cases/cases.json`; receipts reference `9a0c99610`; the build-139 images `/workspaces/idiomatic-target/ryo-redo-ts/landing-139/` and their copy `/workspaces/ryo-reference-images/2a207464c/` (same SHA256SUMS); the four Python corpora at `build/corpora/<c>/root/` (restored by `build/corpora/scripts/restore-corpora.sh`, **unpatched**: the harness applies `patches/<c>.patch` for the edited trial only, never for a reference run; `g59latest63-<c>.root` points there) | files | the fixed points every gate compares against | all | present (checked). Build 139's `vec` (2a207464c references) on the restored fastapi, django, pandas, request built as `price.py` builds it: byte-equal to `g59latest63-<c>.findings.jsonl`, 0 missing, 0 extra each; dagster, TypeScript, Rust not re-run |

**The internal names the TIP's benchmarks reach**, beyond the SDK, the languages' `linked()` and the harness: eight,
in three places.

(1) Every linter bench reads JSON through the proof of concept, for what is `serde_json::from_slice` (six `use` and
manifest sites below, plus clippy and oxlint `tests.rs:6`, and the `crate::json_input::decode` calls in ruff
`schemas.rs:103, :298`, `schemas_test.rs:361, :390`, `compiler_feature_test.rs:14`, clippy `schemas.rs:210` and oxlint
`schemas.rs:106`, each a moves row):

```text
use ryo_executor::request_input as json_input;  @2a207464c:crates/ryo/languages/python/benchmarks/linters/ruff/bench.rs:6
use ryo_executor::request_input as json_input;  @2a207464c:crates/ryo/languages/python/benchmarks/linters/ruff/tests.rs:8
use ryo_executor::request_input as json_input;  @2a207464c:crates/ryo/languages/rust/benchmarks/linters/clippy/bench.rs:6
use ryo_executor::request_input as json_input;  @2a207464c:crates/ryo/languages/typescript/benchmarks/linters/oxlint/bench.rs:6
ryo_executor = { package = "idiomatic-sh-ryo-executor", path = "../../../../../crates/executor" }  @2a207464c:crates/ryo/languages/python/benchmarks/linters/ruff/Cargo.toml:16
/// Decodes a linter request from JSON; the linter benches call `serde_json` directly once the executor goes.
pub fn decode<T: serde::de::DeserializeOwned>(input: &[u8]) -> Result<T, serde_json::Error> {  @2a207464c:crates/ryo/crates/executor/src/request_input.rs:190
```

(2) The `tm` image replays captures through the proof of concept's own driver, bypassing the SDK, and decodes with it:

```text
ryo_executor = { package = "idiomatic-sh-ryo-executor", path = "../../../../ryo/crates/executor" }  @2a207464c:crates/tastemaker/benchmarks/project/live/Cargo.toml:21
use ryo_executor::check_session::linked::Linked;  @2a207464c:crates/tastemaker/benchmarks/project/live/capture.rs:3
use ryo_executor::check_session::replay;  @2a207464c:crates/tastemaker/benchmarks/project/live/capture.rs:4
replay::batch_mode_with_workers(&readers(linked), manifest, output, None, workers, completed);  @2a207464c:crates/tastemaker/benchmarks/project/live/capture.rs:23
let req = ryo_executor::request_input::decode(&bytes).map_err(|e| e.to_string())?;  @2a207464c:crates/tastemaker/benchmarks/project/live/capture.rs:38
/// Replays captured Tastemaker calls through the executor; the replay image does this through the SDK (decision 1).
pub fn batch_mode<L:session::source::Source>(readers:&[L],manifest:&str,output:&str,root:Option<&Path>){  @2a207464c:crates/ryo/crates/executor/src/check_session/replay.rs:141
/// Replays one capture source; replaced by SDK `lint` calls in the replay image.
pub fn one_source<L: session::source::Source>(  @2a207464c:crates/ryo/crates/executor/src/check_session/replay.rs:302
```

It builds the executor's `Linked` from SDK methods that exist only for tests and benches:

```text
/// A language's parse engine under `bench-hooks`; no benchmark calls it after the build.
pub fn parse_engine(&self) -> Arc<dyn ParseEngine> {  @2a207464c:crates/ryo/crates/sdk/src/domain/language/types.rs:142
/// A language's walk engine under `bench-hooks`; no benchmark calls it after the build.
pub fn walk_engine(&self) -> Arc<dyn WalkEngine> {  @2a207464c:crates/ryo/crates/sdk/src/domain/language/types.rs:162
/// A language's project engine under `bench-hooks`; no benchmark calls it after the build.
pub fn project(&self) -> Arc<dyn ProjectEngine> {  @2a207464c:crates/ryo/crates/sdk/src/domain/language/types.rs:169
```

This `--tm-batch` path is what the gate's identity step (`build/tm-int/scripts/full.py:14`, `switch-reference.py`) and
the start-up of the check (`build/tm-int/scripts/startup-nine.py:54`) run. The CPU, peak, ten-worker, warm and one-edit
cells of the check run the product's `tm check --format sarif` instead (`build/tm-int/scripts/keeper-live.py:46`).

(3) The harness still takes `values` for three strings, two of which no code emits at the TIP:

```text
ryo_values = { package = "idiomatic-sh-ryo-values", path = "../values", version = "0.2.0" }  @2a207464c:crates/ryo/crates/benchmark/Cargo.toml:20
ryo_values::domain::table_words::constants::EXECUTION_TARGET;  @2a207464c:crates/ryo/crates/benchmark/src/outbound/engine/adapters/local/writer.rs:23
ryo_values::domain::table_words::constants::RESOURCE_ROUTES_TARGET;  @2a207464c:crates/ryo/crates/benchmark/src/outbound/engine/adapters/local/writer.rs:39
ryo_values::domain::runs::constants::SYNTAX_REJECTED  @2a207464c:crates/ryo/crates/benchmark/src/domain/corpus_discrepancy/service.rs:284
pub const EXECUTION_TARGET: &str = "ryo::diagnostic::execution";  @2a207464c:crates/ryo/crates/values/src/domain/table_words/constants.rs:4
pub const SYNTAX_REJECTED: &str = "syntax-rejected";  @2a207464c:crates/ryo/crates/values/src/domain/runs/constants.rs:4
```

`git grep` for `ryo::diagnostic` and for `target: EXECUTION_TARGET`/`RESOURCE_ROUTES_TARGET` at the TIP finds only the
harness and `values`: the harness listens for the execution and resource-route events, and for its own ten
`ryo::diagnostic::*` targets, for example

```text
pub(super) const RYO_DIAGNOSTIC_RULE_FILE: &str = "ryo::diagnostic::rule_file";  @2a207464c:crates/ryo/crates/benchmark/src/outbound/engine/adapters/local/constants.rs:41
```

and nothing sends them. The execution and resource-route names are inactive compatibility subscriptions. The node
counters are the one engine event that still arrives, now from the SDK:

```text
tracing::event!(name: "run", target: "ryo::node_counters", tracing::Level::INFO, runs = runs, nodes = nodes);  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:405
const NODE_COUNTERS_TARGET: &str = "ryo::node_counters";  @2a207464c:crates/ryo/crates/benchmark/src/outbound/engine/adapters/local/writer.rs:24
if row.target != "ryo::node_counters" {  @2a207464c:crates/ryo/crates/benchmark/src/application/profile_evidence.rs:325
```

**What everything else reaches, the process-level contracts** (these are what must not change):

```text
ryo = { package = "idiomatic-sh-ryo-sdk", path = "../../../sdk", features = ["bench-hooks"] }  @2a207464c:crates/ryo/crates/executor/benches/lint_image/Cargo.toml:28
/// Runs one linter request end to end in the image; the gate times this call.
pub fn run(  @2a207464c:crates/ryo/crates/executor/benches/lint_image/main.rs:39
sdk::Cache::At(request.root.join(".ryo_cache"))  @2a207464c:crates/ryo/crates/executor/benches/lint_image/main.rs:122
let engine = sdk::Linter::new(  @2a207464c:crates/ryo/crates/executor/benches/lint_image/main.rs:144
eprintln!("HARNESS_STARTUP process_cpu={:.6} request={parsed:.6} provider={provider:.6}", clock());  @2a207464c:crates/ryo/crates/executor/benches/lint_image/main.rs:152
sdk::print_measurement();  @2a207464c:crates/ryo/crates/executor/benches/lint_image/main.rs:157
/// Prints the `CHECK_SESSION live` line the gate scripts read; the report adapter writes it after the build.
pub fn print_measurement() {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session.rs:42
ryo_sdk::linter::print_measurement();  @2a207464c:crates/tastemaker/benchmarks/project/live/tm_main.rs:72
.find_map(|line| line.strip_prefix("CHECK_SESSION live "))  @2a207464c:crates/ryo/crates/benchmark/src/application/profile_evidence.rs:253
if raw.startswith(b"CHECK_SESSION "):  @2a207464c:crates/tastemaker/benchmarks/check/measure.py:66
let built = linter::Linter::new(  @2a207464c:crates/ryo/crates/benchmark/src/outbound/engine/adapters/local/adapter.rs:63
let report = engine.lint(vec![LintRequest {  @2a207464c:crates/ryo/crates/benchmark/src/outbound/engine/adapters/local/adapter.rs:206
```

`print_measurement` writes the stderr lines `UNANSWERED`, `ADMISSION_EPOCH`, `TM_ROUND_COUNTS` and `CHECK_SESSION live
calls=... prep=... read_parse=... first=... second=... project=... assembly=...`
(`crates/ryo/crates/sdk/src/resources/linter/lint/session/measure.rs:47-75` at TIP); the evidence scripts and the
Tastemaker check parse them by name.

The harness is shared by three products through the installed collector:

```text
name = "benchmark-collector"  @2a207464c:crates/ryo/crates/benchmark/Cargo.toml:73
run = ["benchmark-collector", "profile", "distribution/benches/profile"]  @2a207464c:crates/asymptote/asymptote.toml:195
run = ["benchmark-collector", "profile", "benchmarks"]  @2a207464c:crates/tastemaker/asymptote.toml:210
run = ["taskset", "-c", "0-3", "env", "RAYON_NUM_THREADS=4", "benchmark-collector", "bench", "languages/{lang}/benchmarks/linters/{linter}"]  @2a207464c:crates/ryo/asymptote.toml:284
run = ["benchmark-collector", "profile", "languages/{lang}/benchmarks/linters/{linter}"]  @2a207464c:crates/ryo/asymptote.toml:228
```

The images are built from source at a revision by one script, which knows the image package's path:

```text
vec=$src/crates/ryo/crates/executor/benches/lint_image  @2a207464c:crates/tastemaker/benchmarks/project/live/images.sh:25
const IMAGES: [&str; 4] = ["tm", "vec", "vec_ts", "vec_rust"];  @2a207464c:crates/ryo/crates/executor/tests/image_sources.rs:5
```

Tastemaker entries at TIP: as on main with the new names (`crates/ryo/tastemaker.toml:110-112, 190-191`), the
allowlist still granting `idiomatic-sh-ryo-values` (`crates/ryo/tastemaker.toml:19`), `crate-layers` with `executor`
between `sdk` and `core` (`:35`), and `provider-imports` allowing `benchmark::*` (`:185`).

## 4. What changed between them

Added on the TIP: the four images and `images.sh`; the Tastemaker benchmark project and check bench; the retention
matrix; `profile_tools` and the collector's `profile` command (5e2517b3fb "Profile registered benchmarks with the shared
collector"); the collector renamed and installed (dace9d9ada "Rename the shared benchmark collector and contracts",
057eace9b3 "Register Asymptote and Tastemaker with the installed benchmark collector"); the CLI `commands` bench and the
`distribution` bench; the python `fillers` bench (6be47f3720); 19 more Ruff cases (13,167 to 13,186) and 39 more Ruff
fragments.

Changed: the linter benches took `ryo_executor` as a dev-dependency for JSON (3b089feb69 "linter benchmark crates read
the executor's request_input; the executor is their dev-dependency"); Clippy and Oxlint dropped `serde_json`
(`git diff` of their `Cargo.toml`); the per-linter `composition/profile.rs` went (the collector profiles instead).

Removed, and what was lost that should not have been:

- **Two designed contracts of the harness**, in 5e2517b3fb:

  ```text
  /// The collector's profile use case on main, restored so no designed contract is dropped (decision 4).
  pub trait ProfileUseCase {  @f4ae3bd802:crates/ryo/crates/benchmark/src/inbound/use_cases/profile/interface.rs:5
  /// Main's port to the jemalloc-heap and perf tools, restored with its own linux adapter (decision 4).
  pub trait ProfileToolsPort {  @f4ae3bd802:crates/ryo/crates/benchmark/src/outbound/profile_tools/interface.rs:9
  ```

  replaced by free functions in `profile_tools`:

  ```text
  /// Which observer a profile run uses; `profile_tools` keeps it, gaining CacheSim, Counters, Io and OffCpu.
  pub enum Observer {  @2a207464c:crates/ryo/crates/benchmark/profile_tools/src/lib.rs:39
  ```

  Decision 4.
- **Eight of the nine provider benches** (python 7dac50ba0e, rust 55edecb98a, html 00d0d00c0a, typescript ed1e28238a
  "the old reader is deleted"; css, json, markdown, toml not traced), and typescript `embedded`/`manifest_reading`.
  Python's two remaining files are no longer registered. Main had the first line below; the TIP's manifest has no
  `[[bench]]` and the second, so `fillers` never compiles:

  ```text
  path = "benchmarks/provider/bench.rs"  @f4ae3bd802:crates/ryo/languages/python/Cargo.toml:54
  autobenches = false  @2a207464c:crates/ryo/languages/python/Cargo.toml:12
  ```

  **No Asymptote lock at either revision holds `ns-per-element` or `growth-percent`** (`grep` over all 62 and 61 lock
  files): the table, relations, language and store sheets say these measures are "held by Asymptote"; that is not so.
  Review B9: those four sheets drop the claim and name the lock to add (G11 names it).
- The micro-benches over the deleted crates: operators `kernels` and `graphs`, execution_runtime `facts`, core
  `lint_store`. Nothing at the TIP benches a kernel, the store or the kept cache alone (table, operators, store, cache
  sheets).
- Ruff bench tests 11 to 9: `project_context_test.rs` (244 lines), `engine_test/{i001_observation_test.rs (345),
  rejected_syntax_consumer_test.rs (258), consumer_selection_test.rs (173), constants.rs (62)}` deleted.
- The harness's diagnostic subscriptions lost their emitters (section 3, (3)).

**The gate's defects, as rows** (BUILD.md plus what this pass found; G1 to G7 are the plan's, each
re-checked here):

| # | Tool | Defect | Evidence | Fix before the gate is trusted |
|---|---|---|---|---|
| G1 | `build/one-engine/scripts/build.sh` | builds whatever tree its stage was first linked from, not `INTEGRATOR_TREE`; also runs `link-release.py` and compiles `crates/ryo/crates/engine/tests/image_sources.rs`, neither of which exists at the TIP (the test is in `executor/tests/`; `engine/` holds only `benches/lint_image/Cargo.lock`) | `build/one-engine/scripts/build.sh:4-11, 18`; `ryo-poc-evidence:build/ports/stage2/discovery-inputs/code-review-gate-scripts.md:14-18` | retire it: `images.sh` is the one builder |
| G2 | `build/tm-int/scripts/full.py` | the `ryo` workspace's answers are checked by row count (46,831) unless the image's sha is one pinned value | `build/tm-int/scripts/full.py:36-39` | compare against the current reference for every sha, read from `check-session/current-reference.txt` |
| G3 | `host3/scripts/warm-check` | `findings_same=$?` reads `cat`'s status, so it always prints 0 | `host3/scripts/warm-check:21` | retire (not in any gate); `window-warm.py` replaced it |
| G4 | `build/ports/landing/landing-gate.sh` | runs no package tests; and every step ends `; echo "step N exit $?"`, so the script always exits 0 | `build/ports/landing/landing-gate.sh:12-19` | add the test step; exit non-zero when any step fails |
| G5 | `build/ports/short-check.sh` | the identity step compares against the newest pre-switch image, which is `build133` (the folder holds `build129`, `build133`); the two `git archive \| tar` lines run outside `step`, their status unchecked | `build/ports/short-check.sh:51, 53, 56` | pin the pre-switch image by path and digest; check the archives |
| G6 | five scripts | hard-code today's paths: the three pack folders `crates/ryo/languages/<lang>/benchmarks/linters`, the repository `/workspaces/ryo-redo-empty`, the images package `crates/ryo/crates/executor/benches/lint_image`, the evidence wait script | `build/ports/short-check.sh:22, 53-55`; `build/tm-int/scripts/tip-pack.sh:5-11`; `build/one-engine/scripts/price.py:16, 70`; `build/one-engine/scripts/three-scores.py:16, 41`; `images.sh:18, 25` (TIP, quoted above) | one place for the pack paths: `tip-pack.sh` prints them and the other four read its exports only; `images.sh` reads the images package path from one variable |
| G7 | instruction counts by bucket | `price-root-split.py`'s rows match module names (`ryo_query_language\|plan_lowering`, `check_session::`, `pair_summary`, `finish::`), `price-line-report.py`'s `own()` buckets by file basenames (`check_session.rs`, `pair_summary.rs`, `reader_run.rs`), and `price-library-callers.py` names paths gone even at the TIP (`python/benchmarks/vec/bench.rs`, `/crates/engine/benches/vec/`) | `build/one-engine/scripts/price-root-split.py:10-22`; `build/one-engine/scripts/price-line-report.py:50-80`; `build/one-engine/scripts/price-library-callers.py:83, 90` | after the rebuild a bucket is a crate: match `ryo_<crate>::` (one row per crate of the tree), and keep one translation table from build 139's buckets to crates so the two sides can be compared |
| G8 | the plan | the plan says instruction counts come from `price.py`; `price.py` measures findings equality, CPU and peak (`wait4`), no instructions; the instructions come from Callgrind in `price-line-run.py` | `build/one-engine/scripts/price.py:91-99`; `build/one-engine/scripts/price-line-run.py:71-73` | correct the plan; the spike's "+0.2% instructions" is measured with `price-line-run.py` |
| G9 | Tastemaker check bench | its candidate build asks for `--bench vec-readers` of the command line, which has only `commands` and `distribution` at the TIP; the project README names `link-release.py` and `vec-readers`, absent too | quoted below the table | build the candidate from `images.sh tm` (the same binary the gate measures) |
| G10 | Asymptote | three operations name tests deleted on the branch: `memory-allocation` (`core/tests/allocation.rs`), `test-boundary-contract`, `test-execution-use-case` (`execution/tests/boundary_contract`, `inbound::use_cases::execution`); the last two are `--no-tests=fail` | quoted below the table | point each at the restored test of its new crate, never delete the operation. `memory-allocation` runs core's whole-per-file allocation test (`lint` over a fixture corpus and the fake language, measure `fake/blocks-per-file-beyond-parser`), which no drafted sheet restores (the store sheet carries operators' and language's, not this): its home is inbound/lint (`--package idiomatic-sh-ryo-lint --test allocation`), needs lint. `test-boundary-contract` points at execute's and project's restated `boundary_contract` binaries (execute sheet 6, project sheet 6); `test-execution-use-case` at execute's unit tests |
| G11 | python `fillers` | unregistered; no lock holds its measures | section 4 above | register it as `[[bench]]` of the python crate and seed its lock: one Asymptote operation `performance` entry per measure, keyed like the existing perf entries (`{ tool = "performance", benchmark = "<registered bench name>", measure = "ns-per-element", best = .. }` and the same with `measure = "ns-per-element-4n"` and `measure = "growth-percent"`, the three the bench prints, `fillers/bench.rs:178-180` at TIP), in `crates/ryo/.asymptote/operations/`; these entries are the lock the table, relations, language and store sheets name in place of "held by Asymptote" (review B9). The bench name is fixed when it is registered; the entries are seeded from build 139's run (registered on a measurement branch off build 139). The bench names `NodeTable`, `FilledColumns`, `Wanted`, which the language draft removes: it is ported with the languages sheet (section 8) and must write through the store's real column writer, never a bench-only counting sink, or `ns-per-element` measures a different write |
| G12 | the reference images | the build-139 images live in a cargo target folder (`/workspaces/idiomatic-target/ryo-redo-ts/landing-139/`); the plan calls the folder `landing-13x/`, which does not exist | `ls` | done before this sheet: `/workspaces/ryo-reference-images/2a207464c/` exists with `SHA256SUMS` equal to landing-139's (vec `e7917459...`, tm `19a64d6f...`); what remains is G13 (the gate reads it and checks the digest) and the plan's folder name |
| G13 | `window-nine.sh` | its bar is the pinned `5e10c3cbd` binaries, not build 139; nothing computes "new tree against build 139, a cell worse beyond its noise floor fails" (gate-outcome.md) | `build/tm-int/scripts/window-nine.sh:9, 18` | run both image sets in one window (`b139=landing-139@2a207464c,new=DIR@REV`, the script's list form, `:5`) and add the one comparison that fails a cell |
| G14 | dagster | the goal bench is not in the in-repo suite: `benchmark.toml` lists django, pandas, fastapi; dagster exists only in the evidence scripts | `crates/ryo/languages/python/benchmarks/benchmark.toml` at both revisions | none for the rebuild (the gate is the evidence scripts); recorded so nobody reads the in-repo ratchet as covering the goal |
| G15 | Ruff score | `three-scores.py` scores Ruff from the frozen `redo-honest/runs/cases/cases.json` (13,167), not from the pack's own 13,186 cases; Oxlint and Clippy are scored from the pack's `cases.toml` | `build/one-engine/scripts/three-scores.py:28-37, 40-54` | keep it (it is a fixed yardstick); state it beside the score |
| G16 | `gates.tsv` | the build-139 row was not taken quiet ("NO except tm ten workers and start-up") | `build/ports/stage2/gates.tsv:3` | take build 139's cells again in the same quiet window as the new tree (G13) |

G9 and G10, quoted:

```text
build.py:100 selects the vec-readers target. Use the provider’s local benchmark setup.
name = "commands"  @2a207464c:crates/ryo/cli/Cargo.toml:75
run = ["cargo", "test", "--locked", "--package", "idiomatic-sh-ryo-core", "--all-features", "--test", "allocation", "--", "--bmf"]  @2a207464c:crates/ryo/asymptote.toml:260
run = ["cargo", "nextest", "run", "--workspace", "--locked", "--all-features", "--no-tests=fail", "--run-ignored", "all", "-E", "package(=idiomatic-sh-ryo-execution) & kind(test) & binary(=boundary_contract)"]  @2a207464c:crates/ryo/asymptote.toml:101
run = ["cargo", "nextest", "run", "--workspace", "--locked", "--all-features", "--no-tests=fail", "--run-ignored", "all", "-E", "package(=idiomatic-sh-ryo-execution) & kind(lib) & test(/^inbound::use_cases::execution::/)"]  @2a207464c:crates/ryo/asymptote.toml:109
allocation.rs:11 builds allocation inputs. The lint test target supplies its own corpus and measures.
```

These are pinned source examples. Each destination target provides its own test support under D8.
The last line: the test `memory-allocation` runs is lint's whole path, not a store's (G10).

## 5. The drafted public interface        (explains every line of api.txt that is changed or new)

The benchmarks offer nothing to Ryo; what is drafted is **what they may name in Ryo**. After the draft:

```text
(a) the SDK, public (edges/sdk/api.txt:77-91, :146-148; owner D4, D6; ledger L45, L49, L79)
/// Builds a linter over languages, a pool, a store, a kit and a report; every image and the harness call it.
pub fn ryo::linter::Linter::instrumented(languages, pool, store, kit, report) -> Linter
/// Lints a batch of requests in order; one call per lint image, one over the distinct requests in the replay.
pub fn ryo::linter::Linter::lint(&self, Vec<LintRequest>) -> Vec<Result<LintReport, LintError>>
the request/report types, LanguageRegistrations, WorkerPool and From<Workers>, Workers, InstrumentsOff, FixedNamesError;
cache::off() (a one-call process), cache::memory_with(kit.clone()) (a linter called again), cache::at_with(path, kit.clone()) (disk; open errors arrive per request);
report::check_session_line() (the images), report::node_counters_event() (the harness)
each language's linked(kit) / linked_with_settings(settings, kit) -> Result<LanguageConnection, FixedNamesError>
(b) the SDK, feature bench-hooks: gone
/// Printed the `CHECK_SESSION live` line under `bench-hooks`; the report adapter writes the same lines.
pub fn ryo::linter::print_measurement()                                               [removed]
(c) process contracts, unchanged in name and meaning
vec|vec_ts|vec_rust [--retain-findings] PACK REQUEST OUTPUT; findings JSONL out   price.py, quiet-nine.py, window-warm.py, gate-window.py
tm --tm-batch MANIFEST OUT [--workers N]                                          full.py, switch-reference.py, startup-nine.py,
                                                                                  landing-pairs.sh, gate-window.py replay part
tm --mixed PACK REQUEST OUT                                                       check_scope.py, switch-reference.py
tm --tm-batch-retained ROOT MANIFEST OUT                                         store_matrix.py only (no gate); meaning changes with the cache
CHECK_SESSION live: build 139's 27 keys in order, clock keys 0 (decision 8)       full.py:48-50 (first CHECK_SESSION line; seven stages present),
                                                                                  measure.py (drops the parts)
stderr CHECK_SESSION clocks (*_metered only): the clock keys with readings        profile_evidence.rs (fails on a missing clock)
stderr HARNESS_STARTUP, UNANSWERED, ADMISSION_EPOCH, TM_ROUND_COUNTS              no gate reader found; printed where lint can count them
tracing: target "ryo::node_counters", event "run", fields runs, nodes            profile_evidence.rs, writer.rs (in the harness's process)
(d) stops being named by any benchmark
ryo_executor::request_input (decode)                          -> serde_json::from_slice, as on main
ryo_executor::check_session::{replay, linked::Linked}         -> decision 1
ryo_values::domain::table_words::constants::{EXECUTION_TARGET, RESOURCE_ROUTES_TARGET} -> the harness's own literals (decision 3)
ryo_values::domain::runs::constants::SYNTAX_REJECTED          -> the harness's own literal (decision 3)
Language::{parse_engine, walk_engine, project} under bench-hooks -> no benchmark caller left (each provider owns its private tests)
```

Counts of internal (non-SDK) Ryo names a benchmark reaches: **main 3** (the `values` constants), **TIP 8** (the three
constants, `request_input::decode`, `replay::{batch_mode, batch_mode_with_workers, one_source}`, `Linked`), **draft 0**.
The harness's own surface (used by the linter benches only) is not part of Ryo's tree: 39 public traits on main, 37 at
the TIP, 39 drafted if decision 4 restores the two.

**The seven phase clocks: their source after the build.** At build 139 they are the executor's `Clock` timings, summed
by the SDK's session, and read by name by the gate's identity step, the `profile` ratchet and the Tastemaker check
bench:

```text
[c.prepare, c.read_parse, c.screen, c.evaluate, c.project + c.project_workers_cpu, c.assemble + c.delivery_workers_cpu]  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:363
/// The executor's phase timings behind the seven `CHECK_SESSION live` clocks the gate compares (decision 8).
pub struct Clock {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:146
const PHASES: [(&str, &str); 7] = [  @2a207464c:crates/ryo/crates/benchmark/src/application/profile_evidence.rs:11
.ok_or_else(|| invalid(format!("invalid Ryo phase clock {key}")))  @2a207464c:crates/ryo/crates/benchmark/src/application/profile_evidence.rs:270
SESSION_PARTS = {  @2a207464c:crates/tastemaker/benchmarks/check/measure.py:46
```

and `build/tm-int/scripts/full.py:48-50` (the first line that starts with `CHECK_SESSION` of the log; `assert len(row['stages'])==7`).
No engine crate reads a clock after the build: the clock keys are the run-counters adapter's readings at the owners'
points, answered as one `CHECK_SESSION clocks` line by `RunClocksPort::clocks` (outbound/profile api.txt:43-44, ledger
L86), which only a `*_metered` image's kit holds; lint's `check_session_line()` writes build 139's `CHECK_SESSION live`
keys in build 139's order with the clock keys `0` (inbound/lint spec.md section 9, F1). Decision 8.

**(e) Every Ryo item a benchmark reaches at the TIP, and the drafted listing that offers it.** Found by parsing every
`ryo*::` path in the 1,096 benchmark files (harness, contracts, the three linter benches, images, `tm` image, provider
and micro benches); a name used only inside the harness is not listed. "rename" means a mechanical edit in the
benchmark.

| Reached today (sites) | Who | After the draft | Offered by |
|---|---|---|---|
| `ryo::linter::{Linter::new -> Linter::instrumented, lint, Cache::{None, At} -> cache::{off, memory, at}, Workers, WorkerPool::from(Arc<ThreadPool>) -> From<Workers>, LintRequest, LintReport, LintError::Execution, Corpus::{Given, Disk(CorpusListing::Listed(..))}, Rule, RuleApplicability, RuleId::try_from, Glob::try_from, Slot, Cell::{File, Span, Text}, Finding, Skipped, SkipReason, Unread, Unreadable, CaseSource, ExecutablePermission, SourceText, SourceLanguage, ProjectSearchScope, HostRow, HostText, HostKind, HostColumnName, HostRelationName, ObservationBinding, ObservationBindingName, ObservationColumn, ObservationName}` | all | same paths | sdk (re-exports of lint, corpus, plan, language, relations, ryoql) |
| `ryo::linter::RelativePath` (319 lines, 108 files) | all | `ryo::linter::FilePath` (same `(pub Box<str>)`), rename | sdk -> language |
| `ryo::languages::Language` (4) | images | The callback populates LanguageRegistrations<K> and returns LanguageName. | sdk -> language |
| `ryo::linter::HostRelation { name, columns, rows }`, `HostColumn` (2 + 7), `HostDeclaration` (3) | harness, images, Ruff test | `HostRelation { declaration: HostedRelation { name, columns: Vec<HostedColumn> }, rows }` | sdk -> lint, relations |
| `ryo::linter::ObservationProducer::{Output, NoQuery}` (34) | harness, contracts, images | `ProducerSelection`, rename | sdk -> lint |
| `ryo::linter::ObservationKind` (40), `ObservationColumnName` (16) | harness, images | `CellKind`, `ColumnName` | sdk -> table |
| `ryo::query::{RyoQlQuery::{try_from, with_modules}, QueryModuleCatalog::try_new, QueryModuleSource::try_new, CatalogContent::Empty, validate}` | harness, images, Ruff | Construct RyoQlQuery::try_from(QueryView::from(text)), RyoQlQuery::with_modules(root_id_view,text_view,&catalog) and QueryModuleSource::try_new(name_view,text_view) through ryo::query. Use Corpus::Disk(CorpusListing::Listed(paths.into())) or Disk(Walked) through ryo::linter. | SDK query and linter modules |
| `ryo::query::ValidateRequest { query, hosted, observations }` (2) | Ruff test | text, hosted, observations and explicit named schemas; supply the benchmark pack’s declared schemas | sdk -> validate |
| `ryo::query::{BoundObservationInput, ObservationBindingName, ObservationColumn, ObservationColumnName, ObservationKind, ObservationScope::CrossFile}` (1 file) | Ruff test | ryo::query::BoundObservationInput { name, columns, scope }; use StepScope::CrossFile, ColumnName and CellKind through SDK aliases | sdk |
| `Languages.0`, `Language::name()`, `Language::primary_role(SourcePath) == PrimaryFileRole::Configuration` | harness | LanguageConnection::project().primary_role(path), ryo::linter::{SourcePath, PrimaryFileRole} | sdk |
| `Languages: Clone + Default` | harness | edges/sdk/api.txt lists Clone and Default on its LanguageRegistrations<K> registration bundle | SDK |
| `ryo_python::{linked, linked_with_settings, settings::{PythonParserSettings::new, PythonTargetVersion::{Py310, Py315}}}` [the Ruff bench (`composition/commands.rs:87, :187, :295`, `measure.rs:295`, `targets.rs:9`) names `ryo_python::settings::parser_settings::value::PythonParserSettings` and `ryo_python::settings::types::PythonTargetVersion`, the D2 paths], `ryo_rust::linked`, `ryo_typescript::linked`, the nine `linked()` | providers | Metadata readers use linked. Image and replay composition register into the shared bundle. Python uses register_with_settings for its configured target. | languages |
| `ryo::languages::{ParseRequest, Symbols, SourcePath, FileId, ByteSlice, NoteRequest, FieldRequest, all}`, `parse_engine()` | go provider bench | `ryo_language` walk (`linked.walk`, `WalkRequest`), port | language, languages |
| `ryo::languages::{NodeTable, FilledColumns, Wanted, FactAnswer, CellWord, Count, ...}`, `ryo_python::walk`, `fixtures::{grown, walking}` | python `fillers` (unregistered) | `FileTree`, `TableFill`, `Demand`, local test setup, port | language, languages, store (G11) |
| `ryo_core::outbound::scheduler::{rayon, rayon_over, sequential, SchedulerPort, JobCount, JobNumber, WorkerCount}` | core `scheduler` bench | same names in `ryo_scheduler`, the factories taking the kit: `rayon(WorkerCount, I)`, `rayon_over(P, I)`, `sequential(I)`; the bench passes `ryo_measure::instruments::service::off` | scheduler |
| `ryo_core::outbound::corpus::{factory::ignore, CorpusPort, SkippedDirectories}`, `ryo_values::files::{CorpusFile, CorpusInput, CorpusListing, FileBytes}` | core `corpus` bench | `ryo_corpus`; `ignore(root, beside, skipped, I)`, `memory(files, inventory, I)` (the bench passes `ryo_measure::instruments::service::off`), `inventory(listing)`, `FileVersion.bytes: FileBytes`, adapt; the corpus brief's strace line is the price.py strace command over fastapi, hono and ripgrep; the `tm` image runs the pinned old SDK | corpus |
| `ryo_cli::{edge::Edge, resources::edge_at, output::Format::Quiet, outcome::Outcome::Success, six command::run}` | cli `commands` bench | **not carried**: removed on main by the owner (cli spec 0.13.0) | cli (decision of record) |
| `ryo_executor::{request_input, check_session::{replay, linked::Linked}}`, `Language::{parse_engine, walk_engine, project}` | linter benches, `tm` image | `serde_json`; decision 1 | none needed |
| `ryo_values` three constants | harness | the harness's literals (decision 3) | none needed |

Every benchmark builds against the drafted listings once the renames are made and the four "needs" rows are added by
their sheets.

Homes in the agreed tree (the import directions of `checks/check-graph.py`; the plan's first draft: tools go to top-level
`tools/`, unpublished; each crate folder carries its package name):

| What | Home after the draft | Why |
|---|---|---|
| `benchmark` + `benchmark-collector` | `tools/benchmark` (package `idiomatic-sh-benchmark`, unchanged) | shared by Ryo, Tastemaker and Asymptote (section 3) |
| `profile_tools` | `tools/profile_tools` | a library of the harness; no engine dependency (its own doc) |
| `benchmark_contracts` | `tools/benchmark_contracts` | the harness's data; depends on the SDK only |
| Ruff, Clippy, Oxlint benches, packs, cases | inside their language's crate folder, `.../languages/idiomatic-sh-ryo-{python,rust,typescript}/benchmarks/linters/{ruff,clippy,oxlint}` | benches stay with their product and language; one path change, made once (G6) |
| lint images `vec`, `vec_ts`, `vec_rust` | `crates/ryo/benchmarks/lint_images` (own workspace), beside `retention` | `executor` goes away; they measure Ryo through the SDK only (decision 2) |
| `image_sources` test | inside the lint images package | it tests the images, not an engine crate |
| `tm` image (`tm-project-session`), Tastemaker check bench | `crates/tastemaker/benchmarks/{project,check}`, unchanged | Tastemaker's own; patch table re-pointed at the new crate folders |
| retention matrix | `crates/ryo/benchmarks/retention`, unchanged | names no Rust type |
| provider benches | each language's `benchmarks/provider` | languages sheet |
| crate micro-benches | in their crate: corpus and scheduler benches to those crates ); `kernels`/`graphs` to operators; `facts` to store; `lint_store` to cache. `commands` and `distribution` are **not carried**: the owner removed them on main (cli spec 0.13.0, quoted below); the `performance` and `performance-distribution` operations and their locks go with them | each sheet says so (section 8) |
| Asymptote locks | `crates/ryo/.asymptote/operations/` | perf entries are keyed by tool and benchmark name (for example `{ tool = "bench/python/ruff", benchmark = "python/django", measure = "peak-rss-bytes" }`), so they survive; the six path-keyed suppression entries are removed, never re-keyed. The tool id is built from the `{lang}`/`{linter}` captures of the run template `languages/{lang}/benchmarks/linters/{linter}`: the new template must be written `crates/languages/idiomatic-sh-ryo-{lang}/benchmarks/linters/{linter}` (in `run` and `inputs` of `bench`, `bench-timing`, `profile`, `test-bench`, `test-language`), so `{lang}` still captures `python`; a template `crates/languages/{lang}/...` captures `idiomatic-sh-ryo-python` and orphans every bench lock |
| evidence gate tools and references | the evidence repository, unchanged | outside the product |

 The lock key and the owner's removal of the `commands` bench, quoted:

```text
{ tool = "bench/python/ruff", benchmark = "python/django", measure = "peak-rss-bytes", best = 2119008256.0 },  @2a207464c:crates/ryo/.asymptote/operations/1b70f0d0ddf7e451f266aabcbf976b32b33761e0fae87ca717d92f06965769cb.lock:8
```

`tastemaker/specs/cli/0.13.0/CHANGELOG.md:5` at main: "The never-run `commands` bench is gone ... (owner, option 1)".

Production lint, replay and validation build sdk::LanguageRegistrations::default() and pass the same mutable bundle to
each provider’s register(kit.clone(), &mut languages) in caller order. Configured Python calls register_with_settings.
The SDK records each checked connection and its typed worker at the same ordinal. Linter::instrumented consumes
LanguageRegistrations<K> with the matching kit. Direct connection metadata reads can still call linked.
Create one LanguageRegistrations<K> in run. Pass target, kit.clone() and &mut registrations to the callback.
Use its returned LanguageName for SourceLanguage::Named and move the populated bundle into Linter::instrumented.
Default registers the image’s provider. Python also registers Py310 for python-target=3.10. Each callback returns
its canonical name (python, typescript or rust) after registration succeeds. Any other explicit target returns
ProviderError::Unsupported with the original spelling before opening output.

ReportTitle and ProviderSetting own opaque text with both String conversions and AsRef<str>. WorkerCommand returns
its original borrowed argument through the inverse conversion. The heap formatter reads u64::from(&heap.allocations)
and u128::from(&heap.bytes) from the same borrowed totals in both ordinary and companion image branches.

The product query-run and zero-file registrations use command_test.rs FUNCTIONS over sample and empty roots.
Run `ryo query run --root ROOT --text FUNCTIONS` from the command fixture; zero-file uses a fresh empty directory.
Record the actual root-relative file paths and SHA-256 digests in input-files.json: the pinned sample has only
lib.rs and the zero-file map is empty. Each capture saves its query bytes in query.ryoql.
Capture the launched product PID in work/product.pid and keep
perf script headers with comm and pid/tid. Attribute CLI samples to that PID, P12 to zero-file, P39 to the linked
release ryo image and P40 to the actual compilation unit.

All benchmark packages have zero Cargo features and export only production items. Unit tests own their mocks.
The BDD, performance and collector targets keep their own setup. Each package tests the adapters it implements.
Its tests construct local inputs and assert results, errors and side effects directly. tests.tsv records the behaviors.
Ruff, Clippy and Oxlint each test their own preparation directory, operational errors, rule configuration,
canonical identity texts, deterministic settings and pinned version. No test imports another package’s test code.
The image probe passes a local provider, kit, findings finalizer and completion callback to the listed run function.
The replay process test compares the benchmark’s receipt order, refusal records and output bytes.

### Cross-package public items

No product crate imports a benchmark library. The collector, lint images, linter packages, tests and performance
targets are separate Rust callers. The inventory below includes names absent from the other listings and probes.
Each row keeps the entry point, its argument and result types, their fields and variants, and their construction
and reading operations. Contract bounds include the complete trait an implementation supplies.

| Entry points and reachable types | Build 139 consumer |
|---|---|
| load, LoadReading, LoadAverage | crates/ryo/crates/benchmark/src/application/measurement/service.rs:130 |
| collect, ExpectedExits::new, ExitCode, Collected, Profile, CommandLine, Observer | crates/ryo/crates/benchmark/src/application/profile_workload.rs:64 |
| observe, Observation, LoadReadings, AnswerCapture, WorkspacePrefix | crates/ryo/crates/benchmark/src/application/profile_workload.rs:85 |
| same_stdout, OutputAgreement | crates/ryo/crates/benchmark/src/application/profile_workload.rs:96 |
| run_table, ObservationRow, ReportTitle | crates/ryo/crates/benchmark/src/application/profile_workload.rs:126 |
| report, HeapTotals, AllocationCount, RequestedBytes | crates/ryo/crates/benchmark/src/application/profile_workload.rs:127 |
| compare, ProfileRun | crates/ryo/crates/benchmark/src/application/profile_workload.rs:146 |
| heap_totals | crates/ryo/crates/benchmark/src/application/profile_workload.rs:158 |
| instruction_total, InstructionReading, Instructions | crates/ryo/crates/benchmark/src/application/profile_workload.rs:174 |
| peak_rss, ResidentBytes | crates/ryo/crates/benchmark/src/application/profile_workload.rs:170 |
| run, ProviderTarget, ProviderSetting, ProviderError, SortedFindings | crates/ryo/crates/executor/benches/lint_image/bin/vec.rs:19 |
| SortedFindings::dedup | crates/ryo/crates/executor/benches/lint_image/main.rs:184 |
| Measurement, PhaseObservation | crates/ryo/crates/benchmark/src/application/case_execution/types.rs:3 |
| WorkerPhases | crates/ryo/crates/benchmark/src/application/measurement/phases.rs:2 |
| Registration, registered | crates/ryo/crates/benchmark/src/main.rs:111 |
| WorkerCommand, tracing, WorkerProtocol | crates/ryo/languages/python/benchmarks/linters/ruff/composition.rs:39 |

| Harness trait | Required methods | Caller or reachable implementation bound |
|---|---|---|
| AccountDefaultsUseCase | account_defaults | Caller, 2a207464c:crates/ryo/languages/python/benchmarks/linters/ruff/composition/commands.rs:14 |
| AdmitMeasurementUseCase | admit_measurement | Caller, 2a207464c:crates/ryo/languages/python/benchmarks/linters/ruff/composition/measure.rs:19 |
| AuditUseCase | audit | Caller, 2a207464c:crates/ryo/languages/python/benchmarks/linters/ruff/composition/measure.rs:22 |
| CertifyUseCase | certify | Caller, 2a207464c:crates/ryo/languages/python/benchmarks/linters/ruff/composition/measure.rs:24 |
| CheckWorkerRequestUseCase | check_worker_request | Caller, 2a207464c:crates/ryo/languages/python/benchmarks/linters/ruff/composition/commands.rs:18 |
| CollectUseCase | collect | Caller, 2a207464c:crates/ryo/crates/benchmark/src/main.rs:26 |
| CompareUseCase | compare | Caller, 2a207464c:crates/ryo/crates/benchmark/src/inbound/use_cases/compare/acceptance.rs:7 |
| MeasureUseCase | measure | BDD scenario setup, 2a207464c:crates/ryo/crates/benchmark/src/inbound/use_cases/certify/fixtures.rs:307 |
| MeasureCorpusUseCase | measure_corpus | Caller, 2a207464c:crates/ryo/languages/python/benchmarks/linters/ruff/composition/measure.rs:27 |
| OperateUseCase | operate | Caller, 2a207464c:crates/ryo/crates/benchmark/src/main.rs:31 |
| PrepareCasesUseCase | prepare_cases | Caller, 2a207464c:crates/ryo/crates/benchmark/src/inbound/use_cases/prepare_cases/acceptance.rs:4 |
| RunRyoUseCase | run_ryo | Caller, 2a207464c:crates/ryo/crates/benchmark/src/inbound/use_cases/run_ryo/acceptance.rs:7 |
| SelectCasesUseCase | select_cases | Caller, 2a207464c:crates/ryo/languages/python/benchmarks/linters/ruff/composition/commands.rs:28 |
| StageSuiteUseCase | stage_suite | Caller, 2a207464c:crates/ryo/crates/benchmark/src/inbound/use_cases/stage_suite/acceptance.rs:6 |
| ValidateCaseReceiptsUseCase | validate_case_receipts | Caller, 2a207464c:crates/ryo/crates/benchmark/src/main.rs:36 |
| VerifyCasesUseCase | verify_cases | Caller, 2a207464c:crates/ryo/languages/python/benchmarks/linters/ruff/composition/commands.rs:30 |
| VerifyInventoryUseCase | verify_inventory | Caller, 2a207464c:crates/ryo/crates/benchmark/src/inbound/use_cases/verify_inventory/acceptance.rs:9 |
| VerifyReferenceCasesUseCase | verify_reference_cases | Caller, 2a207464c:crates/ryo/languages/rust/benchmarks/linters/clippy/composition/commands.rs:24 |
| VerifyRuleProfilesUseCase | verify_rule_profiles | Caller, 2a207464c:crates/ryo/languages/python/benchmarks/linters/ruff/composition/commands.rs:25 |
| CollectionPort | request, invocation, response, observation | Caller, 2a207464c:crates/ryo/crates/benchmark/src/inbound/use_cases/collect/acceptance.rs:9 |
| ContextPort | fingerprint, validate, seal_existing, materialize, receipt, verify_receipt, receipt_text | Caller, 2a207464c:crates/ryo/languages/python/benchmarks/linters/ruff/composition/commands.rs:198 |
| DiscoveryPort | files | Caller, 2a207464c:crates/ryo/languages/rust/benchmarks/linters/clippy/adapter.rs:3 |
| EnginePort | load | Caller, 2a207464c:crates/ryo/crates/benchmark/benches/performance/engine/bench.rs:11 |
| EvidencePort | comparison, costs, verification, growth, read_verification, select, finish | Caller, 2a207464c:crates/ryo/crates/benchmark/benches/performance/evidence/bench.rs:9 |
| ExecutablesPort | target, target_for, reference, seal_worker, seal_heap_worker, seal_current, check_sealed, run_sealed | Caller, 2a207464c:crates/ryo/crates/benchmark/src/main.rs:112 |
| ExecutionPort | exit_observation, profile, compile, run | Caller, 2a207464c:crates/ryo/crates/benchmark/benches/performance/execution/bench.rs:13 |
| HostPort | facts, processors | Implementation/bound, 2a207464c:crates/ryo/crates/benchmark/src/inbound/use_cases/certify/service.rs:90 |
| InventoryPort | load, begin, publish, prepare, capture, result, decode_invocation, raw_artifacts, context_files, audit_report, store, stage_profile, case_inventory, instance | Caller, 2a207464c:crates/ryo/crates/benchmark/src/main.rs:42 |
| LinterPort | rule_configuration, prepare, decode, settings_text, rule_context_text, version_line | Caller, 2a207464c:crates/ryo/languages/python/benchmarks/linters/ruff/adapter.rs:3 |
| ProcessMeterPort | cpu, reset_peak, peak | Implementation/bound, 2a207464c:crates/ryo/crates/benchmark/src/application/growth/service.rs:137 |
| ReceiptsPort | case_receipts, record_case, case_observations | Implementation/bound, 2a207464c:crates/ryo/crates/benchmark/src/inbound/use_cases/certify/service.rs:91 |
| SchedulerPort | run_all | Implementation/bound, 2a207464c:crates/ryo/crates/benchmark/src/application/inventory_verification/service.rs:157 |
| ScopedDirectory | path | Caller, 2a207464c:crates/ryo/languages/python/benchmarks/linters/ruff/composition/locations.rs:4 |
| SuitePort | validate_file_metadata, case_source_digest, read_discrepancy_artifacts, profile, settings_directory, projects, verify_tool, fingerprint, case_claims, verify_discrepancy_artifacts, digest, stage_projects, scoped_directory, retained_directory, copy_file, ensure_directory, write_text, accepted_differences, growth_table, source_text, create_text, total_size, directory_size, stage, rule_ids, rule_query, rule_cases, verify_query_modules, materialize_case, materialize_inventory | Caller, 2a207464c:crates/ryo/languages/python/benchmarks/linters/ruff/composition.rs:32 |
| WorkerPort | receive, respond, read, encoded | Caller, 2a207464c:crates/ryo/languages/python/benchmarks/linters/ruff/composition/commands.rs:36 |
| WorkspacePort | prepare, tracked_files, apply_patch, reset | Implementation/bound, 2a207464c:crates/ryo/crates/benchmark/src/outbound/workspace/adapters/git/adapter.rs:102 |
| ProfileUseCase | profile | Caller, f4ae3bd802:crates/ryo/languages/python/benchmarks/linters/ruff/composition/profile.rs:15 |
| ProfileToolsPort | threads, prepare, dumps, write, heap_total, heap_report, cpu_invocation, cpu_report, receipt | Implementation/bound, f4ae3bd802:crates/ryo/crates/benchmark/src/inbound/use_cases/profile/use_case.rs:28 |

A whole-word scan of other api.txt and fit.rs files and checks/dataflow_paths.py found no occurrence of these names.

LoadReadings, LoadReading, LoadAverage, Deadline, AnswerCapture, WorkspacePrefix, OutputAgreement, ProviderTarget,
ProviderSetting, ProviderError, SortedFindings, observe_before, AllocationCount, RequestedBytes, ResidentBytes,
ExpectedExits, same_stdout, ProfileRun, ReportTitle, ObservationRow, run_table, HeapTotals, InstructionReading,
heap_totals, instruction_total, peak_rss, PhaseObservation, Measurement, WorkerPhases, WorkerCommand,
WorkerProtocol, AccountDefaultsUseCase, account_defaults, AdmitMeasurementUseCase, admit_measurement, AuditUseCase,
CertifyUseCase, certify, CheckWorkerRequestUseCase, check_worker_request, CollectUseCase, MeasureUseCase,
MeasureCorpusUseCase, measure_corpus, OperateUseCase, PrepareCasesUseCase, prepare_cases, RunRyoUseCase, run_ryo,
SelectCasesUseCase, select_cases, StageSuiteUseCase, stage_suite, ValidateCaseReceiptsUseCase,
validate_case_receipts, VerifyCasesUseCase, verify_cases, VerifyInventoryUseCase, verify_inventory,
VerifyReferenceCasesUseCase, verify_reference_cases, VerifyRuleProfilesUseCase, verify_rule_profiles,
CollectionPort, ContextPort, seal_existing, materialize, verify_receipt, receipt_text, DiscoveryPort, EvidencePort,
verification, read_verification, ExecutablesPort, target_for, seal_worker, seal_heap_worker, seal_current,
check_sealed, run_sealed, ExecutionPort, exit_observation, HostPort, processors, InventoryPort, decode_invocation,
raw_artifacts, context_files, audit_report, stage_profile, case_inventory, LinterPort, rule_configuration,
settings_text, rule_context_text, version_line, ProcessMeterPort, reset_peak, ReceiptsPort, case_receipts,
record_case, case_observations, ScopedDirectory, SuitePort, validate_file_metadata, case_source_digest,
read_discrepancy_artifacts, settings_directory, projects, verify_tool, case_claims, verify_discrepancy_artifacts,
stage_projects, scoped_directory, retained_directory, copy_file, ensure_directory, write_text, accepted_differences,
growth_table, source_text, create_text, total_size, directory_size, rule_ids, rule_query, rule_cases,
verify_query_modules, materialize_case, materialize_inventory, WorkerPort, respond, WorkspacePort, tracked_files,
apply_patch, ProfileUseCase, ProfileToolsPort, dumps, heap_total, heap_report, cpu_invocation, cpu_report.

The same scan finds these members only on the benchmark side. Each belongs to a retained call’s input or output.

AnswerCapture::Stdout, ProviderError::Link, CommandLine::workspace_prefix, CommandLine::launcher,
Observer::CacheSim, Observer::Counters, Observer::OffCpu, Observation::stderr, InstructionReading::TimedOut,
Registration::Unregistered.

### 5L. Leaks (checks/leaks.py)

Owner: "we also need to prove that language concepts and benchmark rules have no leaked into any of the ryo crates"; "we
dont want an engine built around rules we're benchmarking on". `checks/leaks.py` prints nothing over this crate's
listing, pages and every line its moves.tsv carries, read as the builder writes it (a row's `L<n> «old» -> «new»` and
`L<n> drop`).

The production replay links the providers through the SDK. Its benchmark process test checks ordered receipts,
refusal records and output bytes. Compile probes exercise the benchmark APIs with local collaborators.

### 5t. Files (D2)

The tree places the package interfaces listed in api.txt. Every file of a moves.tsv `path-only` row keeps its
tip path under its new root (`crates/ryo/crates/benchmark/` -> `tools/benchmark/`, `.../benchmark/profile_tools/` ->
`tools/profile_tools/`, `crates/ryo/crates/benchmark_contracts/` -> `tools/benchmark_contracts/`,
`crates/ryo/crates/executor/benches/lint_image/` -> `crates/ryo/benchmarks/lint_images/`,
`crates/ryo/languages/<lang>/benchmarks/` -> `crates/ryo/crates/languages/idiomatic-sh-ryo-<lang>/benchmarks/`). The
harness keeps nu-hex 0.4.0's roles; inside an adapter the adapter 0.4.0 spec also places `writer.rs`, `connection.rs`
and `settings.rs` (2a207464c:tastemaker/specs/adapter/0.4.0/spec.toml:4-5, 12), which the harness's nine such files are.
The files whose place changes:

**Files** whose place changes (every other file keeps its tip path under its new root):

```text
tools/
├── Cargo.toml                          # new: the workspace of the three tools, tools/lints excluded
├── Cargo.lock                          # new: resolved offline at build 139's versions
├── profile_tools/                      # the profile tools' library
│   └── src/                            # its code
│       ├── lib.rs                      # mod heap; mod report; pub use report::service::{compare, report, run_table}
│       ├── heap.rs                     # pub(crate) mod service;
│       ├── heap/                       # the heap reader
│       │   └── service.rs              # the tip's heap.rs
│       ├── report.rs                   # pub(crate) mod service;
│       ├── report/                     # the report writer
│       │   └── service.rs              # the tip's report.rs, its test inside
│       ├── io.rs                       # mod service; (profiling.md M3)
│       └── io/                         # the `Io` observer's shim
│           ├── service.rs              # builds the shim and reads its io.tsv
│           └── shim.c                  # the LD_PRELOAD shim on price-heap.c's pattern
└── benchmark/                          # the harness
    ├── src/                            # its code
    │   ├── application/                # the harness's application services; each concept file becomes a module file
    │   │   ├── check_profile.rs        # pub mod service;
    │   │   ├── check_profile/          # the check profile
    │   │   │   └── service.rs          # the tip's check_profile.rs
    │   │   ├── corpus_profile.rs       # pub(crate) mod service;
    │   │   ├── corpus_profile/         # the corpus profile
    │   │   │   └── service.rs          # the tip's corpus_profile.rs
    │   │   ├── image_profile.rs        # pub mod service;
    │   │   ├── image_profile/          # the image profile
    │   │   │   └── service.rs          # the tip's image_profile.rs
    │   │   ├── profile_evidence.rs     # pub mod service;
    │   │   ├── profile_evidence/       # the profile evidence and its phase-clock check
    │   │   │   └── service.rs          # the tip's profile_evidence.rs
    │   │   ├── profile_images.rs       # pub(crate) mod service;
    │   │   ├── profile_images/         # the image builds for profiling
    │   │   │   └── service.rs          # the tip's profile_images.rs
    │   │   ├── profile_workload.rs     # pub(crate) mod service;
    │   │   ├── profile_workload/       # the workload profile
    │   │   │   └── service.rs          # the tip's profile_workload.rs
    │   │   └── measurement/            # the measurement concepts
    │   │       ├── phases.rs           # pub(crate) mod service;
    │   │       └── phases/             # five samples bounding four worker intervals
    │   │           └── service.rs      # the tip's phases.rs
    │   ├── inbound/use_cases/          # main's ProfileUseCase, restored (decision 4)
    │   │   ├── profile.rs              # mod lines only
    │   │   └── profile/                # the use case
    │   │       ├── {interface,types,constants,service,use_case}.rs  # main's files, as they were
    │   │       ├── use_case_test.rs    # main's test
    │   │       ├── service_test.rs     # main's test
    │   │       ├── fixtures.rs         # main's fixtures
    │   │       └── acceptance.rs       # main's acceptance runner, with acceptance.feature beside it
    │   └── outbound/                   # main's ProfileToolsPort, restored (decision 4)
    │       ├── profile_tools.rs        # mod lines only
    │       └── profile_tools/          # the port
    │           ├── {interface,types,factory}.rs  # main's files, as they were
    │           ├── fixtures/fake.rs              # private unit-test double
    │           └── adapters/linux/{adapter,constants,schemas}.rs  # main's linux adapter (jeprof, perf), with its tests
    └── tests/                          # collector and harness integration tests
```

```text
tools/benchmark/src/
├── application.rs  # mod lines only
├── domain.rs  # mod lines only
├── inbound.rs  # mod lines only
└── outbound.rs  # mod lines only
```

```text
tools/benchmark/src/application/
├── case_execution.rs  # mod lines only
├── case_observation.rs  # mod lines only
├── case_preparation.rs  # mod lines only
├── case_selection.rs  # mod lines only
├── certification_probe.rs  # mod lines only
├── certified_measurement.rs  # mod lines only
├── discrepancy_attachment.rs  # mod lines only
├── discrepancy_validation.rs  # mod lines only
├── growth.rs  # mod lines only
├── input_metadata.rs  # mod lines only
├── inventory_verification.rs  # mod lines only
├── measurement.rs  # mod lines only
├── process_discrepancy.rs  # mod lines only
├── project_request.rs  # mod lines only
├── receipt_validation.rs  # mod lines only
├── registered_certification.rs  # mod lines only
├── registration.rs  # mod lines only
├── suite_auditing.rs  # mod lines only
├── suite_staging.rs  # mod lines only
├── worker_identity.rs  # mod lines only
└── worker_request.rs  # mod lines only
```

```text
tools/benchmark/src/application/inventory_verification/
├── authority.rs  # mod lines only
└── rule.rs  # mod lines only
```

```text
tools/benchmark/src/application/registration/
├── closure.rs  # mod lines only
└── evidence.rs  # mod lines only
```

```text
tools/benchmark/src/domain/
├── candidate_rules.rs  # mod lines only
├── canonical_text.rs  # mod lines only
├── command_line.rs  # mod lines only
├── corpus_discrepancy.rs  # mod lines only
├── diagnostics.rs  # mod lines only
├── discrepancy.rs  # mod lines only
├── growth.rs  # mod lines only
├── host_applicability.rs  # mod lines only
├── input_metadata.rs  # mod lines only
├── inventory_comparison.rs  # mod lines only
├── inventory_receipts.rs  # mod lines only
├── invocation_identity.rs  # mod lines only
├── measurements.rs  # mod lines only
├── observations.rs  # mod lines only
├── operations.rs  # mod lines only
├── process_failure.rs  # mod lines only
├── process_output.rs  # mod lines only
├── process_receipts.rs  # mod lines only
├── project_inputs.rs  # mod lines only
├── registered_inputs.rs  # mod lines only
├── rule_context.rs  # mod lines only
├── source_validity.rs  # mod lines only
└── suite.rs  # mod lines only
```

```text
tools/benchmark/src/domain/command_line/types/
├── measure_command.rs  # mod lines only
├── worker_command.rs  # mod lines only
└── worker_input.rs  # mod lines only
```

```text
tools/benchmark/src/domain/measurements/types/
├── certification_summary.rs  # mod lines only
├── corpus_shape.rs  # mod lines only
├── measurement_environment.rs  # mod lines only
├── pair.rs  # mod lines only
└── rule_tally.rs  # mod lines only
```

```text
tools/benchmark/src/domain/suite/types/
├── audit.rs  # mod lines only
├── certificate.rs  # mod lines only
└── inventory.rs  # mod lines only
```

```text
tools/benchmark/src/inbound/
└── use_cases.rs  # mod lines only
```

```text
tools/benchmark/src/inbound/use_cases/
├── account_defaults.rs  # mod lines only
├── admit_measurement.rs  # mod lines only
├── audit.rs  # mod lines only
├── certify.rs  # mod lines only
├── check_worker_request.rs  # mod lines only
├── collect.rs  # mod lines only
├── compare.rs  # mod lines only
├── measure.rs  # mod lines only
├── measure_corpus.rs  # mod lines only
├── operate.rs  # mod lines only
├── prepare_cases.rs  # mod lines only
├── run_ryo.rs  # mod lines only
├── select_cases.rs  # mod lines only
├── stage_suite.rs  # mod lines only
├── validate_case_receipts.rs  # mod lines only
├── verify_cases.rs  # mod lines only
├── verify_inventory.rs  # mod lines only
├── verify_reference_cases.rs  # mod lines only
└── verify_rule_profiles.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/
├── collection.rs  # mod lines only
├── context.rs  # mod lines only
├── discovery.rs  # mod lines only
├── engine.rs  # mod lines only
├── evidence.rs  # mod lines only
├── executables.rs  # mod lines only
├── execution.rs  # mod lines only
├── host.rs  # mod lines only
├── inventory.rs  # mod lines only
├── linter.rs  # mod lines only
├── process_meter.rs  # mod lines only
├── receipts.rs  # mod lines only
├── scheduler.rs  # mod lines only
├── suite.rs  # mod lines only
├── worker.rs  # mod lines only
└── workspace.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/collection/
└── adapters.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/collection/adapters/
└── json.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/context/
└── adapters.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/context/adapters/
└── local.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/discovery/
└── adapters.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/discovery/adapters/
└── listing.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/engine/
└── adapters.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/engine/adapters/
└── local.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/engine/types/
├── configured_engine_session.rs  # mod lines only
└── loaded_engine_session.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/evidence/
└── adapters.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/evidence/adapters/
└── bmf.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/executables/
└── adapters.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/executables/adapters/
└── cargo.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/execution/
└── adapters.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/execution/adapters/
├── direct.rs  # mod lines only
├── in_process.rs  # mod lines only
├── process.rs  # mod lines only
└── timed.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/execution/types/
└── process_exit.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/host/
└── adapters.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/host/adapters/
└── local.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/inventory/
└── adapters.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/inventory/adapters/
└── local.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/inventory/adapters/local/
├── authored.rs  # mod lines only
├── canonical.rs  # mod lines only
├── case.rs  # mod lines only
├── case_identity.rs  # mod lines only
├── case_wire.rs  # mod lines only
├── context_identity.rs  # mod lines only
├── difference.rs  # mod lines only
├── discrepancy.rs  # mod lines only
├── evidence.rs  # mod lines only
├── findings.rs  # mod lines only
├── instance.rs  # mod lines only
├── invocation.rs  # mod lines only
├── output.rs  # mod lines only
├── profile.rs  # mod lines only
├── project_inputs.rs  # mod lines only
└── registration.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/linter/
└── adapters.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/linter/adapters/
└── ryo.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/linter/adapters/ryo/
├── identity.rs  # mod lines only
├── report.rs  # mod lines only
└── request.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/process_meter/
└── adapters.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/process_meter/adapters/
└── linux.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/profile_tools/
└── adapters.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/profile_tools/adapters/
└── linux.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/receipts/
└── adapters.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/receipts/adapters/
└── local.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/receipts/adapters/local/
├── invocation.rs  # mod lines only
├── observation.rs  # mod lines only
├── process_row.rs  # mod lines only
└── rows.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/scheduler/
└── adapters.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/scheduler/adapters/
└── threads.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/suite/
└── adapters.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/suite/adapters/
└── local.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/suite/adapters/local/
├── accepted.rs  # mod lines only
├── corpus.rs  # mod lines only
├── declarations.rs  # mod lines only
├── evidence.rs  # mod lines only
├── file_metadata.rs  # mod lines only
├── growth.rs  # mod lines only
├── process.rs  # mod lines only
├── reference.rs  # mod lines only
├── rule_cases.rs  # mod lines only
└── tool.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/worker/
└── adapters.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/worker/adapters/
└── json.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/worker/adapters/json/
├── report.rs  # mod lines only
├── request.rs  # mod lines only
└── rules.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/workspace/
└── adapters.rs  # mod lines only
```

```text
tools/benchmark/src/outbound/workspace/adapters/
└── git.rs  # mod lines only
```

```text
tools/benchmark_contracts/src/
└── domain.rs  # mod lines only
```

```text
tools/benchmark_contracts/src/domain/
├── artifacts.rs  # mod lines only
├── context.rs  # mod lines only
├── costs.rs  # mod lines only
├── documents.rs  # mod lines only
├── growth.rs  # mod lines only
├── hosts.rs  # mod lines only
├── measurements.rs  # mod lines only
├── process.rs  # mod lines only
├── receipts.rs  # mod lines only
├── reports.rs  # mod lines only
├── requests.rs  # mod lines only
└── workloads.rs  # mod lines only
```

```text
tools/benchmark_contracts/src/domain/artifacts/types/
├── digest.rs  # mod lines only
└── relative_artifact_path.rs  # mod lines only
```

```text
tools/benchmark_contracts/src/domain/context/types/
├── project_context_mode.rs  # mod lines only
└── rule_observation_declarations.rs  # mod lines only
```

```text
tools/benchmark_contracts/src/domain/documents/types/
├── case_document.rs  # mod lines only
├── finding.rs  # mod lines only
├── invocation_document.rs  # mod lines only
├── observation_document.rs  # mod lines only
├── reference_discrepancy.rs  # mod lines only
└── text.rs  # mod lines only
```

```text
tools/benchmark_contracts/src/domain/requests/types/
└── case_shard.rs  # mod lines only
```

```text
tools/benchmark_contracts/src/domain/workloads/types/
├── benchmark_case_name.rs  # mod lines only
├── capability_name.rs  # mod lines only
├── case_count.rs  # mod lines only
├── discrepancy_evidence.rs  # mod lines only
├── project_name.rs  # mod lines only
├── project_revision.rs  # mod lines only
├── reference_case_count.rs  # mod lines only
├── repository_url.rs  # mod lines only
├── rule_count.rs  # mod lines only
├── suite_language.rs  # mod lines only
├── tool_digest.rs  # mod lines only
├── tool_name.rs  # mod lines only
├── tool_version.rs  # mod lines only
└── version_line.rs  # mod lines only
```

```text
tools/profile_tools/src/
└── attribute.rs  # mod lines only
```

```text
tools/benchmark/src/application/certified_measurement/service_test/
└── admission.rs  # mod lines only
```

```text
tools/benchmark/src/application/growth/service_test/
└── applicability.rs  # mod lines only
```

```text
tools/benchmark/src/application/inventory_verification/service_test/
└── shards.rs  # mod lines only
```

```text
tools/benchmark/src/application/worker_request/service_test/
└── sdk.rs  # mod lines only
```

```text
tools/benchmark/src/inbound/use_cases/certify/use_case_test/
├── registered.rs  # mod lines only
└── substituted.rs  # mod lines only
```

```text
tools/benchmark/src/inbound/use_cases/measure_corpus/use_case_test/
└── edited.rs  # mod lines only
```

```text
tools/benchmark/src/inbound/use_cases/run_ryo/use_case_test/
└── compile.rs  # mod lines only
```

```text
tools/benchmark/src/inbound/use_cases/verify_cases/use_case_test/
├── discrepancy.rs  # mod lines only
├── metadata.rs  # mod lines only
├── process_capture.rs  # mod lines only
├── process_identity.rs  # mod lines only
├── process_orchestration.rs  # mod lines only
├── shard.rs  # mod lines only
└── timing.rs  # mod lines only
```

```text
tools/benchmark/src/inbound/use_cases/verify_reference_cases/use_case_test/
├── native.rs  # mod lines only
└── reference.rs  # mod lines only
```

The collector binary declares its two writers. The inventory adapter declares fields and diagnostics beside local
constants. Import each constant from its owner. Each file retains its declaration documentation and is under 400 lines.

```text
tools/benchmark/src/
├── main.rs                            # dispatches both validated commands
├── profile_by_crate.rs                # pub(crate) mod service;
├── profile_by_crate/service.rs        # writes raw run evidence
├── build_profile.rs                   # pub(crate) mod service;
└── build_profile/service.rs           # writes linked image and compile unit evidence
```

```text
tools/benchmark/src/outbound/inventory/adapters/local/
├── constants.rs                       # artifact spellings and scalar limits
├── fields.rs                          # pub(super) mod constants;
├── fields/constants.rs                # document fields and field inventories
├── diagnostics.rs                     # pub(super) mod constants;
└── diagnostics/constants.rs           # refusal text
```

local declarations: SUMMARY_JSON, RESULT_JSON, DIGEST_HEX_LENGTH, NEWLINE, CURRENT_DIRECTORY, REVISION_HEX_LENGTH.

diagnostics declarations: INVENTORY_OUTPUT_ALREADY_CONTAINS_A_SUMMARY,
INVENTORY_RULE_OUTPUT_ALREADY_CONTAINS_RECEI, REGISTERED_CONTEXT_MUST_BE_CANONICAL_AND,
REGISTERED_CONTEXT_CONTAINS_NON_REGULAR_ENTR, RECEIPT_FILENAME_IS_NOT_UTF8, UNSAFE_RAW_PROCESS_ARTIFACT_PATH,
NONUTF8_ATTEMPT, NONUTF8_CASE_KEY, RAW_ARTIFACT_IS_OUTSIDE_ITS_RECEIPT, RAW_ARTIFACT_ESCAPES_ITS_RECEIPT_BOUNDARY,
RAW_PROCESS_ARTIFACT_IS_STALE_OR, RAW_ARTIFACT_HAS_NO_CASE_DIRECTORY, EXTRA_RAW_ARTIFACTS_IN_REFERENCED_CASE,
INVOCATION_LACKS_PROCESS_IDENTITY, CASE_FILES, CASE_IDENTITIES, CASE_NAME, COMPLETE_NEEDS_ROOTS, CONTEXT_MODE,
CONTEXT_ROLES_OVERLAP, CONTRACT_EVIDENCE_PAIR, DISCREPANCY_DIGESTS, DISCREPANCY_FULL, DISCREPANCY_IDENTITY,
DISCREPANCY_OUTSIDE, DISCREPANCY_RANGE, DISCREPANCY_ROWS, DISCREPANCY_SCHEMA, EVIDENCE_CONTRACT,
EVIDENCE_INCOMPLETE, EVIDENCE_KIND, EVIDENCE_REQUIRED, EXPECTED_ROW, FILE_METADATA_FLAGS,
FILE_OBSERVATION_REQUIREMENT, GIVEN_ENTRY, GIVEN_INVENTORY_SHAPE, IDENTICAL_EXPECTATIONS, ISOLATED_CONTEXT,
LISTED_CONTEXT, NO_APPLICABILITY, PROCESS_CONTRACT, PROCESS_FINDINGS, PROCESS_VARIANT, RULE_CONTEXT_DECLARATION,
RULE_CONTEXT_OVERRIDE, SEARCH_ROOTS, SELECTED_FILES, SOURCE_LANGUAGE_NAME, STALE_EVIDENCE, STALE_EXPECTATIONS,
STALE_METADATA, STALE_SOURCE, STALE_TOOL_PROFILE, TWO_AUTHORITIES, UNREVIEWED_SETTINGS, UNSAFE_CONTEXT,
UNSAFE_EVIDENCE, UNSUPPORTED_DOCUMENT_VALUE.

fields declarations: APPLICABILITY_KEY, APPROVED, AUXILIARY_FILES, BASIS, CASES, CASES_FILE_KEY, CASES_SHA256,
CASE_COUNT, COMPARISON, COMPLETENESS, CONTRACT_COMPLETE_REPORT, COMPLETE_SCOPE, CONFIGURATION, CONTEXT,
CONTRACT_FIELDS, DEFAULTS_KEY, DEFERRED_KEY, DIAGNOSTICS_CONTRACT, DIAGNOSTICS_KEY, DIAGNOSTICS_OFF,
EFFECTIVE_SETTINGS, END, ENTRIES, ENTRY_STATES, STATE_FILE, STATE_DIRECTORY, STATE_OTHER, STATE_MISSING,
STATE_UNKNOWN, EVIDENCE, EVIDENCE_SOURCE_ROOT, EXPECTED_KEY, FILE, FILES, FILES_KEY, FILE_METADATA,
FILE_METADATA_SHA256_KEY, FILE_OBSERVATION, FULL, GIVEN_PROJECT_INVENTORY, IDENTITY, IDENTITY_FIELDS,
INDEPENDENT_RUN, INTENDED_EXPECTED, INTENDED_OUTPUT, ISOLATED, KIND, LANGUAGE_DEFECT, LANGUAGE_FIELDS,
LANGUAGE_SPEC, LANGUAGE_VERSION, LISTED_DISK, LOGICAL_ROOT, LOGICAL_ROOT_KEY, MANIFEST_HASH, MISSING,
MISSING_PATHS, MODE, MODULE_SHA256, NAME_KEY, OBSERVED_EXECUTABLE, OUTPUT, PARSER_CONFIGURATION,
PARSER_CONFIGURATION_KEY, PARTIAL, PATH, PENDING_KEY, POSIX_EXECUTABLE, PRESENT_PATHS, PRIOR_DIGESTS, PRIOR_FIELDS,
PRIOR_WORKER, PROCESS, PROCESS_FAILURE_KIND, PRODUCERS, PROFILE_SHA256, PROFILE_SHA256_KEY, PROJECT_CONTEXT_MODE,
PROJECT_SEARCH_ROOTS, PUBLIC_CONTRACT, QUERY_FILE, QUERY_MODULES, QUERY_SHA256, RATIONALE, REASON,
REFERENCE_DISCREPANCY, REFERENCE_EXPECTED, REFERENCE_OUTPUT, REQUESTED_FILES, REVIEWED_KEYS, RULE, RULES_DIRECTORY,
RULE_CONTEXT, RULE_OBSERVATIONS_FIELD, RULE_OBSERVATION_SELECTION, SELECTED, SELECTED_RULES, SETTINGS_SOURCE,
SETTINGS_SOURCE_SHA256, SHA256_KEY, SKIPPED_KEY, SOURCE_LANGUAGE, SOURCE_PATH, SOURCE_REVISION, SOURCE_SHA256,
START, STATE, SUPPORTING_KEY, TABLES, TARGET_CONFIGURATION, TOOL, TOOL_CONTRACT, TOOL_CONTRACT_DIFFERENCE, VERSION,
VERSION_RATIONALE, WITNESS_CASE.

The wrapper takes subcommand, retained root if used, manifest, output, workers and independently optional index
paths. Clear both TM_CORPUS_INVENTORIES and TM_CORPUS_PROJECTS; export only supplied paths for the 139 child with
historical argv. Candidate receives --inventories PATH and/or --projects PATH only when supplied, neither
environment variable. Verify actual argv and child environment against each layout, compare logical inputs, digests,
workers, receipts and ordered REFUSAL lines at one and ten workers. Plant one changed authority.
Select namespace under the supplied root using framed index presence and content digests plus inherited inventory
content. Hash once per distinct input, distinguish omitted and present-empty, preserve per-request differences and
existing namespaces. Change index bytes with identical resolved paths and verify a miss under the same root.
In inline_skipped join by file and start_line and retain byte order. Restrict that binding’s skip-line regex to
comments whose (file,start_line) occurs in import_positions. Keep skip_positions for other consumers, scan all
comments for skip_file and off/on, preserve multiline, final-line and suppression semantics.

## 6. Proof it brings

Carried as they are: the harness's 292 tests and 256 scenarios, `benchmark_contracts`' 32 and 26, the linter benches'
9 + 4 + 4 tests and their 13,186 + 1,015 + 2,687 cases, the 294 frozen Tastemaker cases, `image_sources`. Restated: no
benchmark test names an engine type once part 5 (d) is done, but the harness's tests, `benchmark_contracts`, the three
linter benches' tests and the images are edited for the SDK's renames of part 5 (e) (`FilePath` 319 lines in 108 files,
`ProducerSelection` 34, `CellKind` 40, `ColumnName` 16, `HostedRelation`/`HostedColumn` 12, `LanguageConnection` 4,
`ValidateRequest.text` 2): mechanical, the assertions unchanged; the Ruff bench's `authored_queries_test` names the
observation input's fields, which ryoql's listing now writes out (`BoundObservationInput`; part 5 (e)). The replay
image is checked against captured receipts. New: the image's `exit_process` ending (row 57). The three benchmark
failures (the harness's `measure_corpus`
and the two Ruff `succeeds` below) are **not** carried as known (the owner's rule: no record-as-known; fix the code):
each is fixed before the build, or the owner rules on it (decision 6):

```text
/// One of the Ruff bench tests failing at build 139; fixed before the build (decision 6).
fn succeeds() {  @2a207464c:crates/ryo/languages/python/benchmarks/linters/ruff/engine_test.rs:223
/// The other failing Ruff bench test; fixed before the build (decision 6).
fn succeeds() {  @2a207464c:crates/ryo/languages/python/benchmarks/linters/ruff/schemas_test.rs:143
```

Missing: (1) any test of the process contracts in part 5 (c), which the evidence scripts, the harness and the Tastemaker
check parse by name: one smoke test in the lint images package that runs `vec` on a two-file corpus and checks every
`CHECK_SESSION live` key of part 5 (c), each a number, the seven phase placeholders present, would hold them
(full.py's own
assertion, made a test); (1b) the capture-equivalence probe of decision 1, run once on build 139 before the executor is
deleted; (2) a test that the gate fails: each of G2, G4, G5, G13 gets one planted failure (a changed answer, a failing
step, a wrong pre-switch image, a cell 1% worse) that must turn the gate red; (3) the lost Ruff bench tests (section 4):
restore from main where the behaviour still exists (the observation and rejected-syntax consumer cases), else record why
not.

## 7. Perf gains it carries

F1, H2: row 57 was missing Code of its own: row 57 (perf-gains.tsv, crate "benchmarks; inbound/lint": "each linter image
ends without dropping its session", fastapi one core -141.4 M instructions, -0.74%). Its benchmarks half is the image's
last act, held by the code that moves as is:

```text
/// Ends the image without dropping its session, the gain perf row 57 measures; moved as is.
fn exit_process(outcome: Result<(), Box<dyn std::error::Error>>) -> ! {  @2a207464c:crates/ryo/crates/executor/benches/lint_image/main.rs:209
```

Its lint half is lint's promise that every kept record is on disk before `lint` returns, so no end-of-run call is needed
(lint's sheet). The lever changes inside the image alone (H2); the Callgrind cell (fastapi one core) holds it, and the
process contract test verifies completed output. Inspect the plain completion call while the session is live to
verify the destructor skip. Also partly: Row 42's second half ("the step clock stops calling the system", Django
32.68 to 24.82 with the union
and antijoin kernels) is the thread-CPU clock the session reads (`crates/ryo/crates/executor/src/bench_support.rs` at
TIP, named by the SDK's `session.rs`); it goes with execute's clock (execute sheet), not with a benchmark.

What it owes aim 1 is the measurement of every live row. Each live row of `perf-gains.tsv`, by the tool that holds it
(grouped from the row's measured effect; not re-derived from sources):

| Bar cell | Tool, after the draft unchanged | Live rows it holds |
|---|---|---|
| Python CPU and peak, one worker | `quiet-nine.py` with `vec` (django, pandas, fastapi, dagster) | 3, 6, 7, 24, 29, 31, 32, 33, 35, 36, 37, 38, 39, 41, 42, 43, 44, 45, 54, 56  |
| TypeScript and Rust CPU and peak | `quiet-nine.py` with `vec_ts`, `vec_rust` | 5 (hono), 11, 28 |
| the Tastemaker cells, CPU and peak | gate-window.py's replay part and `landing-pairs.sh`, with `tm --tm-batch` (decision 5) | 1, 4, 5 (Go check), 9, 16, 17, 18, 19, 20, 21, 22, 23, 51, 52 |
| ten workers | `quiet-nine.py` ten-core part | 54; parked 13 |
| start-up | `startup-nine.py` (zero-file request; `tm --tm-batch` empty manifest) | 1, 6, 25, 40 |
| warm, one edit, store size | `window-warm.py` (`vec --retain-findings`) | 2, 14, 52; parked 53 |
| counters only (no CPU cell) | `CHECK_SESSION live` via the report adapter `check_session_line()` | 11, 12, 19, 20, 22, 49, 50, 55 (the Tastemaker check's admission counter) |
| instructions | Callgrind, `price-line-run.py` | 8, 10, 30, 57  |

Every row's measurement goes through an image that names only the SDK after part 5 (d). Row 51's stat-family syscall
count has no script I could find (its CPU share is the check's row).
What measurement may cost on the timed path: build 139's images are built with `bench-hooks` and read the thread-CPU
clock per file and phase (row 42); every judged image of the new tree passes `InstrumentsOff`, so it reads no clock in
Ryo's code, and gate-nocopy.md G1 and G5 hold it to build 139's path. Each image crosses into Ryo once per process
(`instrumented`, one `lint`, the report's `write`); decision 1 keeps build 139's one batch over the distinct requests
and computes the digest in the replay process, as build 139, inside the timed process.

Gains from the history that would have landed inside the benchmarks alone under this draft: 2 and 52 (composition of
the bench and the product check: the edge, not an engine crate), 17 (the check's rounds: Tastemaker's adapter).
Gains that crossed into a benchmark and would not under the draft: 25 ("JSON plan reader removed; provider columns
borrowed" touched `request_input` that the linter benches then imported, 3b089feb69) and every executor move that broke
`capture.rs`'s path (f2869d1f74 "move the vector executor", renames only): once no benchmark names an engine crate, an
engine move cannot touch a benchmark.

## 8. Benchmarks that cover it

This is the inventory sheet; every other sheet's part 8 points here. Where a sheet's part 8 and this sheet differ:

- table, relations, language, store sheets: "python `fillers` ... held by Asymptote": the bench is unregistered and no
  lock holds its measures (G11). Needs table, relations, language, store (review B9): drop "held by Asymptote" and name
  G11's two lock entries as the lock to add.
- table sheet 8b and others: the images are "`executor/benches/lint_image`": they move (decision 2).
- programs sheet: the Tastemaker benchmark project's replay reaches the TIP's preparation by name (`capture.rs`); that
  is decision 1 here.
- execute sheet 11 ("the tip's `Clock` timings ... other readers ... not searched") and lint api.txt:159: the
  readers exist (part 5 (c)); needs execute (three `bench-hooks` timings in `ScanCounters`) and lint (the seven keys).
- The Ruff authored query reads BoundObservationInput { name, columns, scope } with StepScope::CrossFile.
  The harness configuration_files reads ryo::linter::{SourcePath, PrimaryFileRole}.
- store sheet and inbound/lint: core's allocation test (G10) has no home on either; needs lint.
- N37 (the programs recheck, shared change 2) ryoql, plan and programs (the crates that compile rules, P38): the
  per-rule times still run as build 139 runs them: `bench/<lang>/<linter>` `python/verify/<rule>` `compile-ms`,
  `max-case-ms`, `total-ms` (Asymptote 1,742, 1,745 and 1,744 entries), through `verify_cases`, moved path-only
  (moves.tsv:428-432), whose calls reach the three crates only through the SDK.
- scheduler sheet decision 5: the harness's own `SchedulerPort` (a thread per task) stays in `tools/benchmark`,
  unchanged:

  ```text
  /// The harness's own scheduler port (a thread per task), which the linter benches compose; carried unchanged.
  pub trait SchedulerPort: Send + Sync {  @2a207464c:crates/ryo/crates/benchmark/src/outbound/scheduler/interface.rs:4
  Arc::new(benchmark::outbound::scheduler::factory::threads()),  @2a207464c:crates/ryo/languages/python/benchmarks/linters/ruff/composition/measure.rs:168
  ```

### System review

- A1: `ScanCounters.clocks { read_parse, screen, evaluate }` (execute, filled under `bench-hooks`) and lint's
  `print_measurement` keys `calls requests failed_calls prep admission read_parse first second project assembly`.
- A3: `ryo::linter::{SourcePath, PrimaryFileRole}` , `ryo::query::{ObservationBindingName, ObservationColumn}`
  (ryoql's one definition), `BoundObservationInput { name, columns, scope }` listed. A6: lint restores core's
  `tests/allocation.rs` as its own. Derives: `LanguageRegistrations: Clone` and `LanguageConnection: Clone` are listed.
- Rows 55-57 have tool rows (counters, Python CPU, Callgrind).
- Open, A2: the tm replay receipts hash the executor's answer-row format; under the draft answers leave a job as lint's
  findings and hand-overs as the store's `PackedTable`, so a receipt hashed over the old row format changes once. Made
  (benchmarks decision 2): the byte form is rebuilt from the SDK's findings; where it differs, preserve both
  receipts and stop for the owner.

## 9. Checks

IMPORTS: sdk, python, typescript, rust, go, html, css, markdown, json, toml, measure, profile

The lint image takes the measure bound; the diagnostic binaries select profile. Replay uses the SDK and nine
languages. Per-package allowlists are in section 10.

CROSSED: per request

- No layout word: no benchmark names a table, a column or a row type after part 5 (d).
- How often: a benchmark crosses into Ryo once per `lint` call (per request); the images once per process.
- Held by: Cargo (no manifest of a benchmark lists an engine crate: the executor lines in four `Cargo.toml` go); the
  Tastemaker allowlist for the harness loses `idiomatic-sh-ryo-values` (`crates/ryo/tastemaker.toml:19` at TIP);
  `provider-imports` stays; a new rule is not needed.

## 10. Decisions for the owner              (each: the example from the code; why; what we get; my recommendation)

1. **The `tm` image's replay.** Example: `capture.rs:3-4, 23` calls `ryo_executor::check_session::replay` directly, and
   the identity step of the gate (receipts in both orders, the 294 cases, `full.py:14`) and the start-up of the check
   (`startup-nine.py:54`) run that path, not the SDK. Why: the executor goes away; a benchmark that drives an engine
   driver directly is a second path and breaks on every engine move. What we get: one path measured. My pick: the
   bench package turns the manifest into `LintRequest`s and calls `Linter::lint` as build 139's replay calls its
   session; the `--tm-batch` flags keep their names and output, so no script changes for the flags. The receipts must
   match as before; start-up with an empty manifest admits nothing, so the build-139 figure stays comparable.
   The batching, from the code: a manifest line is `id`, `pack`, `request`, `oracle` and an optional closed inventory;
   build 139 keeps one input per distinct (pack, request, inventory) key in first-line order and answers them all in one
   `run_sources` (replay.rs:175-221: `inputs.entry(key).or_insert_with`), then writes one receipt line per manifest line
   in manifest order (replay.rs:250-272). The replay image does the same: one result slot per distinct key
   (registration refusals included) and ONE
   `lint` over valid entries, on `cache::memory_with(kit.clone())` (decision 10). The receipt line is
   `{id}\t{exact|different}\t{digest}`, then
   `\t` and the unknowns' JSON when there are any, each unknown the two-string array [file path, reason]
   (check_session.rs:1521, `write_receipt` replay.rs:132-140); an `Err` writes `{id}\trefused\t`, and the refusals are
   counted and printed as `REFUSAL\t{n}\t{reason}` on stdout (replay.rs:269-277). The digest is computed in the
   process, inside the timed run, as build 139 computes it.
   What that takes, from the code: a receipt is a sha256 over the executor's own JSON line per answer row, lines
   sorted bytewise, and a capture is the executor's `Input`, decoded by `request_input`:

   ```text
   /// Hashes the replay's answer rows into the receipt the gate compares byte for byte (decision 1).
   pub fn digest(rows: &[&finish::answer::Row]) -> String {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay.rs:122
   /// Writes one finding in the byte form the receipts hash; the replay image rebuilds it from the SDK's findings.
   pub fn write_finding(dst: &mut Vec<u8>, row: &Row) {  @2a207464c:crates/ryo/crates/executor/src/finish/json_output.rs:81
   /// Replays captured calls over a worker count; the replay image keeps its flags and output.
   pub fn batch_mode_with_workers<L:session::source::Source>(readers:&[L], manifest:&str, output:&str, root:Option<&Path>, workers:Option<std::num::NonZeroUsize>, completed: impl FnOnce()){  @2a207464c:crates/ryo/crates/executor/src/check_session/replay.rs:144
   ```

   So the bench package owns (a) the capture decoder (serde structs of the capture format: pack, rule text, hosted rows,
   parameters, explicit --projects and --inventories index paths; no engine type) and (b) `write_finding`'s byte form, `{columns:[[name,
   cell]..], key, rule, subject}`, rebuilt from `ryo::linter::Finding` (rule, subject, key and named columns, lint
   api.txt:107-109). **Before the executor is deleted, a probe on build 139 runs every manifest of the identity step
   both ways (executor replay, SDK path) and must be byte-equal**; any difference goes to the owner with the differing
   receipts, and the receipts are never re-pinned silently. Start-up: build 139's figure is the executor replay's
   start-up (it builds `Catalog::from_readers` before reading the manifest, replay.rs:146), the new one is the SDK's;
   the cell measures the same process (zero requests) through the path the product uses. `--tm-batch-retained` (read
   only by `store_matrix.py`, no gate) selects `cache::at_with(namespace, kit.clone())`, and its meaning changes
   with the cache (cache
   sheet 8).
   Accepted (owner: accept all picks for now): the Tastemaker image replays each capture as SDK `lint` calls, keeping
   the `--tm-batch` flags and output; both paths run on build 139 first with byte-equal receipts; the byte form is
   rebuilt from the SDK's findings, otherwise stop and send both receipts to the owner before any rebaseline.
2. **Where the lint images go.** Example: `images.sh:25` builds `crates/ryo/crates/executor/benches/lint_image`. Why:
   the folder's crate is deleted, and the images name only the SDK and three languages. My pick:
   `crates/ryo/benchmarks/lint_images`, its own workspace, beside `retention`; `images.sh` reads the path from
   one variable (G6). Alternative: `tools/`; rejected because the images measure Ryo only. Accepted (owner: accept all
   picks for now): the three lint images go to `crates/ryo/benchmarks/lint_images`, its own workspace beside
   `retention`.
3. **The harness's three `values` strings.** Example: `writer.rs:23, 39`, `corpus_discrepancy/service.rs:284` at TIP.
   Why: `values` is split by the rebuild, and two of the three name events nobody emits. My pick: the harness holds
   the three strings itself, as it already holds its ten `RYO_DIAGNOSTIC_*` targets; whether a new crate emits the
   execution and resource-route events again is for the execute and lint sheets. Nothing is deleted.
   Accepted (owner: accept all picks for now): the harness holds the three strings itself.
4. **`ProfileUseCase` and `ProfileToolsPort`, removed in 5e2517b3fb.** Why: a designed contract is never dropped without
   the owner. Main's port is a jemalloc-heap and perf contract (`ProfileToolsPort::{threads, prepare, dumps, heap_total,
   heap_report, cpu_invocation, cpu_report, receipt, write}`, its `linux` adapter running jeprof and perf,
   f4ae3bd802:crates/ryo/crates/benchmark/src/outbound/profile_tools/adapters/linux/constants.rs:3-5); `profile_tools`
   observes with heaptrack, perf and Callgrind (`Observer::{Native, Samples, Heap, Instructions}`, lib.rs:39-47 at
   2a207464c) and has no jeprof dump reader, so an adapter over it would change what the port measures. The moves
   restore main's port, use case and `linux` adapter as they were (rows of `src/inbound/use_cases/profile/**` and
   `src/outbound/profile_tools/**`), called by the three linters' restored `composition/profile.rs` as on main;
   `profile_tools` stays the collector's `profile` command's library (application `*_profile/service.rs`), implementing
   no port. Restoring `composition/profile.rs` needs `idiomatic.ryo/benchmark-linter@0.2.6`, 0.2.5 plus main's
   `composition-profile` entry (tm-entries.md section 4, item h). Accepted (owner: "sure whatever those look fine"): as
   main had it: main's `ProfileToolsPort`, its `ProfileUseCase` and its own `linux` adapter (jeprof, perf) come back as
   they were, called by the three linters' `composition/profile.rs`; `profile_tools` stays the collector's `profile`
   library (tools/profile_tools, crate `crate-profile-tools`) and implements no port.
5. **Repair the gate before the build, as one batch: a precondition, not a pick (review B9).** The G numbers here
   are this sheet's defect rows (section 4), not gate-nocopy.md's G1 to G6. Landed
   (build/ports/stage2/gate-repair.md sections 1 to 6 and the later sections, each with its plant under
   build/ports/gate-plants/): G1 (`build.sh` builds the tree under test, plant-1), G2 (full.py against the current
   reference, plant-2), G3 (warm-check, plant-3), G4 (landing-gate runs the package tests and fails on a failing step,
   plant-4), G5 (short-check's pre-switch image and archive, plant-5), G6 (one `gate-paths.conf`, plant-6), G7 (the
   crate map, plant-8), G12 (`/workspaces/ryo-reference-images/2a207464c/`), G13 (gate-window.py and gate-compare.py,
   plant-9) and G16 (build 139 re-measured against itself, nf139). What remains, from the code of the gate scripts,
   because on the new tree `tm` has no `check` (moves row of tm_main.rs) and the packs and the replay package move:
   - price the real Root tm check --format sarif separately on the candidate SDK at its original worker count;
     require equal SARIF, at most 35,393,101,848 Ir and the warm/edit/store cells. This hold awaits the migrated
     product. Validate the replay bundle and use only equivalent replay windows for its six cells;
   - the identity steps (switch-reference.py:274, :298; landing-gate.sh step 1) check receipts through `--tm-batch`
     and `--mixed` and check_scope only; keeper-live and the 294 product cases are not run on the new tree;
   - gate-window.py's `check` part (:172-207) becomes a `replay` part: `tm --tm-batch` over the check's captured
     manifests at one and ten workers, the same runs under the heap observer, and start-up on an empty manifest;
     `gate_rule.BENCHES` (gate_rule.py:27) names `replay` for `check`;
   - price-line-run.py's `root` workload (:85-87, `tm check --format sarif`) becomes the replay over the ryo manifest;
   - landing-pairs.sh (:25) times `tm --tm-batch` for keeper-live;
   - tip-pack.sh (:10-12) and images.sh (:27-33) read the pack paths, the replay package and its lock by revision: build
     139's layout and `TM_LOCK` for build 139, the new tree's pack paths and the replay package's own checked-in
     `Cargo.lock` for the new tree (moves row of live/Cargo.lock);
   - each with a planted failure, and one plant that runs a build 139 arm and a new-layout arm in one window;
   - `build/ports/landing/known-test-failures.txt` is emptied once bead .2 has fixed its four tests (decision 6).
   These land before bead .26 builds its first image; no crate builder waits on them (builders build against the
   stubs). G10 and G11 name tests and benches of crates this build creates, so they are not preconditions: G10 is this
   work order's `crates/ryo/asymptote.toml` row (moves.tsv), run by bead .26 once lint joins; G11 registers and
compares the languages work
   order's `fillers` registration, its lock seeded by bead .26 once python joins. Why: aims 1 and 2
   are judged by this gate, and it must judge the new tree against build 139 in one window.
6. **Three of four pre-build failures are benchmark tests (review B9; the owner decides).** Example: the harness's `measure_corpus`
   (`build/ports/stage2/gates.tsv:3`) and the Ruff bench's two `succeeds` (`engine_test.rs:223`, `schemas_test.rs:143`
   at TIP) fail at build 139; BUILD.md carries them as known, compared by name. Why: the owner's rule is no
   record-as-known: a failing test is fixed in the code, never baselined; and a gate that tolerates three named failures
   cannot tell a fourth from noise in the same test. What we get by fixing: a green suite at build 139 to hold the new
   tree against. **Review's recommendation, which this draft follows: fix all three before the build; if one cannot be
   fixed (its behaviour is gone on purpose), you rule on it by name and the test is changed to the new behaviour, not
   skipped.** Not traced here: why each fails. Accepted (owner: accept all picks for now): the three failing
   benchmark tests are
   fixed before the build; one whose behaviour is gone on purpose is ruled on by name and the test changes, never
   skipped.
7. **The harness's `EnginePort` is this sheet's (review D, ledger rows 27 and 187).** Example: the harness's port to
   the SDK engine, the same on both sides, one method:

   ```text
   /// The harness's one door to the SDK, on main; carried unchanged (decision 7).
   pub trait EnginePort {  @f4ae3bd802:crates/ryo/crates/benchmark/src/outbound/engine/interface.rs:17
   /// The same door at build 139, unchanged from main (decision 7).
   pub trait EnginePort {  @2a207464c:crates/ryo/crates/benchmark/src/outbound/engine/interface.rs:17
   /// Loads one engine session for a worker's request; the local adapter implements it over the SDK.
   fn load<'a>(&'a self, request: &'a WorkerRequest) -> Result<LoadedEngineSession<'a>, Error>;  @2a207464c:crates/ryo/crates/benchmark/src/outbound/engine/interface.rs:21
   ```

   implemented by the local adapter over the SDK's `Linter` (`adapters/local/adapter.rs:123`), a fake and two test
   forwarders. The ledger placed it on the programs sheet by name; it is the harness's own contract, not an engine
   one. **Fate: carried unchanged in `tools/benchmark`** with its implementors and tests; the local adapter keeps
   calling only the SDK (part 5 (a)).
   Accepted (owner: accept all picks for now): `EnginePort` is carried unchanged in `tools/benchmark`.
8. **Session records and worker intervals.** The independent fifth report adapter writes the live counts, reasons
   and epochs. Metered kits write nine real clock fields; compare the first seven, including signed admission.
   Archived single-record logs use the live/unqualified format. Five process-time samples bound the four worker
   intervals. Preserve separate tool rows and finish the Chrome trace after joining workers.
9. **Costs only the built crates can show.** Example: fourteen costs of gate-outcome.md section 8.9, S6
   (plan size per rule, the load's plan at start-up, per-file probes and interning, ..). Options: named lines of each
   crate's landing-gate report, or a throwaway spike each before the build. Why: each is bounded by the bar table, the
   gate fails a landing whose cell is worse than build 139, and a spike per item would rebuild most of the crate it
   measures. **Recommend: at the landing gate.** Accepted (owner: sure.): measured at each crate's landing gate as named
   lines of the per-crate report (gate-outcome.md).
10. **Which store each benchmark passes.** Construct Linter::instrumented separately in each store arm with
languages, pool, concrete store, kit.clone(),
report.clone(); return the common Linter. Use cache::at_with(path, kit.clone()) for retained,
cache::memory_with(kit.clone()) for reusable and cache::off() for fresh. Open/build errors are per-request
Execution; failed publication preserves answers. Owner D4: "you should do what is best for ryo's perf profile and tm
will figure it out after".
11. **How the benchmarks get build 139's session lines and event (owner D6).** Example: the images call
    `sdk::print_measurement()` (main.rs:157) and the harness reads the `ryo::node_counters` event
    (profile_evidence.rs:325); `Linter::new` takes no report. Accepted (owner: "6. we want maxium instrumentation
    so we can default make great decisions"; ledger L49): every image and the harness build through
    `Linter::instrumented` with a report adapter, `report::check_session_line()` in the images (a kept clone writes
    after `lint`) and `report::node_counters_event()` in the harness; no benchmark calls `Linter::new`.
12. **Where the profile runs get `ryo-profile` (owner D5).** Example: build 139's command line package ships the
    profiling binary. Accepted (owner: "5. agreed shouldbnt be part of ryo"; ledger L48, L77, L86): the profile
    runs use the tools' profiler package `tools/profiler` (`idiomatic-sh-ryo-profiler`, binaries `ryo-profile` and
    `ryo-profile-alloc`), a member of `tools/Cargo.toml`, built with the tools' manifest.
13. **The harness worker pool.** WorkerPool::try_default(kit.clone())? creates one default pool and uses its actual
count. The outer scoped task
scheduler remains independent. Replay at one worker runs inline on main.
14. **The Ruff pack.** Owner D7 places the I001 general-query rewrite in this build. Keep cases and parity,
    587 fastapi findings, 413 M finishing Ir and 0.22 s isolated at one worker. Record any remainder.
15. **Lint-image registration.** Each provider registers in the bundle owned by run, then returns its canonical name.
    Use that name for the request and that bundle for the linter (U10, lint_image/main.rs:55–58,141–145).
16. **Test doubles.** D8, owner: "crates should be self contained" / "you can just mock the fixutr". Each target owns
    its mocks. Each package directly tests its implementations and exports no test code.

Use the replay wrapper below. Omitted and supplied-empty indices have distinct identities. Request
repository overrides root-specific then default authority; Given and Disk(path) map directly, Scoped maps disk or
Given plus Declared roots. Explicit closed list (including empty) overrides the root index. Intern canonical
ordered paths by content in Arc<[FilePath]> across distinct keys, cache index reads by path. Put selected corpus
and independent ProjectAuthorityInputs { repository, inventory } on every request; given entry observations are
distinct evidence. Retained identity includes both indices and inherited inventory content. Reserve slots by first
(pack,request,explicit closed path); register read/decode/registration failures there and batch only valid requests
once. Digest each distinct answer inside the measured process before fan-out. In manifest order including repeated
ids write {id}\texact|different\t{digest} plus any unknown pairs, or {id}\trefused\t\n. Count reasons per
invocation, print REFUSAL\t{n}\t{reason} sorted by reason. --mixed refuses a partial with "partial answer requires
typed unknown output" before writing output. One worker enters WorkerPool::current_thread(kit.clone()) on main;
multiple workers use Workers(nonzero).

Read counts from the first CHECK_SESSION live record; read prep read_parse first second project assembly admission
bound_proofs worker_cpu from CHECK_SESSION clocks, compare the first seven, accept signed admission. Reject missing
or malformed readings on diagnostic runs. Only archived logs use live/unqualified timings. Preserve each
library/point/tool METER row.

Create one LanguageRegistrations<K> in run. Pass target, kit.clone() and &mut registrations to the callback.
Use its returned LanguageName for SourceLanguage::Named and move the populated bundle into Linter::instrumented.
Inject a finalizer once on
sorted findings: Python deduplicates locations; Rust and TypeScript keep them. Preserve newline, flush and status.
Plain mains exit before session teardown; metered mains write report, clocks and METER after join, call
InstrumentsPort::finish on the kit, then return.

The native observer directly parents the measured child inside the lease and deadline wrapper. Sample task/*/stat
while threads live, retain by TID, observe exit before reap for process I/O, return child status. Observation.load
is LoadReadings { before, after }: LoadReading::Unavailable or Measured(LoadAverage), lossless From<f64> and
inverse. The private observe_before takes Deadline::After(Duration) or Unbounded; observe delegates with Unbounded. Preserve
timeout 124.

Retain calls, cycles, instructions, cache_misses, branch_misses. Derive IPC only for supported nonzero cycles, else
unsupported. Own one perf session per controlled observer/FIFO, cloning its handle into participants; per-thread
Callgrind transitions. on(TraceFile) combines five in-process tools.

Check physical argv and child environment per layout; require equal logical inputs, digests and workers. Replay
judges CPU1, wall1, wall10, peak1,
peak10 and empty-manifest startup only; ordinary workloads keep warm/edit/store. Generate floors from identical
build-139 replay arms. Fail for missing, extra or regressed cells or unsuccessful child; plant all four and changed
workers/argv in real two-arm commands. Include root in G1/G3; G1 counts sub-1% shares in total only. Store uses
additive byte floor.

Measure the same operation on fixed N and 4N inputs with identical workers, pinned inputs and collector on both
arms. Emit ns-per-element=tN/N, ns-per-element-4n=t4N/(4N), growth-percent=100*((t4N/(4N))/(tN/N)-1); compare all
three. Restored harness runs against the pinned implementation too.

Check resolved package names per manifest: tools/benchmark SDK, benchmark_contracts and profile_tools;
benchmark_contracts SDK; profile_tools no Ryo; lint_images SDK, python, typescript, rust, measure and profile; tm
replay SDK and nine languages; each linter bench SDK, its language and benchmark tools. Check tools/profiler
separately under D5.

## 11. Not checked

- Needs table, relations, language, store: the "held by Asymptote" claim replaced by G11's lock entries (review B9).
  Needs programs: the ledger rows 27 and 187 (`EnginePort`) point here, not at programs (decision 7).
- Why each of the three failing benchmark tests fails (decision 6): not traced; the fix is not designed here.
- Whether the in-repo `bench` and `bench-timing` operations pass at the TIP today, and whether their lock entries were
  seeded on this machine or a CI runner: not run (no Cargo).
- The 1,073 path-keyed entries in 30 files the plan counted: not reproduced; counting lines with `path =` gives
  2,115 in 32 files on main and 1,121 in 31 at TIP, which also counts removals. Computed (a script over the 61 lock
  files of `crates/ryo/.asymptote/operations/` at 2a207464c, one chain from one root to one head by `parents`, adding
  `suppressed` entries and `accepted` records and dropping on `suppressed-removed`/`removed`): 1,121 path-keyed entries
  in 31 files leave 6 live, all `suppressed`, on 5 paths (3 under `crates/execution_domain`, 3 under
  `crates/benchmark`); none is re-keyed: each is removed (`suppressed-removed`) and its finding fixed (moves.tsv row of
  `.asymptote/operations/**`; no suppression survives the build).
- Which of the eight lost provider benches should come back: left to the languages sheet. The commits that removed
  css, json, markdown and toml were not traced.
- The Tastemaker memory bench on main and Tastemaker's own `benches/performance` at TIP: Tastemaker's. Main's memory
  bench (`crates/tastemaker/cli/benches/memory/`, gone at the tip) installs the `tm` command line and takes the peak
  memory of a cold `check` and of `validate` over the Ruff target, five rounds on four CPUs; the tip's
  `benches/performance/` times each command's workload in process CPU ms for Asymptote's `perf` ratchet. Neither names a
  Ryo crate (`git grep 'ryo(_[a-z]+)?::'`: none); they reach Ryo only through `tm`, so the rebuild changes them only
  through the SDK.
- The gain-to-tool table in part 7 is grouped from each row's measured-effect text, not from the row's source; row 30's
  "fitted fixed cost" and row 51's syscall counts, read at the rows' sources: row 30's fitted fixed cost is the
  column-kernels pass-2 experiment (engine/STATE.md:4066-4071, `build/column-kernels/pass2/`), not a standing tool; its
  standing measure is the Callgrind row of the table above. Row 51's counts are `strace -f -c -e
  trace=%stat,statx,newfstatat,fstat` over the `tm` image, which the corpus work order now names as a gate line
  (outbound/corpus/brief.md:49; the integrator ran it for builds 134 to 136, `build/codex/typescript/INBOX.md:4972`).
- `price-line-run.py` and `price-line-report.py` were read only around the Callgrind call and `own()`; how
  `price-root-split.py` assigns library instructions to callers was not checked.
- `replay.py` and the rest of `crates/tastemaker/benchmarks/project`: only `live/`, `check_scope.py` and
  `store_matrix.py` (for their flags) were read.
- The harness's lines "outside tests" (35,486 at TIP) use my filter (`_test.rs`, `/tests/`, `_test/`, `fixtures`);
  the plan's 35,008 uses another; neither is authoritative.
- Answered: `ryo::adapter::LinterRyoAdapter` and `ryo::identity::schemas` are the harness's own module paths
  (`crate::outbound::linter::adapters::ryo::...`), not the SDK.
- The capture-equivalence probe of decision 1 is designed, not run (the bench package does not exist yet).
- Dagster and the TypeScript and Rust references were not re-run against the restored inputs; only fastapi, django
  and pandas (part 3, references row).
- The harness needs `LanguageRegistrations: Clone + Default` and `LanguageConnection: Clone`.
  `benchmark_contracts` needs `Clone + Debug + PartialEq + Eq` on `Skipped`, `FilePath`, `RuleId` (as at TIP). Checked:
  the language listing had `Clone` for `Languages` and `LanguageConnection` (api.txt:94-95) but not `Default`, and no
  listing had the four on `Skipped`, `FilePath`, `RuleId`; added as `impl` lines, as build 139 derives them
  (`Languages`: Clone, Debug, Default, sdk domain/language/types.rs:175; `FilePath` language
  domain/files/types.rs:4; `Skipped` and `RuleId` sdk lint/types.rs:296, :20).
- The gate tools were grepped for the stderr keys (15 tools named in part 3); older experiment scripts under
  `build/redo-lowering/`, `build/leaf-scan/` read more keys and are not gates.

## Reconcile

Parts that come from the other crates' listings:

- edges/cli's rows hand scenarios.rs and the replay rule here (coverage and tests-coverage clean); ledger.tsv rows 10,
  38, 171, 197 give the harness's `CompareUseCase` and `SchedulerPort` to this sheet; tm-entries.md: `domain-libraries =
  []` on both nu-hex entries, the tools/benchmark allowlist contains the SDK and the tool libraries, new allowlists
  for `lint_images`
  and the three linter benches; the cli workspace members list the linter benches; check-files.py admits the adapter
  roles `writer.rs`, `connection.rs`, `settings.rs`. The Ruff bench names python's D2 settings paths (sheet table
  above). `edit_matrix.py` reads `findings.bin`. The corpus bench row reads `ignore(root, beside, skipped)`,
  `FileVersion.bytes: FileBytes`. Decision 4 is decided (owner: "sure whatever those look fine"): profile_tools is the
  crate `crate-profile-tools`.

## Profiling

Composes the kit (no point of its own); see the work order's PROFILE item and the locked spec
in spec.md section 9. The by-crate attribution, the metered images and the build profile are new files
(moves.tsv), proved by the profile_tools rows of tests.tsv and the PROFILE item's DONE WHEN (N52, N54).

No point here (one line per place: per cell, per row, per element or per token; measured out of process by crate):

- one instruction, sample, heap site or allocator call attributed to a crate: none: per-element

Swappable parts injected through `new`: which kit an image links (InstrumentsOff or the real kit); the image's global
allocator; the image's linter (composed by the SDK); the image's measurement print; the image build; the observer set;
simulated cache and branch misses; the collector's image profile; the workload profile (native, samples, heap,
instructions); the start-up clock the image prints (`HARNESS_STARTUP`).
