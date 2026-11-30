# benchmarks: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.27 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.25 | the crate's build | open |

## 1. Purpose

The benchmarks measure Ryo: rule-by-rule parity with Ruff, Oxlint and Clippy, and the speed, memory, start-up and warm
figures of every cell of the bar table, each compared with build 139. They are not a Ryo crate and own no product
concept. They are kept apart from Ryo so that they call it only through the front door (the SDK and each language's
`linked()`), crossing in once per process: no benchmark names an engine crate, so moving engine code can never break a
measurement, and the same measurements judge the rebuild against build 139. At build 139 the work is the shared harness
`benchmark` (72,000 lines, 292 tests, plus `profile_tools` and `benchmark_contracts`), three linter benches (418 + 70 +
96 rules, 16,888 cases), four whole-run images (`vec`, `vec_ts`, `vec_rust` beside the executor, `tm` in Tastemaker), the
Asymptote locks and about twenty gate scripts in the evidence repository; eight internal Ryo names are reached by
benchmarks there, and none after the rebuild.

## 2. Scope

| In | Out |
|---|---|
| the harness `tools/benchmark` (binaries `benchmark-collector`, `benchmark-collector-heap`), `tools/benchmark_contracts`, `tools/profile_tools` | any Ryo crate's code (each crate's own micro-bench lives in its crate) |
| the lint images `vec`, `vec_ts`, `vec_rust` and their `*_metered` twins, in `crates/ryo/benchmarks/lint_images` | the Tastemaker product: it stays pinned to build 139's Ryo |
| the three linter benches under each language's `benchmarks/linters/` | the python and go provider benches (the languages work order) |
| the replay image `crates/tastemaker/benchmarks/project/live`: Tastemaker's captured calls replayed as SDK `lint` calls | judging a bar cell on a `*_metered` image |
| the Asymptote run templates and locks; the moved Ryo tests that read benchmark packs or Tastemaker rules | the 294 frozen Tastemaker cases (they stay with Tastemaker) |
| the gate's bar table and the scripts that measure it (evidence repository) | a measuring point of its own inside Ryo |

## 3. Definitions

| Term | Meaning |
|---|---|
| parity | each rule's findings against its cases and against the pinned reference linter, scored the same way. |
| bar table | every gate cell: CPU and peak memory at one and ten workers, start-up, warm, one edit and store size, per workload. |
| build 139 | the perf branch tip, commit 2a207464c; its images at `/workspaces/ryo-reference-images/2a207464c/` are the reference. |
| NF | a cell's noise floor: the gap between build 139's medians in two copies of itself, raised on a timing cell to the narrower copy's pass spread. |
| nf139 | the noise-floor window: build 139's images measured against a second copy of themselves. |
| image | a release binary that runs one linter request end to end through the SDK (`vec`, `vec_ts`, `vec_rust`) or replays Tastemaker's calls (`tm`). |
| `*_metered` image | an image that passes the real measuring adapter (`ryo_profile`'s `factory::on()`); for diagnosis, never a judged cell. |
| `CHECK_SESSION live` | the stderr line an image prints with its count keys and seven phase clocks; the gate scripts read it by name. |
| the kit | the injected measuring adapter `ryo_measure::Instruments`; `InstrumentsOff` in every judged image. |
| receipt | a digest of an image's answers, compared byte for byte before any timing comparison. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| sdk, python, typescript, rust (the replay image and the harness's moved Ryo tests: all nine languages), measure (the `*_metered` images' `CountingAllocator`), profile (the `*_metered` images' real kit) | build 139's lock, unchanged; divan for the harness bench | Asymptote, the gate scripts (`short-check.sh`, `landing-gate.sh`, `window-nine.sh`, `gate-window.py`, `price-line-run.py`, `three-scores.py`) | request (one `lint` call); the images once per process |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
// The benchmarks offer nothing to Ryo; what is fixed is how each one is run. The process contracts (command lines,
// stderr keys, the tracing event) are listed in the table below this block; the gate scripts read each by name.
```

| Process contract (unchanged in name and meaning) | Read by |
|---|---|
| `vec\|vec_ts\|vec_rust [--retain-findings] PACK REQUEST OUTPUT`: findings JSONL out | price.py, quiet-nine.py, window-warm.py |
| `tm check --format sarif` | keeper-live.py (every check cell) |
| `tm --tm-batch MANIFEST OUT [--workers N]`; `--mixed PACK REQUEST OUT` | full.py, switch-reference.py, startup-nine.py, check_scope.py |
| `tm --tm-batch-retained ROOT MANIFEST OUT` | store_matrix.py only (no gate) |
| stderr `CHECK_SESSION live`: calls, requests, failed_calls and the seven clocks prep, admission, read_parse, first, second, project, assembly | full.py:43-44 (asserts all seven), profile_evidence.rs (fails on a missing clock), measure.py |
| stderr `HARNESS_STARTUP`, `UNANSWERED`, `ADMISSION_EPOCH`, `TM_ROUND_COUNTS` | printed where lint can count them |
| tracing target `ryo::node_counters`, event `run`, fields runs, nodes | profile_evidence.rs, writer.rs |
| `benchmark-collector bench <pack>` and `benchmark-collector profile <target>` | Asymptote |

### 5.2 Ports (what the crate needs or implements)

```rust
// What a benchmark may call in Ryo: the SDK and each language's `linked()`, nothing else.

