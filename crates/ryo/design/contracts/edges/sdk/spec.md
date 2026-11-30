# edges/sdk: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.25 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.23 | the crate's build | open |

## 1. Purpose

`edges/sdk` (package `idiomatic-sh-ryo-sdk`, library `ryo`) owns the composed calls a user of Ryo makes: Tastemaker, the
lint images and the benchmarks. It builds every port and use case once in `Linter::new` (or per call for the two query
calls), wires them together and hands each call to the crate that does the work. It owns no behaviour: it does not lint,
validate, parse, keep, list files or schedule. It is its own crate because an edge is where the product's surface meets
its wiring ("the edge owned by the sdk composes"), and every name a user writes is re-exported here from its one owner.

## 2. Scope

| In | Out |
|---|---|
| `Linter` with two calls, `new` and `lint` (and `instrumented`, `new` with the caller's kit) | linting, admission, the call cache, the file walk (inbound/lint, outbound/corpus, outbound/cache) |
| the caller's choices: `WorkerPool`, `Workers`, the kept-run adapter (`cache::off`, `cache::at`), the session report (`report::off`, `report::check_session_line`) | the query language, the plan, validity (domain/ryoql, domain/plan, inbound/validate) |
| `query::run` and `query::validate`, each composed once per call | scheduling (outbound/scheduler); the store (outbound/store) |
| `RunError`, the only error defined here | the language-author surface (outbound/language) |
| re-exporting every other public name from its owner (94 lines) | the command line, which composes inbound/lint itself (edges/cli) |
| the composition and its two measuring points | any SDK copy of a lower crate's type |

## 3. Definitions

| Term | Meaning |
|---|---|
| edge | a crate at the outside of the hex map that composes the others and is the product's surface (PATTERN.md section 4). |
| composition | building every service and adapter once and handing each to the crate that uses it. |
| re-export | `pub use ryo::<resource>::<Name> = <owner>::<Name>`: the SDK defines nothing it re-exports. |
| kept run | what the cache keeps between runs, behind lint's `KeptRunPort`. |
| session report | the measurement lines build 139 printed after a run, behind lint's `SessionReportPort`. |
| marker type | a private unit struct that fills an environment trait (`ScanEnv`, `LintEnv`, ...) with concrete types. |
| the kit | the injected measuring adapter `K: ryo_measure::instruments::interface::Instruments`; `InstrumentsOff` in `new`. |
| round | one `Linter::lint` call over a list of requests, spread over the workers. |
| build 139 | the perf branch tip, commit 2a207464c, the reference the gate compares against. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| lint, validate, programs, ryoql, plan, operators, relations, table, tree, screen, execute, project, language, store, cache, corpus, scheduler, measure | thiserror | Tastemaker, the lint images, the benchmark tool | request |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
// ryo::linter: the linter, two calls (owner: "i want to extrmeleyu limit the methodd we can call on it")
impl Linter {
    pub fn new<C: ryo_lint::KeptRunPort + 'static>(languages: Languages, pool: WorkerPool, kept: C) -> Self;
    pub fn instrumented<C: ryo_lint::KeptRunPort + 'static, K: Instruments, R: ryo_lint::SessionReportPort + 'static>(
        languages: Languages, pool: WorkerPool, kept: C, kit: K, report: R) -> Self;
    pub fn lint(&self, requests: Vec<LintRequest>) -> Vec<Result<LintReport, LintError>>;
}
// ryo::query: each composed once per call
pub fn run(languages: Languages, pool: &WorkerPool, memory: MemoryBudget, request: RunRequest)
    -> Result<RunReport, RunError>;
pub fn validate(languages: &Languages, request: ValidateRequest) -> Result<ValidateReport, ValidateError>;
```

### 5.2 Ports (what the crate needs or implements)

```rust
// None public. Privately the crate implements lint's RefusalPort (SdkRefusal, over the composed
// ValidateUseCaseImpl) and fills the environments SyntaxEnv, CheckEnv, LowerEnv, LoadEnv, BindEnv,
// ScanEnv, LintEnv and CrossFileEnv, each with one private marker type.
```

### 5.3 Factories (how an edge builds it)

```rust
// The caller's choices: the only factories here, each answering a lower crate's port.
pub fn cache::off() -> impl ryo_lint::KeptRunPort;
pub fn cache::at(directory: std::path::PathBuf) -> impl ryo_lint::KeptRunPort;
pub fn report::off() -> impl ryo_lint::SessionReportPort;
pub fn report::check_session_line() -> ryo_lint::outbound::session_report::adapters::check_session_line::adapter::CheckSessionLineAdapter;
impl From<Workers> for WorkerPool;                       // start our own pool of this size
impl WorkerPool {
    pub fn over(scheduler: Arc<dyn ryo_scheduler::SchedulerPort>, workers: ryo_scheduler::WorkerCount) -> Self; // the caller's pool
}
```

### 5.4 Key types

```rust
pub struct Linter;                                       // opaque; Send + Sync; Debug hand-written
pub struct WorkerPool;                                   // opaque: a scheduler and its worker count
pub struct Workers(pub core::num::NonZeroUsize);
#[non_exhaustive]
pub enum RunError {
    Evaluate { reason: Message },
    Io { what: Port, reason: ReadFailure },
    Language { reason: Message },
    MemoryBudgetExceeded { used: MemoryBytes, budget: MemoryBytes, plans: Vec<RuleId> },
    PathNotText { path: std::path::PathBuf },
    Query { reason: Message },
    TooLarge { size: FileSize, budget: FileSize },
}
// Re-exported from their owners (94 lines), for example:
pub use ryo::linter::LintRequest = ryo_lint::LintRequest;
pub use ryo::query::ValidateError = ryo_validate::ValidateError;
pub use ryo::linter::Languages = ryo_language::Languages;
```

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-SDK-1 | `Linter` MUST offer the calls `new`, `instrumented` and `lint` only; a further method fails a compile check. | listing check; test asserting no third call |
| REQ-SDK-2 | `new` MUST build every part once, and `lint` MUST be one call into `LintUseCase::lint`; nothing crosses the SDK per file, row or cell. | crossing test (one crossing per call) |
| REQ-SDK-3 | When `lint` returns, everything the kept run holds MUST be on disk, so a host may skip dropping the linter or exit at once. | the carried "on disk before it returns" end-to-end test |
| REQ-SDK-4 | The SDK MUST define no copy of a lower crate's type; every type a user writes is its owner's, re-exported. | listing check; check-types.py; validate's neutral refusal cases |
| REQ-SDK-5 | The caller MUST pick the kept run and the pool; no crate below may, and the SDK MUST name no allocator and keep no state. | test through a fake scheduler with `WorkerPool::over`; `lint(vec![])` does no work |
| REQ-SDK-6 | `Linter` and `WorkerPool` MUST be `Send + Sync`. | compile-time assertion test |
| REQ-SDK-7 | A refused rule MUST be worded where build 139 words it: lint asks the SDK's validate through `RefusalPort`, only for a rule it refuses; a spanned refusal is `LintError::Rule`, anything else `Unrunnable`. | test: a refused rule answered with validate's reason |

## 7. Behaviour

```gherkin
Feature: the linter

  Scenario: one round
    Given a Linter built once with new(languages, pool, cache::off())
    When lint is called with two requests
    Then it answers two results, in request order
    And LintUseCase::lint is called exactly once

  Scenario: an empty round does no work
    When lint is called with an empty list
    Then it answers an empty list and no part is called

  Scenario: on disk before it returns
    Given a Linter built with cache::at(directory)
    When lint returns
    Then everything the kept run holds is in the directory
    And the host may forget the Linter without losing it

  Scenario: a refused rule
    Given a rule whose query the executor refuses
    When lint is called
    Then lint asks the SDK's validate through RefusalPort
    And a spanned refusal answers LintError::Rule
    And any other refusal answers Unrunnable

  Scenario: the caller's own pool
    Given a fake scheduler handed in with WorkerPool::over
    When lint is called
    Then every job runs on that scheduler

  Scenario: measuring is off by default
    Given a Linter built with new
    Then the kit is InstrumentsOff and the session report is report::off()
    When the Linter is built with instrumented(.., kit, report)
    Then the points sdk.linter.new and sdk.linter.lint are entered on that kit

Feature: the query calls

  Scenario: validate one query
    When query::validate is called with a query
    Then the answer is the validate crate's ValidateReport or ValidateError, re-exported unchanged

  Scenario: run one query
    When query::run is called with a request over a project
    Then it composes the lint parts once for this call and answers a RunReport
    And a failure is one of RunError's seven variants
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| row 2: the kept store holds only what the cache keeps (product check 52.4 s and 291 MB before plain composition) | the kept-run adapter chosen by the caller, built once in `new` | `C: KeptRunPort`; no plan or frontier column crosses the SDK |
| row 17: the Tastemaker check submits its calls in rounds (29.013 to 25.541 CPU-s) | `Linter::lint(Vec<LintRequest>)`, one call into `LintUseCase::lint(Vec<..>)` | the refusal worded through `RefusalPort`, not after the call |
| row 37: allocator swap and per-worker pools (-14 to -17%) | the SDK names no allocator; the pools are the store's, opened per job on the job's thread | `Stores::new` once in `new` |
| row 52: plain composition; teardown skipped by forgetting the services (CPU 52.4 to 29.7 s; store 291 MB to 2,477,287 bytes) | "on disk before it returns"; no `Drop` of the SDK does work | REQ-SDK-3 |
| row 54: per-worker pool budget (peak down 7 to 10% at ten workers) | lint opens a worker store in each job with the workers active in it | `Stores::new` once in `new` |
| rows 6, 10: one admission per pack; request keys once per rule text | admission and the call cache are lint's and the cache's; the SDK hashes and admits nothing | composition only |
| row 13 (parked): frozen prepared set shared by workers | the prepared set is lint's | `Linter: Send + Sync` |

| Mechanism it must not change | Why |
|---|---|
| one call per round into lint | rows 17 and 52 |
| the kept run is on disk when `lint` returns | row 52: hosts forget the linter or exit |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| instructions in `ryo::` (composition and the two points) | build 139's SDK functions | +0.2% or less, with `InstrumentsOff` |
| the lint images and the Tastemaker check, end to end | bar table | no cell worse than build 139 beyond its noise floor (gate-outcome.md) |
| findings on all twelve workloads | build 139's findings | identical |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `Linter::new` | `Languages`, `WorkerPool`, `C: ryo_lint::KeptRunPort` | Tastemaker, the lint images, the benchmark tool |
| `Linter::instrumented` | as `new`, plus `K: Instruments` and `R: ryo_lint::SessionReportPort` | the metered images, any user who depends on `ryo_profile` |
| `WorkerPool::over` | `Arc<dyn ryo_scheduler::SchedulerPort>`, `WorkerCount` | Tastemaker (`rayon_over(pool)` in its own composition) |
| `From<Workers> for WorkerPool` | `Workers` | the lint images |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| an allocator, a global or static, a clock, a real measuring tool, a language | the caller's `Languages`, pool, kept run, kit and report |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| `Cache { None, At(PathBuf) }` mode enum (flags-audit F5) | `cache::off()` / `cache::at(path)` passed to `new` as `C: KeptRunPort` |
| `bench-hooks` feature and `print_measurement` (flags-audit F1) | `report::off()` / `report::check_session_line()` passed to `instrumented` as `R: SessionReportPort` |
| `From<Arc<rayon::ThreadPool>> for WorkerPool` | `WorkerPool::over(Arc<dyn SchedulerPort>, WorkerCount)` |

| Measuring point | Where | Rows in / out |
|---|---|---|
| `sdk.linter.new` (`SdkPoint::LinterNew`) | around the composition in `Linter::new` and `Linter::instrumented` | no |
| `sdk.linter.lint` (`SdkPoint::LinterLint`) | around `Linter::lint` | in: requests; out: reports |

`SdkPoint` is private (`src/domain/wiring/types.rs`, with `From<SdkPoint> for ryo_measure::PointName`). Places with
deliberately no point: none; one report's findings mapped per row is lint's `Decode`. The query calls take no kit.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Re-export the lower crates' types, or keep SDK copies kept in step by about 700 lines of mapping? | Re-export; the mapping code goes. A change in `lint` is an SDK version change. | Accepted | one definition per concept |
| 2 | Keep `From<Arc<rayon::ThreadPool>> for WorkerPool`? | Dropped; `WorkerPool::over(Arc<dyn SchedulerPort>, WorkerCount)` added; Tastemaker builds `rayon_over(pool)` itself. | Accepted | no `rayon` type in the public API; still one pool in one process |
| 3 | The corpus is per request | Lint takes a corpus factory, called per request. | Settled | review B7 |
| 4 | What `ryo::languages` keeps | Three names (`LanguageConnection`, `LanguageName`, `Recognition`) plus `SourcePath` and `PrimaryFileRole`, which the benchmarks write; `reads` and `skipped` become methods of the language crate's `Languages`. | Accepted | the author surface moves to the language crate |
| 5 | One home for query text and the checked names | ryoql defines `RyoQlQuery` and the catalog types; plan's `RuleId` and corpus' `Glob` get private fields with checked construction. | Accepted | one definition per concept |
| 6 | Eight public names (`ColumnName`, `CellKind`, `RowCount`, `ByteSpan`, ...) belong to `table` | They stay in `table`; never SDK copies. | Accepted | the table contract passed its measurement |
| 7 | A user cannot build a `LintRequest` without lower names such as `RuleId` | The rule is widened: an edge may also re-export the types an inbound request or report names. | Accepted | a request must be buildable from the SDK alone |
| 8 | Do the five `ryo::languages` names stay a resource of their own? | Folded into `ryo::linter` beside `Languages`; `src/resources/languages.rs` goes; today's `ryo::languages::*` paths change. | Accepted | a file of only re-exports is what `hollow-artifacts` refuses |
| 9 | Checklist A2 (one trait per use case) for an edge | A2 reads "entry" for an edge: the SDK's use cases are plain functions (`Linter::new`, `Linter::lint`, `query::run`, `query::validate`). | Accepted | no trait to import to call `lint` |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| The tracing target `"ryo::node_counters"` (`runs`, `nodes`) is a string contract between inbound/lint and the benchmark's evidence reader that no type holds | inbound/lint, benchmarks | it must be named on both their pages |
| How `edges-apart` passes today while the command line depends on the SDK | edges/cli | not checked; after the build the command line composes inbound/lint and drops the SDK |
