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
| re-exporting every public name a caller writes from its owner (119 lines, `RunError` among them) | the command line, which composes inbound/lint itself (edges/cli) |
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

Each SDK test owns its inputs, expected answers and doubles. The manifest has no features and every test module
is private. Test SDK implementations of lower traits directly, using local mocks for their collaborators, and run
the checks crate of each contract they implement (5.5).
The SDK tests register a local WalkEngine with a fixed name and build. Its reader returns the fixture rows,
accepted or partial syntax and configuration identity for the selected input. The cache test changes only that
identity and the corresponding answer. A local Instruments records points and row counts. A local SchedulerPort
runs the supplied worker callbacks and counts executed jobs. The store recorder stays private to the SDK.

### 5.1 Use cases (what the crate offers)

```rust
impl Linter {
    /// Builds and wires every part of the linter once: rules, screens, scan, cross-file, corpus, store, pool.
    /// Takes the linked languages, the pool and the store (`cache::off()`, `cache::memory()` or `cache::at(path)`);
    /// measures nothing (`InstrumentsOff`, `report::off()`). Called once per process.
    pub fn new<C: cache::KeptRun + 'static>(languages: LanguageRegistrations, pool: WorkerPool, cache: C) -> Self;
    /// As `new`, with the caller's measuring kit and session report (owner D6: "we want maxium instrumentation so
    /// we can default make great decisions"): the metered images, the benchmark harness, a user of `ryo_profile`.
    /// `K` is `'static` through `Instruments` itself. Called once per process.
    pub fn instrumented<C: cache::KeptRun + 'static, K: Instruments, R: ryo_lint::SessionReportPort + 'static>(languages: LanguageRegistrations<K>, pool: WorkerPool, cache: C, kit: K, report: R) -> Self;
    /// Lints every request of one round; answers one report or one refusal per request, in request order. An empty
    /// round answers at once. Every nonempty round crosses the measured use case once.
    /// Publication finishes before return. A failed write prints its diagnostic and preserves computed answers.
    pub fn lint(&self, requests: Vec<LintRequest>) -> Vec<Result<LintReport, LintError>>;
}
/// Runs one query over a project and answers the finished table, held to `memory`; composes the lint parts once
/// for this call, keeping nothing (`cache::off()`), the cross-file budget lint's resident memory. Fails with lint's
/// `RunError` directly from the rows use case when the query, a port or the budget refuses. Called once per `query run`.
pub fn run(languages: LanguageRegistrations, pool: &WorkerPool, memory: MemoryBudget, request: RunRequest)
    -> Result<RunReport, RunError>;