/// Builds a linter over the linked languages, a worker pool and a cache; the plain images and the harness's local
/// engine adapter call it. Takes what the edge composes; returns the linter. Never fails.
pub fn ryo::linter::Linter::new(languages: Languages, pool: WorkerPool, cache: Cache) -> Linter;

/// Builds a linter that also takes a measuring adapter and a report adapter; only the `*_metered` images (with
/// `ryo_profile`'s `factory::on()`) and the replay image (with `InstrumentsOff`) call it.
pub fn ryo::linter::Linter::instrumented(languages: Languages, pool: WorkerPool, cache: Cache, kit: I, report: R) -> Linter;

/// Lints a batch of requests, one report or error per request, in order; the one call each image makes per request.
pub fn ryo::linter::Linter::lint(&self, requests: Vec<LintRequest>) -> Vec<Result<LintReport, LintError>>;

/// Each language's connection, as at build 139 (`linked_with_settings(..)` where the bench sets parser settings).
pub fn linked() -> LanguageConnection;

// The harness keeps its own hex surface (39 public traits with `ProfileUseCase` and `ProfileToolsPort` restored);
// its `EnginePort`, its one door to the SDK, is carried unchanged (decision 7).
```

### 5.3 Factories (how an edge builds it)

```rust
// Each image is its own [[bin]] whose `main` composes the linter; there is no cargo feature that picks a tool.

/// The plain images' composition: `Linter::new(languages, WorkerPool::from(Workers(n)), cache)`, where the cache is
/// `cache::off()`, or `cache::at(root.join(".ryo_cache"))` for `--retain-findings`; the global allocator is Jemalloc.
fn main();
```

### 5.4 Key types

```rust
// The benchmarks define no type in Ryo's tree. The harness's own types (its contracts in tools/benchmark_contracts)
// keep their build 139 shapes, renamed only where the SDK renamed what they wrap (sheet part 5 (e)).
```

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-BENCHMARKS-1 | Parity MUST be each rule's findings against its cases and against the pinned reference linter, scored the same way (Ruff from its frozen case file, Oxlint and Clippy from the packs' own cases). | scenarios `Finding order does not change agreement`, `A duplicate finding is significant`, `Both contestants agree`, `A language bench passes when every default passes and writes only the deterministic measures of the worker's document` |
| REQ-BENCHMARKS-2 | Each bar cell (CPU and peak memory on one and ten workers, start-up, warm and one-edit, for django, pandas, fastapi, dagster, hono, vite, ripgrep, clap and the Tastemaker check) MUST be measured through the same process and the same command line as build 139. | test `bar_cells_run_build_139s_command_lines` |
| REQ-BENCHMARKS-3 | Every benchmark MUST call Ryo only through the SDK and a language's `linked()`, crossing in once per process; none MAY name an engine crate. | `internal-package-allowlist` on every benchmark manifest; the front-door greps (brief section 5) |
| REQ-BENCHMARKS-4 | Measuring MUST cost no more than at build 139: clocks are read per file and phase, never per step, and any digest is computed after the timed run. | test `clocks_read_per_file_and_phase_only` |
| REQ-BENCHMARKS-5 | The reference findings, pinned images and frozen pack MUST be checked by digest before any comparison, and the gate MUST fail, never warn, on a changed answer or a cell worse than build 139 beyond its noise floor. | scenarios `Mutated workload loses certification`, `Certified workload changed`; tests `gate_G2_planted_failure`, `gate_G13_planted_failure` |

