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
| the caller's choices: `WorkerPool`, `Workers`, the store (`cache::off`, `cache::memory`, `cache::at`, each a `cache::KeptRun`), the session report (`report::off`, `report::check_session_line`, `report::node_counters_event`) | the query language, the plan, validity (domain/ryoql, domain/plan, inbound/validate) |
| `query::run` and `query::validate`, each composed once per call | scheduling (outbound/scheduler); the store (outbound/store) |
| the walk's skip of the store's own directory (`KeptRun::skipped`, build 139's `store_skip`) | the language-author surface (outbound/language) |
| re-exporting every public name a caller writes from its owner (106 lines, `RunError` among them) | the command line, which composes inbound/lint itself (edges/cli) |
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
| lint, validate, programs, ryoql, plan, operators, relations, table, tree, screen, execute, project, language, store, cache, corpus, scheduler, measure | none | Tastemaker, the lint images, the benchmark tool | request |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
impl Linter {
    /// Builds and wires every part of the linter once: rules, screens, scan, cross-file, corpus, store, pool.
    /// Takes the linked languages, the pool and the store (`cache::off()`, `cache::memory()` or `cache::at(path)?`);
    /// measures nothing (`InstrumentsOff`, `report::off()`). Called once per process.
    pub fn new<C: cache::KeptRun + 'static>(languages: Languages, pool: WorkerPool, cache: C) -> Self;
    /// As `new`, with the caller's measuring kit and session report (owner D6: "we want maxium instrumentation so
    /// we can default make great decisions"): the metered images, the benchmark harness, a user of `ryo_profile`.
    /// `K` is `'static` through `Instruments` itself. Called once per process.
    pub fn instrumented<C: cache::KeptRun + 'static, K: Instruments, R: ryo_lint::SessionReportPort + 'static>(languages: Languages, pool: WorkerPool, cache: C, kit: K, report: R) -> Self;
    /// Lints every request of one round; answers one report or one refusal per request, in request order. An empty
    /// round answers at once; any other is one call into the lint use case, measured at `sdk.linter.lint`. What
    /// `cache::at`'s store keeps is on disk when it returns.
    pub fn lint(&self, requests: Vec<LintRequest>) -> Vec<Result<LintReport, LintError>>;
}
/// Runs one query over a project and answers the finished table, held to `memory`; composes the lint parts once
/// for this call, keeping nothing (`cache::off()`), the cross-file budget lint's resident memory. Fails with lint's
/// `RunError` (`RunError::from_lint`) when the query, a port or the budget refuses. Called once per `query run`.
pub fn run(languages: Languages, pool: &WorkerPool, memory: MemoryBudget, request: RunRequest)
    -> Result<RunReport, RunError>;
/// Validates one query: what it reads and uses, or why and where it is refused (the validate crate's types,
/// re-exported). Composes validate once for this call.
pub fn validate(languages: &Languages, request: ValidateRequest) -> Result<ValidateReport, ValidateError>;
```

### 5.2 Ports (what the crate needs or implements)

```rust
/// What `Linter::new` needs of the caller's store: lint's kept-run port, and the directories a walk of a root leaves
/// out for that store (build 139 read the cache directory from `Cache::At`, sdk walk.rs:31-36). The three `cache::`
/// adapters implement it; one path, no branch on which was passed.
pub trait cache::KeptRun: ryo_lint::KeptRunPort {
    /// The skip for `root`: `cache::at`'s directory when it is beneath the root (`store_skip`), none for the others.
    fn skipped(&self, root: &ryo_language::RootPath) -> ryo_corpus::SkippedDirectories;
}
// Privately the crate implements lint's RefusalPort (SdkRefusal, over the composed ValidateUseCaseImpl), lint's
// LintUseCase (Measured, the point around `lint`) and fills the environments SyntaxEnv, CheckEnv, LowerEnv, LoadEnv,
// BindEnv, ScanEnv, CrossFileEnv and LintEnv, each with one private marker type generic over the kit.
```

### 5.3 Factories (how an edge builds it)

```rust
/// The store that keeps nothing: lint's `kept_run::factory::off()`, no key made, no read. A one-call process
/// passes it; `query::run` composes it.
pub fn cache::off() -> impl cache::KeptRun;
/// The store that reuses within the process: lint's `kept_run::factory::cached` over the cache's `memory`. A
/// linter called again passes it (build 139's `Cache::None` on such a linter, owner D4).
pub fn cache::memory() -> impl cache::KeptRun;
/// The store on disk: lint's `kept_run::factory::cached` over the cache's `file`, the build identity the cache's
/// `running_build()`. A build that cannot be identified is answered here, where the store is composed.
pub fn cache::at(directory: std::path::PathBuf) -> Result<impl cache::KeptRun, CacheError>;
/// The session report that writes nothing; what `Linter::new` passes.
pub fn report::off() -> impl ryo_lint::SessionReportPort;
/// The session report that writes build 139's `CHECK_SESSION live` lines; the lint images pass it to
/// `instrumented`, keep a clone (its `Clone` shares the tally) and call its `write` after the run.
pub fn report::check_session_line() -> ryo_lint::outbound::session_report::adapters::check_session_line::adapter::CheckSessionLineAdapter;
/// The session report that emits build 139's `ryo::node_counters` event; the benchmark harness passes it.
pub fn report::node_counters_event() -> impl ryo_lint::SessionReportPort;
/// Starts our own pool of the asked size, capped by the machine's count as build 139's `build_pool` does.
impl From<Workers> for WorkerPool;
impl WorkerPool {
    /// Holds a pool the caller built (Tastemaker builds `rayon_over(pool, kit)`); builds nothing.
    pub fn over(scheduler: Arc<dyn ryo_scheduler::SchedulerPort>, workers: ryo_scheduler::WorkerCount) -> Self;
}
```

### 5.4 Key types

```rust
/// The composed linter; holds one `Box<dyn LintUseCase>` over the private `Measured<U, K>`, which carries the kit
/// to the `sdk.linter.lint` point without a generic `Linter`. `Send + Sync`; `Debug` written by hand.
pub struct Linter;
/// A scheduler and its worker count, opaque; the caller's choice, never a crate below's.
pub struct WorkerPool;
/// How many workers to start.
pub struct Workers(pub core::num::NonZeroUsize);
/// Why `query::run` failed: lint's, with build 139's seven cases and texts (ledger L54).
pub use ryo::query::RunError = ryo_lint::RunError;
/// Every other name a user writes is re-exported from its one owner (106 lines), for example lint's request.
pub use ryo::linter::LintRequest = ryo_lint::LintRequest;
```

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-SDK-1 | `Linter` MUST offer the calls `new`, `instrumented` and `lint` only; a further method fails a compile check. | listing check; test asserting no third call |
| REQ-SDK-2 | `new` MUST build every part once, and `lint` MUST be one call into `LintUseCase::lint`; nothing crosses the SDK per file, row or cell. | crossing test (one crossing per call) |
| REQ-SDK-3 | When `lint` returns, everything `cache::at`'s store keeps MUST be on disk, so a host may skip dropping the linter or exit at once. | the carried "on disk before it returns" end-to-end test |
| REQ-SDK-4 | The SDK MUST define no copy of a lower crate's type; every type a user writes is its owner's, re-exported. | listing check; check-types.py; validate's neutral refusal cases |
| REQ-SDK-5 | The caller MUST pick the store and the pool; no crate below may, and the SDK MUST name no allocator and keep no state. A cache is always passed: `cache::off()`, `cache::memory()` or `cache::at(path)`, one path. | test through a fake scheduler with `WorkerPool::over`; `lint(vec![])` does no work |
| REQ-SDK-6 | `Linter` and `WorkerPool` MUST be `Send + Sync`. | compile-time assertion test |
| REQ-SDK-7 | A refused rule MUST be worded where build 139 words it: lint asks the SDK's validate through `RefusalPort`, only for a rule lowering refused; every validate refusal (`Refused`, `Uncompilable`, `UnknownKind`) is `LintError::Rule`, a rule validate accepts stays `Unrunnable`. | tests: a refused rule answered with validate's reason; an accepted one stays `Unrunnable` |
| REQ-SDK-8 | A walked request MUST NOT list the files of `cache::at`'s directory when it is beneath the root; `Linter::new` reads the skip from the store it is passed, on every walk. | the 8 restored `store_skip` cases; the walk test over `cache::at` |
| REQ-SDK-9 | `cache::at` MUST answer a build it cannot identify with the cache's `CacheError` where it is composed, before any `Linter` exists. | test: `cache_at_answers_an_unidentified_build_where_it_is_composed` |

## 7. Behaviour

```gherkin
Feature: the linter

  Scenario: one round
    Given a Linter built once with new(languages, pool, cache::memory())
    When lint is called with two requests
    Then it answers two results, in request order
    And LintUseCase::lint is called exactly once

  Scenario: an empty round does no work
    When lint is called with an empty list
    Then it answers an empty list before any work and enters no point

  Scenario: on disk before it returns
    Given a Linter built with cache::at(directory)
    When lint returns
    Then everything the store keeps is in the directory
    And the host may forget the Linter without losing it

  Scenario: the store's own directory is not linted
    Given a Linter built with cache::at(root/.ryo-cache)
    When a request walks root
    Then no file under root/.ryo-cache is listed

  Scenario: a build that cannot be identified
    When cache::at is called and the running build cannot be read
    Then it answers CacheError::Unidentified with the store's text, before any Linter exists

  Scenario: a refused rule
    Given a rule whose query the executor refuses
    When lint is called
    Then lint asks the SDK's validate through RefusalPort
    And a Refused, Uncompilable or UnknownKind answer is LintError::Rule
    And a rule validate accepts stays Unrunnable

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
    Then it composes the lint parts once for this call, keeping nothing, and answers a RunReport
    And a failure is one of lint's RunError's seven variants
    And a repository larger than a one-byte budget is refused TooLarge
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| row 2: the kept store holds only what the cache keeps (product check 52.4 s and 291 MB before plain composition) | the store chosen by the caller (`cache::off`, `memory`, `at`), built once in `new` | `C: cache::KeptRun`; no plan or frontier column crosses the SDK |
| row 17: the Tastemaker check submits its calls in rounds (29.013 to 25.541 CPU-s) | `Linter::lint(Vec<LintRequest>)`, one call into `LintUseCase::lint(Vec<..>)` | the refusal worded through `RefusalPort`, not after the call |
| row 37: allocator swap and per-worker pools (-14 to -17%) | the SDK names no allocator; the pools are the store's, opened per job on the job's thread | `Stores::new` once in `new` |
| row 52: plain composition; teardown skipped by forgetting the services (CPU 52.4 to 29.7 s; store 291 MB to 2,477,287 bytes) | "on disk before it returns"; no `Drop` of the SDK does work (lint's `Drop` releases its session on the owner thread) | REQ-SDK-3 |
| row 54: per-worker pool budget (peak down 7 to 10% at ten workers) | lint opens a worker store in each job with the workers active in it | `Stores::new` once in `new` |
| rows 6, 10: one admission per pack; request keys once per rule text | admission and the call cache are lint's and the cache's; the SDK hashes and admits nothing | composition only |
| row 13 (parked): frozen prepared set shared by workers | the prepared set is lint's | `Linter: Send + Sync` |

| Mechanism it must not change | Why |
|---|---|
| one call per round into lint | rows 17 and 52 |
| the kept run is on disk when `lint` returns | row 52: hosts forget the linter or exit |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| instructions in `ryo::` (composition and the two points) | build 139's SDK functions | judged inside the program total, +0.2% or less (REQ-NOCOPY-01: a crate under 1% of the total), with `InstrumentsOff` |
| the lint images and the Tastemaker check, end to end | bar table | no cell worse than build 139 beyond its noise floor (gate-outcome.md) |
| findings on all twelve workloads | build 139's findings | identical |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `Linter::new` | `Languages`, `WorkerPool`, `C: cache::KeptRun` | Tastemaker, the lint images, the benchmark tool |
| `Linter::instrumented` | as `new`, plus `K: Instruments` and `R: ryo_lint::SessionReportPort` | the metered images, the benchmark harness, any user who depends on `ryo_profile` |
| `cache::at` | `PathBuf`; the build identity from the cache's `running_build()` | the caller, before `Linter::new` |
| `WorkerPool::over` | `Arc<dyn ryo_scheduler::SchedulerPort>`, `WorkerCount` | Tastemaker (`rayon_over(pool, kit)` in its own composition) |
| `From<Workers> for WorkerPool` | `Workers` | the lint images |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| an allocator, a global or static, a clock, a real measuring tool, a language | the caller's `Languages`, pool, kept run, kit and report |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| `Cache { None, At(PathBuf) }` mode enum (F5) | `cache::off()`, `cache::memory()` or `cache::at(path)?` passed to `new` as `C: cache::KeptRun`; one path, no branch on the store (owner D4) |
| `bench-hooks` feature and `print_measurement` (F1) | `report::off()` / `report::check_session_line()` passed to `instrumented` as `R: SessionReportPort` |
| `From<Arc<rayon::ThreadPool>> for WorkerPool` | `WorkerPool::over(Arc<dyn SchedulerPort>, WorkerCount)` |

| Measuring point | Where | Rows in / out |
|---|---|---|
| `sdk.linter.new` (`SdkPoint::LinterNew`) | around the composition in `Linter::new` and `Linter::instrumented` | no |
| `sdk.linter.lint` (`SdkPoint::LinterLint`) | around `inner.lint(requests)` in the private `Measured<U, K>` that `Linter` holds; not entered for an empty round | in: requests; out: reports |

`SdkPoint` is private (`src/domain/wiring/types.rs`, with `From<SdkPoint> for ryo_measure::PointName`). Places with
deliberately no point: none; one report's findings mapped per row is lint's `Decode`. The query calls take no kit.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Re-export the lower crates' types, or keep SDK copies kept in step by about 700 lines of mapping? | Re-export; the mapping code goes. A change in `lint` is an SDK version change. | Accepted | one definition per concept |
| 2 | Keep `From<Arc<rayon::ThreadPool>> for WorkerPool`? | Dropped; `WorkerPool::over(Arc<dyn SchedulerPort>, WorkerCount)` added; Tastemaker builds `rayon_over(pool)` itself. | Accepted | no `rayon` type in the public API; still one pool in one process |
| 3 | The corpus is per request | Lint takes a corpus factory, called once per (root, given files) per call; each request's listing is the argument of `inventory` (outbound/corpus decision 6). | Settled | review B7 |
| 4 | What `ryo::languages` keeps | Three names (`LanguageConnection`, `LanguageName`, `Recognition`) plus `SourcePath` and `PrimaryFileRole`, which the benchmarks write; `reads` and `skipped` become methods of the language crate's `Languages`. | Accepted | the author surface moves to the language crate |
| 5 | One home for query text and the checked names | ryoql defines `RyoQlQuery` and the catalog types; plan's `RuleId` and corpus' `Glob` get private fields with checked construction. | Accepted | one definition per concept |
| 6 | Eight public names (`ColumnName`, `CellKind`, `RowCount`, `ByteSpan`, ...) belong to `table` | They stay in `table`; never SDK copies. | Accepted | the table contract passed its measurement |
| 7 | A user cannot build a `LintRequest` without lower names such as `RuleId` | The rule is widened: an edge may also re-export the types an inbound request or report names. | Accepted | a request must be buildable from the SDK alone |
| 8 | Do the five `ryo::languages` names stay a resource of their own? | Folded into `ryo::linter` beside `Languages`; `src/resources/languages.rs` goes; today's `ryo::languages::*` paths change. | Accepted | a file of only re-exports is what `hollow-artifacts` refuses |
| 9 | Checklist A2 (one trait per use case) for an edge | A2 reads "entry" for an edge: the SDK's use cases are plain functions (`Linter::new`, `Linter::lint`, `query::run`, `query::validate`). | Accepted | no trait to import to call `lint` |
| 10 | `Linter::instrumented`'s fifth argument, the session report | Kept: `instrumented(languages, pool, cache, kit, report)`; `new` passes `report::off()`. Owner (D6): "6. we want maxium instrumentation so we can default make great decisions". `Linter::new` and `Linter::lint` stay exactly as the owner fixed them. | Accepted | owner decision D6 |
| 11 | The cache a caller passes | There is no "no cache": one of three stores is always passed, one path, no branch: `cache::off()` (lint's keep-nothing adapter; a one-call process, `query::run`), `cache::memory()` (the cache's `memory`; a linter called again, build 139's `Cache::None` there), `cache::at(path)` (the cache's `file`; build 139's `Cache::At`). Owner (D4): "4. you should do what is best for ryo's perf profile and tm will figure it out after" / "why no cache" / "cache was one of our crates and concepts" / "wgy wouldw e have a switch" / "we've worked hard to avoid ... many paths and just hve a single one". Which store each caller passes is the PM's application. | Accepted | owner decision D4; the PM's application |
| 12 | Who answers a store whose build cannot be identified | `cache::at` answers the cache's `CacheError` (build 139's text) where the edge composes the store, before the first `lint`; build 139 refused every request of the call inside it (sdk session/entry.rs:297). | Made | structure: who composes the store (ledger L79) |
| 13 | Where the walk learns the store's directory | The store is a `cache::KeptRun`: lint's `KeptRunPort` plus `skipped(root)`; `cache::at` holds its directory and answers build 139's `store_skip(directory, root)`, the others none; the `disk_corpus` closure adds it to the languages' skips on every walk. Build 139 read the directory from `Cache::At` (walk.rs:31-36). | Made | structure: the same skip, read from the adapter in place of the enum (finding 1; requests/sdk.md R-SDK-1) |
| 14 | One composition for `Linter::new` and `query::run` | One private `compose(..)` over eight markers generic over the kit; `SdkCrossFile<K, B>` and `SdkLint<K, B>` also over the cross-file budget, because lint's `resident_memory` answers an opaque type no environment can name: `UnboundedBudget` behind `Linter::new`, `resident_memory(sysinfo(memory))` behind `query::run` (project spec 5.3). | Made | structure (ledger L55; requests/sdk.md R-SDK-2) |
| 15 | Which validate answers word a refused rule | Every refusal: `Refused` and `Uncompilable` hand their `RefusedQuery`; `UnknownKind` is spanned at its origin when that lies outside the root text (a module, or a trace), else over the whole root text, as build 139's SDK printed it (query/validate/schemas.rs:248-262); only `Ok` stays `Unrunnable`. Build 139: `Ok(_) \| Err(Catalog { .. }) => Unrunnable`, `Err(error) => Rule` (session/entry.rs:200-203). | Made | the code's way (ledger L87) |
| 16 | A cache directory that is not UTF-8 | `cache::at` writes it into `CacheDirectory` lossily (`to_string_lossy`), as build 139's walk read the store's path (walk.rs:39, :107). | Made | a reading of the code (note 12) |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| The tracing target `"ryo::node_counters"` (`runs`, `nodes`) is a string contract between inbound/lint and the benchmark's evidence reader that no type holds | inbound/lint, benchmarks | it must be named on both their pages |
| How `edges-apart` passes today while the command line depends on the SDK | edges/cli | not checked; after the build the command line composes inbound/lint and drops the SDK |
| `MemoryBudget` lists none of build 139's derives (`Clone, Copy, Debug, PartialEq, Eq`), so `query::run` rebuilds the value for its second memory port | inbound/lint | requests/sdk.md R-SDK-3 |
| The six rows of build 139's `query/run/schemas_test.rs` test lint's `RunError::from_lint` and need a row in lint's tests.tsv | inbound/lint | requests/sdk.md R-SDK-4 |
| `walk.rs` is split by function: lines 64-113 (`normalized`, `store_skip`, `SKIP_SEPARATOR`) are this crate's, 1-63 and 114-115 lint's left-behind row, 116-124 lint's `naming_unread` | inbound/lint | requests/sdk.md R-SDK-6 |