/// Validates one query: what it reads and uses, or why and where it is refused (the validate crate's types,
/// re-exported). Composes validate once for this call.
pub fn validate(languages: &LanguageRegistrations, request: ValidateRequest) -> Result<ValidateReport, ValidateError>;
/// Returns the canonical catalog spelling for a validated operator.
pub fn operator_word(name: OperatorName) -> OperatorWord<'static>;
```

### 5.2 Ports (what the crate needs or implements)

```rust
/// What `Linter::new` needs of the caller's store: lint's kept-run port, and the directories a walk of a root leaves
/// out for that store (build 139 read the cache directory from `Cache::At`, sdk walk.rs:31-36). The three `cache::`
/// adapters implement it; one path, no branch on which was passed.
pub trait cache::KeptRun: ryo_lint::KeptRunPort {
    /// The skip for `root`: `cache::at`'s directory when it is beneath the root (`store_skip`), none for the others.
    fn skipped(&self, root: &ryo_language::RootPath) -> ryo_corpus::SkippedDirectories;
    /// Limits closed project spread to one for disk replay and preserves the supplied count otherwise.
    fn closed_workers(&self, workers: ryo_scheduler::WorkerCount) -> ryo_scheduler::WorkerCount;
}
// Privately the crate implements lint's RefusalPort (SdkRefusal, over the composed ValidateUseCaseImpl), lint's
// QueryHeadingsPort (check then judge), and LintUseCase (Measured). PrepareScreensEnv, SyntaxEnv, CheckEnv,
// LowerEnv, LoadEnv, BindEnv, ScanEnv, CrossFileEnv and LintEnv each have one private generic marker.
```

### 5.3 Factories (how an edge builds it)

```rust
/// The store that keeps nothing: lint's `kept_run::factory::off(InstrumentsOff::new())`, no key made, no read. A one-call process
/// passes it; `query::run` composes it.
pub fn cache::off() -> impl cache::KeptRun;
/// The store that reuses within the process: lint's `kept_run::factory::cached` over the cache's `memory`. A
/// linter called again passes it (build 139's `Cache::None` on such a linter, owner D4).
pub fn cache::memory() -> impl cache::KeptRun;
/// Keeps findings in the native directory, retaining the build lookup result until the call opens the store.
pub fn cache::at(directory: std::path::PathBuf) -> impl cache::KeptRun;
/// Measures retained in-process findings through the caller's kit.
pub fn cache::memory_with<I: Instruments>(kit: I) -> impl cache::KeptRun;
/// Measures persistent reads, decoding and publication on the same session kit.
pub fn cache::at_with<I: Instruments>(directory: std::path::PathBuf, kit: I) -> impl cache::KeptRun;
/// The session report that writes nothing; what `Linter::new` passes.
pub fn report::off() -> impl ryo_lint::SessionReportPort;
/// The session report that writes build 139's `CHECK_SESSION live` lines; the lint images pass it to
/// `instrumented`, keep a clone (its `Clone` shares the tally) and call its `write` after the run.
pub fn report::check_session_line() -> ryo_lint::outbound::session_report::adapters::check_session_line::adapter::CheckSessionLineAdapter<ryo_measure::InstrumentsOff>;
/// The session report that emits build 139's `ryo::node_counters` event; the benchmark harness passes it.
pub fn report::node_counters_event() -> impl ryo_lint::SessionReportPort;
/// Shares the measured live tally with its eventual writer.
pub fn report::check_session_line_with<I: Instruments>(kit: I) -> CheckSessionLineAdapter<I>;
/// Emits node counters with the same kit as the session.
pub fn report::node_counters_event_with<I: Instruments>(kit: I) -> impl report::SessionReportPort;
/// Gives SDK callers the names needed to implement a report adapter.
pub mod report {
    /// Carries the completed round into the caller's adapter.
    pub use ryo_lint::RoundTally;
    /// Accepts the tally once per completed round.
    pub use ryo_lint::SessionReportPort;
}
/// Starts our own pool of the asked size, capped by the machine's count as build 139's `build_pool` does.
impl From<Workers> for WorkerPool;
impl WorkerPool {
    /// Holds a pool the caller built (Tastemaker builds `rayon_over(pool, kit)`); builds nothing.
    pub fn over(scheduler: Arc<dyn ryo_scheduler::SchedulerPort>, workers: ryo_scheduler::WorkerCount) -> Self;
    /// Builds one default Rayon pool and derives its checked worker count from that instance.
    pub fn try_default<I: Instruments>(kit: I) -> Result<Self, ryo_scheduler::SchedulerError>;
    /// Runs replay inline on the calling thread with one worker.
    pub fn current_thread<I: Instruments>(kit: I) -> Self;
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
/// The seven produced errors among build 139's twelve declared cases. Io prints corpus: {reason} for both I/O origins.
pub use ryo::query::RunError = ryo_lint::RunError;
/// The SDK registration bundle keeps metadata and worker openers behind the same ordinal.
pub struct LanguageRegistrations<K: Instruments = InstrumentsOff> { /* private */ }
/// Every vocabulary alias is re-exported from its one owner (119 lines), for example lint's request.
pub use ryo::linter::LintRequest = ryo_lint::LintRequest;
```

Collect ScopeLanguage { name, build, configuration } from each connection in registration order before moving
its metadata into linked.
Pass the immutable Arc slice as LintPorts.scope_languages. The file adapter checks its build namespace in the header.
For each rule lint frames root_id(), root() and modules().sources() in catalog order. Regular requests select
RepositorySource::FromCorpus and ClosedInventory::FromCorpus. Carry the explicit GivenProjectInventory to memory.
The kept wrapper forwards lookup and forwards keep(call, changed). Look up once before admission. Merge changed scopes
under the native directory lock. Failed publication prints the diagnostic before return and preserves every answer.
One live session retains open file/binding answers, closed populations, admissions, host tables and selection memo.
A second call with overlapping requests reuses the overlap. The file adapter limits closed spread to one worker,
memory and off preserve the pool count. File spread always uses the supplied pool count.

Lint wraps borrowed programs::LoadRequest groups in lint::LoadGroups for one LoadPort::load call.
Lint supplies given_sources and beside to the scope key. Beside shadows given by path, including bytes and permission.
Preserve walk errors by index. Dispatch the runnable subset only. On the owner link readers, open once, then admit.
Scatter answers into original slots. With no runnable requests skip dispatch, linking and opening.
Frame exact configuration_identity bytes after name and build. Include the ordered catalog digest for every rule.
Use a single store factory parameter in private wiring for scan, population and cross-file.
Production supplies Stores with the metered column pool. Tests inject the forwarding factory.
RowsPorts holds headings, disk listing, instruments, a memory port and a lint factory taking the captured MemoryBytes.
After root-text verification, check each query in input order over its bundle and real named schemas, with empty
hosts, observations and kind vocabulary. Reject a deferred typed check and return the first error with the original
ordinal. Among several queries use `rule \`{id}\`: {reason}`. Keep JudgedQuery.headings in projection order on empty
output. Format a deferred PlanError::Refused through RefusedQuery::from(check), as for a direct check failure.
Walk once through RowsPorts.disk with empty overlay, retain Listed and unreadables, then read memory.budget() once and
build the lint ports using resident_memory(sysinfo(memory, kit.clone()), bytes, kit.clone()).
Copy MemoryBudget into both sysinfo compositions. A lint load lowers each rule only; MissingParameter and UnknownKind
take their direct refusal paths. Other lower failures call SdkRefusal with hosted declarations and named: Vec::new().
Explicit validate always
checks.

WorkerPool::try_default builds one default Rayon pool in the private pool adapter, maps the build error to
SchedulerError,
reads current_num_threads on that instance, checks conversion to u32 and calls rayon_over(pool, kit).
WorkerPool::current_thread uses sequential(kit) and WorkerCount::from(1_u32). The harness passes the same session kit.
Explicitly sized product pools use From<Workers>.

Lint frames path, native mode and content digest for each file inside its scope. Lookup and publication use the same
frame. The ordered scope includes the ordered language names, builds and parser configuration bytes, root document and
shared module catalogs. A
physical receipt that cannot represent a native path declines replay. Registration and hashing stay with their owners.

Images call Linter::instrumented with their kit and fifth report argument. Plain images pass InstrumentsOff.
Each verification keeps one linter and its session accumulator across epochs. A fresh run constructs another linter.
Use cache::memory_with for reuse, cache::at_with for warm/edit disk runs, and cache::off for one-call cold runs.
query::operator_word calls OperatorCatalogService::new(InstrumentsOff::new()).word(name) in validate/composition.rs.

The SDK passes the caller’s session report into lint. A local double verifies report forwarding.

Start with an empty SDK LanguageRegistrations<K> (K defaults to InstrumentsOff). Pass it to each provider's register before
erasing its checked walk. The bundle implements LanguageRegistration and returns LanguageNumber. Its metadata and
typed worker opener share the same walk and ordinal. Clone both lists together. The public bundle uses the scan
environment for Stores<K>.
Implement Default and Clone on the SDK handle over RegisteredProviders<SdkScan<K, Stores<K>>>. Its register method forwards
name, build, numbered walk and project to that bundle and returns its ordinal. Pass metadata into linked.
Pass the opener registry once to ScanUseCaseImpl::new, between Terms and Instruments.
At worker open, index the registry by the claimed ordinal and open one typed reader. Keep the reader across files.
Dispatch once per file through WholeFileWorker::scan; visit_with passes the concrete reader to the execution service.
Build ScopeConfiguration with From<String> from the provider identity and frame its exact bytes through AsRef<str>.

### 5.5 Contract checks

The SDK is not a contract crate. It implements these traits of lower crates, each run through the contract's checks
crate, a dev-dependency only (named in `[dev-dependencies]`, not on the `IMPORTS:` line):

- `ryo_lint::RefusalPort` is implemented by `SdkRefusal<V>`. Dev-dependency `idiomatic-sh-ryo-lint-test`. In
  `src/domain/wiring/types_test.rs`:
  `ryo_lint_test::refusal_port_cases!(SdkRefusal(<the composed ValidateUseCaseImpl over the nine-language stubs>))`.
- `ryo_lint::QueryHeadingsPort` is implemented by the check-then-judge headings adapter. Dev-dependency
  `idiomatic-sh-ryo-lint-test`. In `src/resources/query/run/schemas_test.rs`:
  `ryo_lint_test::query_headings_port_cases!(<the headings adapter over the composed check and judge>)`.
- `ryo_lint::KeptRunPort` is implemented by each of the three `cache::` stores (`off`, `memory`, `at`), through
  `cache::KeptRun`. Dev-dependency `idiomatic-sh-ryo-lint-test`. In `src/resources/linter/cache/composition_test.rs`:
  `ryo_lint_test::kept_run_port_cases!(cache::off())`, then `kept_run_port_cases!(cache::memory())`
  and `kept_run_port_cases!(cache::at(<a temporary directory>))`, each in its own module.
- `ryo_lint::LintUseCase` is implemented by `Measured<U, K>`. Dev-dependency `idiomatic-sh-ryo-lint-test`. In
  `src/domain/wiring/types_test.rs`:
  `ryo_lint_test::lint_use_case_cases!(Measured { inner: <the composed LintUseCaseImpl>, kit: InstrumentsOff::new() })`.
- `ryo_language::LanguageRegistration` is implemented by the SDK's `LanguageRegistrations<K>` bundle. Dev-dependency
  `idiomatic-sh-ryo-language-test`. In `src/resources/linter/lint/types_test.rs`:
  `ryo_language_test::language_registration_cases!(LanguageRegistrations::<InstrumentsOff>::default())`.

The environment traits the SDK implements with marker types (`SyntaxEnv`, `CheckEnv`, `LowerEnv`, `LoadEnv`,
`BindEnv`, `ScanEnv`, `CrossFileEnv`, `PrepareScreensEnv`, `LintEnv`) declare associated types and no behaviour, so no
checks crate covers them.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-SDK-1 | `Linter` MUST offer the calls `new`, `instrumented` and `lint` only; the frozen listing checks the exact set. | listing check; compile-fail test of prepare |
| REQ-SDK-2 | `new` MUST build every part once, and `lint` MUST be one call into `LintUseCase::lint`; lint admits once per call and retains the admitted groups across calls (upgrades §3); nothing crosses the SDK per file, row or cell. | crossing test (one crossing per call) |
| REQ-SDK-3 | Publication MUST finish before return. On failure stderr reports `publish completed session: {e}` and computed answers stand. | fresh-process replay on success and injected write failure |
| REQ-SDK-4 | The SDK MUST define no copy of a lower crate's type; every type a user writes is its owner's, re-exported. | listing check; check-types.py; validate's neutral refusal cases |
| REQ-SDK-5 | The caller MUST pick the store and the pool; no crate below may, and the SDK MUST name no allocator and keep no state. A cache is always passed: `cache::off()`, `cache::memory()` or `cache::at(path)`, one path. | test through a fake scheduler with `WorkerPool::over`; `lint(vec![])` does no work |
| REQ-SDK-6 | `Linter` and `WorkerPool` MUST be `Send + Sync`. | compile-time assertion test |
| REQ-SDK-7 | A refused rule MUST be worded where build 139 words it: lint asks the SDK's validate through `RefusalPort`, only for a rule lowering refused after the direct MissingParameter and UnknownKind cases; every validate refusal (`Refused`, `Uncompilable`, `UnknownKind`) is `LintError::Rule`, a rule validate accepts stays `Unrunnable`. | tests: a refused rule answered with validate's reason; an accepted one stays `Unrunnable` |
| REQ-SDK-8 | A walked request MUST NOT list the files of `cache::at`'s directory when it is beneath the root; `Linter::new` reads the skip from the store it is passed, on every walk. | the 8 restored `store_skip` cases; the walk test over `cache::at` |
| REQ-SDK-9 | A failed build lookup or open MUST return Execution for each runnable request after dispatch and linking, before admission. An empty batch answers immediately. | unidentified_build_refuses_each_request |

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
    Then successful publication is visible to a new linter before the first is dropped
    And a failed publication prints its diagnostic and preserves all computed answers