## 7. Behaviour

```gherkin
Feature: the gate against build 139

  Scenario: a changed answer
    Given the twelve workloads and their reference findings
    When short-check runs on the new tree and one finding differs
    Then the step is red and the gate fails

  Scenario: a cell worse than build 139
    Given build 139 and the new images measured in one quiet window, three passes each
    When a judged cell's median is above build 139's median times one plus its noise floor
    Then gate-compare exits 1 and the cell FAILs

  Scenario: a noisy window
    Given a window whose build 139 pass spread on a cell is more than twice its nf139 spread
    When gate-compare reads that cell
    Then it exits 2 and the window is run again

  Scenario: a changed reference
    Given a reference image or the frozen pack whose digest no longer matches
    When any comparison starts
    Then it stops before measuring

Feature: front door only

  Scenario: a benchmark manifest names an engine crate
    Given a benchmark Cargo.toml that lists an engine crate
    When Tastemaker checks the manifest
    Then internal-package-allowlist fails it

Feature: measuring images

  Scenario: a plain image
    When `vec` runs a request
    Then it passes InstrumentsOff, prints its CHECK_SESSION live line, and prints no CHECK_SESSION clocks line

  Scenario: a metered image
    When `vec_metered` runs the same request
    Then it prints the CHECK_SESSION clocks line with build 139's clock keys and one METER row per point
    And no gate cell reads it

Feature: the replay image

  Scenario: byte-equal receipts through the SDK
    Given a captured Tastemaker manifest replayed on build 139
    When it is replayed through the SDK as lint calls
    Then the receipts equal the executor path's receipts byte for byte
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| perf row 57: each linter image ends without dropping its session (fastapi one core -141.4 M instructions, -0.74%) | `exit_process` in lint_images/main.rs (main.rs:209 at build 139), moved as is | lint's promise that every kept record is on disk before `lint` returns |
| perf row 37: the binary picks the allocator | `allocator.rs` in the images and the replay image | none |
| every live row's measurement | quiet-nine.py, startup-nine.py, window-warm.py, the `CHECK_SESSION` counters, price-line-run.py (brief item 7) | the process contracts of section 5.1, unchanged |

| Mechanism it must not change | Why |
|---|---|
| clocks read per file and phase, never per step (row 42), at build 139's places | every cell would move by the clocks' cost and lose its comparison with build 139 |
| the replay's digest computed after the timed run | it stays outside every timed cell (row 17's rounds kept) |
| M45: the Tastemaker image replays through the SDK | the replay image links no Tastemaker product code |
| the seven `CHECK_SESSION live` clock names and meanings | the per-phase comparison with build 139 (decision 8) |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| every judged bar cell (brief section 2) | build 139's median, re-measured in the same window | median(new) <= median(b139) x (1 + NF); store: + NF bytes |
| G1 instructions per crate and total | Callgrind on fastapi, dagster, hono, ripgrep, root | +0.2% or less |
| G3 allocator calls | `price-malloc-calls.py` | +0.5% or less |
| parity scores | Ruff 12,770 of 13,167; Oxlint 2,644 of 2,687; Clippy 1,015 of 1,015 | unchanged |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `Linter::new` | languages, `WorkerPool::from(Workers(n))`, `cache::off()` or `cache::at(..)` | each plain image's `main`; the harness's local engine adapter |
| `Linter::instrumented` | the same, plus `ryo_profile::outbound::instruments::factory::on()` and `report::check_session_line()` | each `*_metered` image's `main` |
| `Linter::instrumented` | the same, plus `InstrumentsOff::new()` and a report adapter, per capture round | the replay image |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| an engine crate's type or service | the SDK composes it behind `Linter` |
| a real measuring tool in a plain image's `main` or in the `ryo` binary | only the `*_metered` images pass `factory::on()` |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| F1 the lint images' `bench-hooks` feature and `sdk::print_measurement()` | the `report::check_session_line()` adapter, written where build 139 called `print_measurement()` |
| F5 `Cache::{None, At}` in the images | `cache::off()`, `cache::at(root.join(".ryo_cache"))` for `--retain-findings` |
| F13 the collector's `heap-profile` cargo feature | a second binary, `benchmark-collector-heap` (system allocator), built by `--bin` |
| F16 the harness's `fixtures = ["ryo/fixtures"]` | gone; the harness keeps its own `fixtures = []` |
| the lint images' `metered` feature and `RYO_INSTRUMENTS` | the `*_metered` images are their own `[[bin]]`s; `vec_metered` passes `InstrumentsOnAdapter` |

| Measuring point | Where | Rows in / out |
|---|---|---|
| none | the benchmarks are the measuring side: they read the SDK's and the engine crates' points through the images and attribute every observer by crate (`--by-crate`) | no |

Places with deliberately no point: one instruction, sample, heap site or allocator call attributed to a crate (per
element).

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | How the `tm` image replays once the executor goes | replay each capture as SDK `lint` calls, keeping the `--tm-batch` flags and output; both paths run on build 139 first with byte-equal receipts; the byte form is rebuilt from the SDK's findings, else the receipts are re-taken once as one recorded change | Accepted | the executor's own driver is deleted; the gate must keep comparing receipts |
| 2 | Where the three lint images go | `crates/ryo/benchmarks/lint_images`, its own workspace beside `retention`; the build script reads the path from one place | Accepted | their crate is deleted; one place keeps the image build stable |
| 3 | The harness's three `values` strings | the harness holds them itself | Accepted | it already holds its own ten; `values` goes |
| 4 | `ProfileUseCase` and `ProfileToolsPort` | restored as main had them (main's `linux` adapter, jeprof and perf, called by the three linters' `composition/profile.rs`); `profile_tools` stays the collector's `profile` library and implements no port | Accepted | a designed contract is never dropped; an adapter over `profile_tools` would change what the port measures |
| 5 | Repair the gate before the build | retire G1 and G3; fix G2, G4, G5, G6, G7, G10, G11, G13 with one planted failure each; copy build 139's images; re-take build 139's cells | Precondition | the gate judges aims 1 and 2 and could pass a broken tree |
| 6 | The three tests failing at build 139 | fixed before the build; one whose behaviour is gone on purpose is ruled on by name and the test changes, never skipped | Accepted | no record-as-known |
| 7 | The harness's `EnginePort` | carried unchanged in `tools/benchmark` | Accepted | it is the harness's one door to the SDK |
| 8 | The seven phase clocks of `CHECK_SESSION live` | the seven names are kept, each mapped to the new phases; the plain images print them as `0`, the `*_metered` images print the readings | Accepted | the per-phase comparison with build 139 survives |
| 9 | Fourteen costs only the built crates can show | measured at each crate's landing gate as named lines of its report | Accepted | each is bounded by the bar table; a spike per item would rebuild most of the crate |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| the replay image's byte-equal probe (decision 1) | builder | designed, not run: the bench package does not exist yet |
| dagster and the TypeScript and Rust references against the restored inputs | integrator | only fastapi, django and pandas were re-run |
| why each of the three failing tests fails (decision 6) | builder | not traced; the fix is not designed here |