  Scenario: the store's own directory is not linted
    Given a Linter built with cache::at(root/.ryo-cache)
    When a request walks root
    Then no file under root/.ryo-cache is listed

  Scenario: a build that cannot be identified
    When cache::at is called and the running build cannot be read
    Then only runnable requests reaching open receive Execution with the store text and an empty batch returns empty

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
| row 52: plain composition; teardown skipped by forgetting the services (CPU 52.4 to 29.7 s; store 291 MB to 2,477,287 bytes) | successful keep on disk before return; on failure report stderr and retain answers; no `Drop` of the SDK does work (lint's `Drop` releases its session on the owner thread) | REQ-SDK-3 |
| row 54: per-worker pool budget (peak down 7 to 10% at ten workers) | lint opens a worker store in each job with the workers active in it | `Stores::new` once in `new` |
| rows 6, 10: one admission per pack; request keys once per rule text | admission and the call cache are lint's and the cache's; the SDK hashes and admits nothing | composition only |
| row 13: frozen prepared set shared by workers | execute binds, prepares screens and freezes each compatible load/target group before spreading jobs | `Linter: Send + Sync` |

| Mechanism it must not change | Why |
|---|---|
| one call per round into lint | rows 17 and 52 |
| Synchronous publication attempt | row 52: hosts forget the linter or exit |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| instructions in `ryo::` (composition and the two points) | build 139's SDK functions | judged inside the program total, +0.2% or less (REQ-NOCOPY-01: a crate under 1% of the total), with `InstrumentsOff` |
| the lint images and the Tastemaker check, end to end | bar table | no cell worse than build 139 beyond its noise floor (gate-outcome.md) |
| findings on all twelve workloads | build 139's findings | identical |

One admission per call and no epoch for an empty batch (upgrades.md §3). Gate zero-file fastapi against 700,471,502 Ir
and an empty epoch against zero. Python startup improves beyond noise on the four Python benches. Hold TS and Rust
startup. The paired live product check in brief I4 requires equal SARIF, positive Ir on each arm and
candidate Root at or below 35,393,101,848 Ir, retaining the 7.3% join gain. Lint owns the admission.

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `Linter::new` | `LanguageRegistrations`, `WorkerPool`, `C: cache::KeptRun` | product consumers using silent reporting |
| `Linter::instrumented` | as `new`, plus `K: Instruments` and `R: ryo_lint::SessionReportPort` | the metered images, the benchmark harness, any user who depends on `ryo_profile` |
| `cache::at` | `PathBuf`; the build identity from the cache's `running_build()` | the caller, before `Linter::new` |
| `WorkerPool::over` | `Arc<dyn ryo_scheduler::SchedulerPort>`, `WorkerCount` | Tastemaker (`rayon_over(pool, kit)` in its own composition) |
| `From<Workers> for WorkerPool` | `Workers` | the lint images |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| an allocator, a global or static, a clock, a real measuring tool, a language | the caller's `LanguageRegistrations`, pool, kept run, kit and report |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| `Cache { None, At(PathBuf) }` mode enum (F5) | `cache::off()`, `cache::memory()` or `cache::at(path)` passed to `new` as `C: cache::KeptRun`; one path, no branch on the store (owner D4) |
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
| 2 | Keep `From<Arc<rayon::ThreadPool>> for WorkerPool`? | Dropped; `WorkerPool::over(Arc<dyn SchedulerPort>, WorkerCount)` added; Tastemaker builds `rayon_over(pool, kit)` itself. | Accepted | no `rayon` type in the public API; still one pool in one process |
| 3 | The corpus is per request | Lint selects its concrete disk or given factory by authority; given takes the supplied inventory; each request's listing is the argument of `inventory` (outbound/corpus decision 6). | Settled | review B7 |
| 4 | What `ryo::languages` keeps | Three names (`LanguageConnection`, `LanguageName`, `Recognition`) plus `SourcePath` and `PrimaryFileRole`, which the benchmarks write; `reads` and `skipped` become methods of the language crate's `Languages`. | Accepted | the author surface moves to the language crate |
| 5 | One home for query text and the checked names | ryoql defines `RyoQlQuery` and the catalog types; plan's `RuleId` and lint's `Glob` get private fields with checked construction. | Accepted | one definition per concept |
| 6 | Eight public names (`ColumnName`, `CellKind`, `RowCount`, `ByteSpan`, ...) belong to `table` | They stay in `table`; never SDK copies. | Accepted | table owns this vocabulary; Dagster −0.294%, paired S1 pending the fastapi noise check |
| 7 | A user cannot build a `LintRequest` without lower names such as `RuleId` | The rule is widened: an edge may also re-export the types an inbound request or report names. | Accepted | a request must be buildable from the SDK alone |
| 8 | Do the five `ryo::languages` names stay a resource of their own? | Folded into `ryo::linter` beside `LanguageRegistrations`; `src/resources/languages.rs` goes; today's `ryo::languages::*` paths change. | Accepted | a file of only re-exports is what `hollow-artifacts` refuses |
| 9 | Checklist A2 (one trait per use case) for an edge | A2 reads "entry" for an edge: the SDK's use cases are plain functions (`Linter::new`, `Linter::instrumented`, `Linter::lint`, `query::run`, `query::validate`, `query::operator_word`). | Accepted | no trait to import to call `lint` |
| 10 | `Linter::instrumented`'s fifth argument, the session report | Kept: `instrumented(languages, pool, cache, kit, report)`; `new` passes `report::off()`. Owner (D6): "6. we want maxium instrumentation so we can default make great decisions". `Linter::new` and `Linter::lint` stay exactly as the owner fixed them. | Accepted | owner decision D6 |
| 11 | The cache a caller passes | There is no "no cache": one of three stores is always passed, one path, no branch: `cache::off()` (lint's keep-nothing adapter; a one-call process, `query::run`), `cache::memory()` (the cache's `memory`; a linter called again, build 139's `Cache::None` there), `cache::at(path)` (the cache's `file`; build 139's `Cache::At`). Owner (D4): "4. you should do what is best for ryo's perf profile and tm will figure it out after" / "why no cache" / "cache was one of our crates and concepts" / "wgy wouldw e have a switch" / "we've worked hard to avoid ... many paths and just hve a single one". Which store each caller passes is the PM's application. | Accepted | owner decision D4; the PM's application |
| 12 | When an unidentified store refuses | Retain running_build() in the file store. On lookup refuse only runnable requests after dispatch and linking, before admission. | Made | reading of session/entry.rs:44-59 |
| 13 | Where the walk learns the store's directory | The store is a `cache::KeptRun`: lint's `KeptRunPort` plus `skipped(root)` and `closed_workers(workers)`; `cache::at` holds its directory and answers build 139's `store_skip(directory, root)`, the others none; the `disk_corpus` closure adds it to the languages' skips on every walk. Build 139 read the directory from `Cache::At` (walk.rs:31-36). | Made | structure: the same skip, read from the adapter in place of the enum (finding 1; requests/sdk.md R-SDK-1) |
| 14 | One composition for `Linter::new` and `query::run` | One private `compose(..)` over eleven markers generic over the kit; `SdkCrossFile<K, B, F>` and `SdkLint<K, B, Disk, Given, F>` also over the cross-file budget, because lint's `resident_memory` answers an opaque type no environment can name: `UnboundedBudget` behind `Linter::new`, `resident_memory(sysinfo(memory, kit.clone()), bytes, kit.clone())` behind `query::run` (project spec 5.3). | Made | structure (ledger L55; requests/sdk.md R-SDK-2) |
| 15 | Which validate answers word a refused rule | Lint handles MissingParameter directly and maps a lowering UnknownKind to Unrunnable. Only other refused lowers call validate; a typed fault that lowers runs. Validate checks every query. `Refused` retains its span. Named or traced `Uncompilable` retains its origin, span and message; otherwise use its rendered text over the whole root. `UnknownKind` retains its returned span, including at the root, and attaches an external or traced origin, as build 139's SDK printed it (query/validate/schemas.rs:248-262); only `Ok` stays `Unrunnable`. Build 139: `Ok(_) \| Err(Catalog { .. }) => Unrunnable`, `Err(error) => Rule` (session/entry.rs:200-203). | Made | the code's way (ledger L87) |
| 16 | Native cache directory | Retain PathBuf in CacheDirectory and compare native components. Convert only the skip pattern to text. | Made | reading of walk.rs:64-113 and stored.rs:445 |
| 17 | When to apply the speed upgrades | Build with one admission in lint and shared preparation from the start. Owner D7: "because we had many forks of perf gians we want the best of all" / "i thought we were aligning on moving the speed upgrades in right off the bat". | Accepted | owner D7; upgrades.md §§3–4 |
| 18 | Where test doubles live | The SDK exports no test code, enables no Cargo features, tests its own Measured behaviour (events, empty batch) against a local LintUseCase double and runs the contract's `_cases!` macros for each lower trait it implements (5.5). | Accepted | owner D8: "we should just assume that contract is correct and we're just running that crate" |

For upgrade §4 execute seeds each group from its load’s Programs::symbols, binds and prepares admitted screens with the
same mutable interner, then freezes. Workers open the shared set with WorkerShare and JobRules, seed their dictionaries
and reuse separate FileBuffers per active plan across files. Matcher-free select records and kernel recipes, shapes,
static file tests and compiled literal patterns are shared. Regex selects and constant tables remain worker-local.
A failed preparation leaves the fault for the file that reaches the node. Execute S20 checks the §4.4 targets.

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| How `edges-apart` passes today while the command line depends on the SDK | edges/cli | not checked; after the build the command line composes inbound/lint and drops the SDK |
| Remaining start-up typing cost and TS/Rust split by cause | lint, plan | upgrades.md §3.6 leaves both measurements open |
| Shared preparation on TypeScript, Rust and cross-file rules | execute | Hold the TypeScript and Rust ten-worker floors. Cross-file sharing beyond the prototype remains unmeasured (upgrades.md §4.6). |
