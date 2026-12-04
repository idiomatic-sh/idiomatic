# edges/sdk

The describe capability is dropped: `query::describe`, `operator::{list, describe}`, `relation::{list, describe}` and
the `ryo::operator` and `ryo::relation` resources go with their tests (api.txt header and NO LONGER PUBLIC; moves.tsv
and tests.tsv rows say so); `describe` leaves IMPORTS. Tastemaker stays on its pinned Ryo release (brief item 8).
Sections below that name these calls are the record.

Revisions: MAIN = f4ae3bd802 (release 0.2.0, live). TIP = 2a207464c (perf branch, build 139). Read through
`git -C /workspaces/idiomatic-public-benchmark show "REV:PATH"` only. Every quote is `line  @rev:path:line`.
Bead ryo-fmx3.1.13.23.4.21. The listing is `api.txt` beside this sheet.

`Instruments` has no clock read (`enter`, `leave`, `outcome` only), so this crate reads no thread CPU: build 139's clock
keys it fed (`ScanClocks`, `child_cpu`/`worker_cpu`, `workers_cpu`, the `CHECK_SESSION` clock keys) are
`ryo_profile::outbound::instruments::adapters::run_counters::adapter::InstrumentsRunCountersAdapter`' readings at this
crate's points, printed by that adapter as one `CHECK_SESSION clocks` line under build 139's names; the fields that
carried them are removed from api.txt.

F5: `Linter::new(languages, pool, cache)` keeps its shape; `cache` is one of three stores, `ryo::linter::cache::off()`,
`cache::memory()` or `cache::at(path)?`, in place of the `Cache { None, At }` enum; there is no "no cache" and one path
(owner D4). F1: `Linter::instrumented(languages, pool, cache, instruments, report)` also takes the session-report adapter
(`ryo::linter::report::{off, check_session_line, node_counters_event}`; owner D6); `Linter::new` passes `report::off()`;
no `bench-hooks`. F16: the SDK has no `fixtures` feature.

## 1. Owns

The composed calls a user of Ryo makes.
What a user of Ryo calls, and the composition behind it: the SDK builds every port and use case once and hands them
down ("the edge owned by the sdk composes", owner; memory `sdk-is-an-edge`). One thing. Two words in that
sentence ("calls" and "composition") are one job on the hex map: an edge is where the product's surface meets its
wiring, and the owner placed both in the SDK on purpose. It owns no behaviour: it does not lint, validate, describe,
keep, list files or schedule. Today it owns far more (section 3), which is the crate being wrong, not this sentence.

## 2. On main (f4ae3bd802)

**Where.** `crates/ryo/crates/sdk`, package `idiomatic-sh-ryo-sdk`, library `ryo`; 6,294 Rust lines without tests or
fixtures under `src/` (counted with `git show` over every `src/**/*.rs` that is not `*_test.rs` and not under
`fixtures`); `api.txt` 3,672 lines. Five resources:

```text
pub use resources::{languages, linter, operator, query, relation};  @f4ae3bd802:crates/ryo/crates/sdk/src/lib.rs:19
```

**The linter contract, verbatim.**

```text
/// Main's free `lint` entry; build 139 removed it, the owner kept `new` and `lint`.
pub fn lint(  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:24
    /// Main's `Linter::new` with a memory budget; the budget left the constructor.
    pub fn new(languages: Languages, pool: WorkerPool, memory: MemoryBudget, cache: Cache) -> Self {  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:46
    /// Main's `prepare`; removed at build 139, no released caller.
    pub fn prepare(  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:86
/// Main's `lint_with`; removed with the free entry.
pub fn lint_with(linter: &Linter, mut request: LintRequest) -> Result<LintReport, LintError> {  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:114
impl From<Workers> for WorkerPool {  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:145
impl From<Arc<rayon::ThreadPool>> for WorkerPool {  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:263
/// Main's linter, over the session engine.
pub struct Linter(LinterLintEngine);  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/types.rs:155
/// How many workers to start; kept as the caller's choice.
pub struct Workers(pub NonZeroUsize);  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/types.rs:77
/// Main's cache mode enum; replaced by the kept-run adapter the caller passes (F5).
pub enum Cache {  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/types.rs:94
/// A scheduler and its worker count; kept opaque as the caller's pool.
pub struct WorkerPool(Arc<dyn SchedulerPort>, WorkerCount);  @f4ae3bd802:crates/ryo/crates/sdk/src/domain/capacity/types.rs:11
/// Main's linked languages in the SDK; `Languages` moves to the language crate.
pub struct Languages(pub Vec<Language>);  @f4ae3bd802:crates/ryo/crates/sdk/src/domain/language/types.rs:135
/// Main's `query::run`; kept, composing the rows use case per call.
pub fn run(  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/query/run/entry.rs:18
```

**It was an edge in the owner's sense.** `lint_with` converted the request into core's request and called core's use
case, which the SDK composed per call in `composition.rs`:

```text
/// Main's per-call composition of the corpus, where the cache directory was skipped (`store_skip`).
pub(crate) fn build(  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:103
            ryo_core::inbound::use_cases::lint::use_case::LintUseCaseImpl::new(  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:154
```

with 14 ports (file analysis, cross-file, corpus, facts spill, language, matching, query language, memory, operators,
scheduler, workers, row sink, digest, store). The corpus was built inside that per-call composition, over the
request's root (`corpus::factory::ignore(root, listing, beside, skipped)`), and the cache directory beneath the root
was skipped there (`store_skip`). That per-call corpus is the reason for decision 3.
**Implements / calls.** Implements nothing. Depends on execution, execution_runtime, relations, core, operators,
matching, language, values, query_language (its `Cargo.toml`), plus rayon and thiserror.
**Who calls it** (by `git grep` of `idiomatic-sh-ryo-sdk` in every `Cargo.toml`): the command line (`query run` only),
the nine languages (the author surface in `ryo::languages` and the macros), the `benchmark` and `benchmark_contracts`
crates, the Ruff, Clippy and Oxlint benchmark packages, Tastemaker's core and command line. `Linter::new` outside the
SDK: Tastemaker's ryo adapter (`adapter.rs:111`), the benchmark's local engine adapter, four Ruff engine tests; the
free `lint`/`lint_with`: the command line's replay tests (15 call sites) and the same.
**Proof.** 30 `#[test]` functions: 29 unit tests in 17 `*_test.rs` files under `src/resources` and the trybuild runner
`tests/compile_fail.rs` (10 `fail_*` and 2 `pass_*` cases). Case tables: 109 `CaseName(..)` rows, of which the lint
entry has 29 (replay of cached absence and findings, observations, listed and given corpora, host relations,
refusals, budget) and the composition 8 (where the cache directory is skipped). 20 fixture files
(`lint/fixtures.rs` and 19 under `lint/fixtures/`, 1,874 lines). No acceptance feature.
**Tastemaker entries** (main `crates/ryo/tastemaker.toml`): 12 (the SDK's allowed internal packages), 25 (a language
depends on the SDK alone), 26-27 (benchmark data uses the SDK only), 39 `edges-apart`, 44 (no default trait methods in
`resources/languages`), 70 and 90-93 (the SDK's compile cases), 102 (`api.txt` is the `cargo public-api` baseline),
133 `crate-sdk`, 134 the `idiomatic.arch/sdk` spec with its re-export allowlist.

## 3. On the perf branch (2a207464c)

**Where.** Same crate; 6,809 Rust lines by the same count; `api.txt` 3,642 lines. The linter surface is the owner's:

```text
    /// Build 139's constructor: languages, pool, cache; kept with the kept-run adapter in place of `Cache`.
    pub fn new(languages: Languages, pool: WorkerPool, cache: Cache) -> Self {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:18
    /// Build 139's round call; kept, one call into lint's use case.
    pub fn lint(&self, requests: Vec<LintRequest>) -> Vec<Result<LintReport, LintError>> {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:31
impl Drop for Linter {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:82
impl From<super::types::Workers> for WorkerPool {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:92
impl From<Arc<rayon::ThreadPool>> for WorkerPool {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:68
/// Build 139's linter over the executor engine; the new one holds `Box<dyn LintUseCase>`.
pub struct Linter(LinterLintEngine);  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/types.rs:129
/// Build 139's worker count, kept.
pub struct Workers(pub NonZeroUsize);  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/types.rs:72
/// Build 139's cache mode enum; replaced by `cache::{off, memory, at}` (F5, owner D4).
pub enum Cache {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/types.rs:77
/// Build 139's pool shape, kept: an `Arc<dyn SchedulerPort>` and its count.
pub struct WorkerPool(Arc<dyn SchedulerPort>, WorkerCount);  @2a207464c:crates/ryo/crates/sdk/src/domain/capacity/types.rs:11
/// Build 139's memory budget for `query run`; it is lint's `MemoryBudget` now.
pub enum MemoryBudget {  @2a207464c:crates/ryo/crates/sdk/src/domain/capacity/types.rs:34
pub use lint::session::print_measurement;  @2a207464c:crates/ryo/crates/sdk/src/resources/linter.rs:12
```

**It is not an edge any more: it is the driver's front half.** `Linter` holds a session number, not a use case:

```text
/// Build 139's engine with the scheduler, cache, languages and a session number; it leaves the SDK.
pub(crate) struct LinterLintEngine {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/types.rs:133
/// Build 139's composition behind `Linter::new`; rewritten as section 5r.
pub(crate) fn build_engine(languages: Vec<Language>, pool: WorkerPool, cache: super::types::Cache) -> LinterLintEngine {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:17
```

and `lint` walks each request, then runs a function pointer on the scheduler's owner thread:

```text
        let (execute, _) = super::executor::in_use();  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:35
            match Arc::clone(&engine.scheduler).on_owner(&mut job) {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:62
/// Build 139's function pointer to the linked executor; it goes with the link point.
pub(crate) type Execute = fn(usize, Vec<LintRequest>, &Languages, &Cache, NonZeroUsize) -> Vec<Result<LintReport, LintError>>;  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/executor.rs:14
static LINKED: OnceLock<(Execute, fn(usize))> = OnceLock::new();  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/executor.rs:17
/// Build 139's lookup of the linked executor; it goes.
pub(super) fn in_use() -> (Execute, fn(usize)) {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/executor.rs:23
```

The session lives in a thread-local map keyed by that number, which is why every call goes through `on_owner`:

```text
    static SESSIONS: std::cell::RefCell<HashMap<usize, Live>> = Default::default();  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:4
    /// Build 139's admission inside the SDK session; it moves to lint.
    fn admit(&mut self, req: sdk::LintRequest, linked: &sdk::Languages, unbounded: bool) -> Result<RoundRequest, sdk::LintError> {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:477
```

About 2,000 of the 2,523 lines under `resources/linter` are session, admission, call cache, path globs, walk and
measurement (mapping findings, `trunk-kept-crates.findings.md`; confirmed by the file list: `session/entry.rs` 911,
`call_cache.rs` 338, `walk.rs` 124, `sdk_request.rs` 94, `measure.rs` 75, `rows.rs` 68, `executor.rs` 59). The SDK
imports the executor's internals directly:

```text
ryo_executor = { package = "idiomatic-sh-ryo-executor", path = "../executor", version = "0.2.0" }  @2a207464c:crates/ryo/crates/sdk/Cargo.toml:26
```

plus core, execution, matching, language, values, query_language, relations; globset, blake3, rustc-hash, rayon,
thiserror, tracing.
`query run` builds a fresh `Linter` per call and reaches a crate-private entry:

```text
    let linter = sdk::Linter::new(languages, pool.clone(), sdk::Cache::None);  @2a207464c:crates/ryo/crates/sdk/src/resources/query/run/entry.rs:69
    let report = sdk::lint::rows::answer(&linter, lint, usize::try_from(request.limit.0).unwrap_or(usize::MAX), memory)  @2a207464c:crates/ryo/crates/sdk/src/resources/query/run/entry.rs:70
/// Build 139's rows answer; it moves to lint's rows use case.
pub(crate) fn answer(linter: &Linter, request: LintRequest, limit: usize, memory: MemoryBudget) -> Result<LintReport, LintError> {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/rows.rs:29
```

`query validate`, `query describe`, `operator list|describe`, `relation list|describe` are unchanged from main: each
composes a core or query_language use case and maps the SDK's public types to it (`validate/schemas.rs` 318 lines).
**Who calls it.** As on main, plus the lint images (`executor/benches/lint_image`, feature `bench-hooks`) and
Tastemaker's live benchmark project (`crates/tastemaker/benchmarks/project/live`, `bench-hooks`). `Linter::new` outside
the SDK: Tastemaker's adapter, the benchmark's local adapter (2), the lint image, 6 replay-test sites of the command
line. The Tastemaker adapter is the product caller:

```text
                /// Tastemaker builds the linter over its own pool; it passes `WorkerPool::over` when it moves to this Ryo.
                Ok(ryo::linter::Linter::new(  @2a207464c:crates/tastemaker/crates/core/src/outbound/analysis/adapters/ryo/adapter.rs:73
                    ryo::linter::WorkerPool::from(std::sync::Arc::clone(pool)),  @2a207464c:crates/tastemaker/crates/core/src/outbound/analysis/adapters/ryo/adapter.rs:75
        match ryo::query::validate(  @2a207464c:crates/tastemaker/crates/core/src/outbound/analysis/adapters/ryo/adapter.rs:89
            /// Tastemaker matches a catalog refusal; it becomes `ValidateError::Refused { error }` (decision 1).
            Err(ryo::query::ValidateError::Catalog { reason }) => {  @2a207464c:crates/tastemaker/crates/core/src/outbound/analysis/adapters/ryo/adapter.rs:99
```

**Proof.** 69 `#[test]` functions: 24 unit tests in `src` (one of them inside `session/entry.rs`), 42 in eight
integration files that drive `Linter::lint` with the toml language (`tests/lint.rs` 5, `lint_cache.rs` 7,
`lint_host.rs` 3, `lint_parse.rs` 2, `lint_provider.rs` 7, `lint_refusals.rs` 8, `lint_unadvertised.rs` 2,
`lint_unread.rs` 8), `tests/validate_contract.rs` 2, and the trybuild runner (10 `fail_*`, 4 `pass_*`). 63 case rows.
**Tastemaker entries** (tip `crates/ryo/tastemaker.toml`): 12, 22, 23-24, 36 `edges-apart`, 42, 67 and 84-87, 95
(`api.txt`), 123 `crate-sdk`, 124 the `sdk` spec; and outside Ryo, Tastemaker's own `library-surface` allowlist of the
`ryo::` names it may call (`crates/tastemaker/tastemaker.toml:10`).

## 4. What changed between them

126 commits touch `crates/ryo/crates/sdk` between the revisions (`git log --oneline f4ae3bd802..2a207464c`);
`git diff --stat` is 77 files, +4,313 -4,744. The ones that change the contract:

- `cd615d61c9` "the linter's public surface is new and lint; no retire, no free lint, executor hooks behind
  bench-hooks": `lint`, `lint_with`, `prepare` go; `lint(Vec<..>) -> Vec<Result<..>>` arrives (perf row 17). Owner:
  "no one is worjing on the sdk we can do whatever we want" (STATE.md 7215).
- The memory budget leaves `Linter::new` (owner: "why does it need a memory budget"; STATE.md 7225).
- `ce8077f9af` "the session glue lives in the sdk crate over the SDK-free executor": the driver's session moves INTO
  the SDK. This is the change the draft undoes: an edge holding the driver.
- `5897aea060` the walk moves into the SDK; `73689ba059` lint publishes what the cache keeps before it returns (a host
  may exit without destructors; perf row 52).
- `f5cf2a74d3` `LintRequest.given_project_inventory` and `LintReport.dependencies` leave; with them 8 public types
  (`DependencyBytes`, `DependencyFingerprint`, `GivenProjectInventory`, `ProjectDependency`,
  `ProjectDependencyState`, `ProjectEntryObservation`, `ProjectEntryState`, `ProjectInventoryCompleteness`).
- `6cbc3df41a`, `dd44e732ae` the old engine's request and report conversions and the execution_runtime dependency go.
- `aee1b561d7` the session emits the `ryo::node_counters` tracing event the benchmark reads (section 8).
**Lost that should not have been.** (1) The edge's shape: on main the SDK composed a use case behind a contract; at the
tip it runs the driver itself through a fn-pointer link point. (2) main's 29 lint-entry case rows (cached absence and
contract-change replay, observations, budget refusal) and their 20 fixture files: the tip's 42 integration tests
re-point groups 1 to 6 of them (`105de2243b`), not all; which rows have no successor is not checked row by row. (3) The
`Uncompilable` refusal of `query validate` (validate sheet). Nothing of the public surface was lost that the owner did
not drop. main's `lint/entry_test.rs` has 25 case rows
(`@f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/entry_test.rs`, `CaseName(` counted; not 29); matched by
name against the tip's 45 sdk integration tests: 3 have a successor (`a_listed_corpus_*` 2 and
`a_rule_with_wrong_text_is_refused_with_its_id`), 22 none (cached-absence replay 4, observations 5, permission 1, hosted
text 1, given and text files 2, keeps nothing 1, placed file 1, shared linter 1, host row refusals 3, budget 1, roots
2); all 25 now have a restated row in tests.tsv (added).

## 5. The drafted public interface

The listing is `api.txt`: 125 public lines above NO LONGER PUBLIC: 123 under USE CASES (106 re-exports and 17 of the
SDK's own: `Linter` with `new`, `instrumented`, `lint` and a hand-written `Debug`; `WorkerPool` with `From<Workers>` and
`over`; `Workers`; `cache::{off, memory, at}`; `report::{off, check_session_line, node_counters_event}`;
`query::{run, validate}`) and 2 under PORTS (the trait `cache::KeptRun` and its `skipped`). 0 FACTORIES. `RunError` is
lint's (ledger L54), re-exported. The plan's first draft is the claim: the SDK "becomes thin". This part says what the
SDK still defines, what it re-exports from whom, and how `Linter` holds the composed use case.

### 5a. The two calls (owner), unchanged

`Linter::new` and `Linter::lint(&self, Vec<LintRequest>) -> Vec<Result<LintReport, LintError>>` keep the owner's two
calls. `new(Languages, WorkerPool, C: cache::KeptRun)` takes the caller's store in place of build 139's `Cache` enum
(spec.md section 9); `instrumented(.., C, K: Instruments, R: SessionReportPort)` is `new` with the caller's kit and
session report (the metered images and the harness; `new` passes `InstrumentsOff` and `report::off()`; owner D6). `K`
needs no bound of its own: `Instruments` is `'static` (ledger L1), so `Box<dyn LintUseCase>` over it compiles (fit.rs,
`instrumented`). `Linter` holds one private field, `Box<dyn ryo_lint::LintUseCase>`, over the private `Measured<U, K> {
inner: U, kit: K }` (`src/domain/wiring/types.rs`): its `lint` answers an empty list before any work, as build 139:

```text
        if requests.is_empty() {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:32
```

and otherwise enters `SdkPoint::LinterLint` on the kit, calls `inner.lint(requests)` once and leaves with rows in =
requests, rows out = answers. So `Linter` is not generic, the kit reaches the point, and `Linter::lint` is
`self.0.lint(requests)` and nothing after it. Every handle the composition hands down is crossed once per call, per
(root, given files), per scheduler job or per set; none per file, row or cell. `Linter` is `Send + Sync` because every
part is; `impl Debug for Linter` is written by hand (a boxed closure is not `Debug`). `executor.rs` (`LINKED`, `in_use`,
`link_executor`, `NEXT_SESSION`), the thread-local session map and the `on_owner` hop leave the SDK: the session is the
lint use case's own (lint decision 4, M19), released by lint's `impl Drop for LintUseCaseImpl<E>` on the owner thread.
Build 139's `impl Drop for Linter` goes: the owner said "no" to `retire`; dropping `Linter` drops the use case, and
lint's `Drop` does the release.

### 5b. The edge's own choices: the store, the session report, `WorkerPool`, `Workers`

These are what a caller decides and nothing below the edge may decide (the edge picks the store: perf rows 2, 52; the
binary picks the allocator: row 37). A cache is always passed, one of three, one path (owner D4: "we've worked hard to
avoid ... many paths and just hve a single one"):

| Store | Is | Who passes it (owner D4, the PM's application) | `skipped(root)` |
|---|---|---|---|
| `cache::off()` | lint's `kept_run::factory::off()`: no key, no read | a one-call process; `query::run` | none |
| `cache::memory()` | `kept_run::factory::cached(ryo_cache::outbound::cache::factory::memory(InstrumentsOff::new()))` | a linter called again (build 139's `Cache::None` there: Tastemaker's dry run, the replaying image) | none |
| `cache::at(path)?` | `kept_run::factory::cached(file(CacheLocation { directory: CacheDirectory(path), build }, InstrumentsOff::new()))` | build 139's `Cache::At(dir)` (Tastemaker's check, the warm and one-edit images) | the directory beneath the root |

Each is a `cache::KeptRun` (api.txt PORTS): lint's `KeptRunPort` plus `skipped(root)`, which answers what a walk of
that root leaves out for that store. Build 139 read the directory from the enum:

```text
    if let Cache::At(directory) = &engine.cache  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/walk.rs:32
```

so `cache::at`'s adapter holds its directory and answers build 139's `store_skip(directory, root)` (walk.rs:64-113,
moved into `resources/linter/cache/composition.rs`); `off` and `memory` answer none. The `disk_corpus` closure adds it to
the languages' skips on every walk, with no branch on which store it holds. `cache::at` takes the build identity from
the cache, `ryo_cache::outbound::cache::factory::running_build()` (build 139's read, stored.rs:446-454, ledger L57), and
answers its `CacheError` (build 139's text) where it composes the store, before the first `lint` (ledger L79; build 139
refused every request of the call inside it, session/entry.rs:297). A directory that is not UTF-8 is written lossily, as
build 139's walk read it (`to_string_lossy`, walk.rs:107). `report::{off, check_session_line, node_counters_event}`
forward lint's `session_report::factory::*`. `WorkerPool` stays opaque and keeps build 139's shape (`rayon` returns
`impl SchedulerPort`, so the pool holds it as `Arc<dyn SchedulerPort>`):

```text
/// The pool the SDK keeps opaque: a scheduler as `Arc<dyn SchedulerPort>` and its worker count.
pub struct WorkerPool(Arc<dyn SchedulerPort>, WorkerCount);  @2a207464c:crates/ryo/crates/sdk/src/domain/capacity/types.rs:11
```

`From<Workers>` and `WorkerPool::over` are in 5r. Lint's `scheduler` and project's are clones of that `Arc`: `run` once
per set, one `dyn FnMut` per job. The pool's `WorkerCount` is lint's `workers` and project's `SpreadService` count (ledger
L39); it does not size the stores (the store divides by each job's active workers, row 54).

### 5c. What it re-exports, and from whom

The rule (decision 1): the SDK defines nothing a crate below defines; every type a user writes is re-exported from its
one definition, at the resource path users write today (`ryo::linter::LintRequest`, `ryo::query::ValidateError`).
Re-exported from inbound/lint: the request, report and error types, `Glob`, `GlobSchema`, `GlobRefusal`,
`PathGlobsError` (the path globs are lint's), `MemoryBudget`, `MemoryBytes`, and `query run`'s `RunRequest`,
`RunReport`, `Heading`, `Row`, `RowLimit` (review B8) and `RunError` (ledger L54). Lint's names are written as lint
defines them: `LineColumn` (build 139's `Column`), `ProducerSelection` (`ObservationProducer`). From the concepts their
fields name: `RuleId` and `WrittenText` (plan), `ExecutablePermission`, `CorpusListing`, `FileSize` (corpus),
`ParameterName` (operators), `ObservationName`, `ObservationBindingName`, `ObservationColumn`, `RyoQlQuery`,
`QueryText`, `RefusedQuery`, `Attribution` and the catalog types (ryoql), `ProviderFault` (execute), `HostedRelation`,
`HostedColumn` and the three host names (relations), `LanguageName` (relations), `Languages`, `LanguageConnection`,
`Recognition`, `SourcePath`, `PrimaryFileRole`, `ProjectSearchScope` and `FilePath` (language; build 139's
`RelativePath`), `ColumnName`, `CellKind`, `RowCount` (table, UNPROVEN), `ByteSpan` (`Cell::Span`) and `Count`
(`LintError::HostRowWidth`), table's; `CacheError` (cache: what `cache::at` answers), `FixedNamesError` (language: what
a language's `linked` answers), `InstrumentsOff` (measure: what the images pass to `instrumented`). Folded:
`ProviderName` into `LanguageName`, `ObservationColumnName` into `ColumnName`, `ObservationKind` into `CellKind`,
`HostDeclaration` into `HostedRelation`, `HostColumn` into `HostedColumn`, `ProviderCode` into `ProviderFault`. `query`:
validate's three types (decision 1), operators' `StepCount`, `StepScope` (`BoundObservationInput.scope`) and
`OperatorName` (`ValidateReport.operators`), ryoql's `QueryView` (`RyoQlQuery::with_modules`,
`QueryModuleSource::try_new`), `RefusedKind` and `RefusalMessage` (`RefusedQuery`'s fields; Tastemaker matches a refusal
by its kind), relations' `RelationName` (ledger L56: an edge re-exports what its callers' requests and reports name,
decision 7). The five language names are `ryo::linter`'s, beside `Languages` (decision 8).

### 5d. What the SDK still defines

`Linter`, `WorkerPool`, `Workers` (5a, 5b), the `cache` and `report` factories with the trait `cache::KeptRun`, and
`query::{run, validate}` with build 139's signatures. `query run`'s table is lint's (`LintUseCase::rows` answers the
finished table, review B8): the command line composes `query run` itself (cli decision 1), so the 85 lines of shaping
(`query/run/entry.rs:46-99`) would otherwise exist twice. `RunReport.total`/`shown` use the table's `RowCount`.
`RunError` and its wording are lint's (ledger L54), so both edges print one mapping: build 139's `among` and `error`

```text
        LintError::Io { reason, .. } => RunError::Corpus { reason },  @2a207464c:crates/ryo/crates/sdk/src/resources/query/run/schemas.rs:56
```

moved whole as `RunError::from_lint(error, QueryPlurality)`: `Rule` and `MissingParameter` to `Query`, named "rule
`{id}`: " only among several queries; `Io` to `Io` (build 139's `Corpus`); `PathNotText`, `TooLarge`,
`MemoryBudgetExceeded` as they are; `Execution` and `ObservationExecution` to `Evaluate`; every other to `Language`.
`query::run` passes `QueryPlurality::Several` when its request has more than one query.

`query::run` and `query::validate` are composed per call (5r); `query::run` takes its headings from plan's
`JudgedQuery.headings`. A refused rule is worded inside the run through lint's `RefusalPort` (5r): `lint` moves the
requests into `LintUseCase::lint`, so the edge cannot ask validate after the call without copying every rule's query of
every request before every call (row 17's rounds). Build 139 words the refusal inside the session, the query in hand:

```text
    /// build 139's session asks validate for a refused rule's place (entry.rs:200), the path the refusal port keeps.
    match validate(linked, ValidateRequest { query, hosted, observations: Vec::new() }) {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:200
```

### 5e. The author surface leaves

The 569 author re-exports, the four macros and `languages::contract` go to outbound/language, as its listing records
(`pub macro ryo_sdk::{link!, fills!, reads!} -- moved here`): 757 of build 139's 3,642 api.txt lines and most of the
SDK's public items.

### 5f. Features

None. `bench-hooks` goes (spec.md section 9: the session report is an adapter passed to `instrumented`); `fixtures` goes
(F16: its users were the SDK's own tests, `ryo::cases`, the conformance kit, which moves to outbound/language, and
core/values fixtures that leave with those crates).

### 5g. Counts and what stops being public

Method: per resource, named types (struct, enum, trait, const, type) by last path segment, plus free functions, plus
inherent methods (trait-impl methods such as `clone`, `fmt`, `from` left out), plus macros, plus `pub use` lines, from
each side's `api.txt` (`cargo public-api` output; `#[doc(hidden)]` items such as `Languages::reads` are absent from it).

| Side | linter | query | operator | relation | languages | total |
|---|---|---|---|---|---|---|
| main | 78 (74 types, `lint`, `lint_with`, `new`, `prepare`) | 43 | 15 | 19 | 520 (495 `pub use`, 7 types, 15 methods, 3 macros) | **675** |
| build 139 | 70 (66 types, two paths of `print_measurement`, `new`, `lint`) | 43 | 15 | 19 | 592 (569, 7, 12, 4) | **739** |

The `# NO LONGER PUBLIC` section names each item. The ones that matter: the author surface (592 items, to
outbound/language); the describe calls (`query::describe`, `operator::*`, `relation::*`: the crate is dropped); the
`Cache` enum and `print_measurement` (F5, F1); `Linter::ledger` (the dropped step ledger); the `Drop` impl; the
duplicate paths (`query::{Cell, Slot}`, the observation types under `query`); `ryo::cases`.

### 5s. System review

- **How each part is named.** Every part is a named `*UseCaseImpl` or `*Service` type over the private marker types of
  5r, or a factory return held as `Arc<dyn ..Port>`/`Box<dyn ..>`: `disk_corpus` over `factory::ignore` (the skipped
  directories, the cache directory among them, inside) and `given_corpus` over `factory::memory`, each returning the
  corpus's own `Box<dyn CorpusPort>`; lint calls the one its request's `Corpus` variant names (build 139's
  `Corpus::Given(files) => (Authority::Given, ..)` at `session/entry.rs:480`). `Linter` holds `Box<dyn LintUseCase>`. No
  builder choice is left.
- **Re-exports for the benchmarks (A3).** `ryo::linter::{SourcePath, PrimaryFileRole, CorpusListing}`;
  `ryo::query::{ObservationBindingName, ObservationColumn}` (ryoql's one definition).
- **No Option, from the crates it re-exports.** `ryo::query::Attribution` (ryoql's `Located(QueryOrigin)` / `Unlocated`)
  is re-exported, since validate's `UnknownKind.origin` and `RefusedQuery.origin` hold it; build 139's `Some`/`None`
  match on the origin (`schemas.rs:251-266`) goes with the re-export.

### 5t. Tastemaker

Every line obeys the rules of tm-entries.md section 5.14 that reach this crate (`crate-sdk`, the `sdk` spec with its regenerated
`reexports`, `idiomatic-rust`; tm-entries.md): rows V69 and V88 FIXED.

- **No `Arc` of a client type** (V69, SDK decision 2): `impl From<Arc<rayon_core::ThreadPool>> for WorkerPool` goes; a
  caller that owns a pool builds `ryo_scheduler::outbound::scheduler::factory::rayon_over(pool, kit)` in its own
  composition and hands it with `WorkerPool::over(Arc<dyn SchedulerPort>, WorkerCount)` (`Arc<dyn ..Port>` is the form
  the rule admits).
- **The SDK's direct dependencies** (V88): the SDK re-exports vocabulary from table, relations, operators, plan, ryoql
  and execute and composes the application and outbound crates; the fix is the SDK's `internal-package-allowlist` entry
  naming exactly those packages and the edge row of the direction table reading "inbound, factories, and the vocabulary
  it re-exports" (tm-entries.md, section 3).
- `PathGlobsError` (was `GlobSchemaError`: a schema name outside a schemas.rs); `RunError` is lint's (ledger L54), its
  reasons `Message`/`ReadFailure`, its sizes `MemoryBytes`/`FileSize`.
- The compositions name use-case structs and factories by their full paths
  (`ryo_lint::inbound::use_cases::lint::use_case::LintUseCaseImpl`, `ryo_corpus::outbound::corpus::factory::ignore`,
  ..); only `src/resources/<resource>/composition.rs` names a factory (`factory-calls`).

**Files, per the `sdk` spec.**

- `src/lib.rs`: `mod resources;`, `mod domain;` and `pub use resources::{linter, query};`.
- `src/resources.rs`: the two `pub mod` lines.
- `src/resources/linter/cache.rs` (module file: `mod composition;`, `#[cfg(test)] mod composition_test;`, the trait
  `KeptRun` and `pub use composition::{at, memory, off};`), `resources/linter/cache/composition.rs` (`off`, `memory`,
  `at`, their three private adapters, `store_skip` and `normalized`), `resources/linter/cache/composition_test.rs` (main's
  8 `store_skip` cases).
- `src/resources/linter/report.rs` (module file: `mod composition;` and `pub use composition::{check_session_line,
  node_counters_event, off};`), `resources/linter/report/composition.rs` (the three session reports).
- `src/resources/linter.rs` (resource: `pub mod lint; pub mod cache; pub mod report;` and the `ryo::linter` re-exports),
  `resources/linter/lint.rs` (module file: `mod` lines only), `resources/linter/lint/entry.rs` (the one `impl Linter`:
  `new`, `instrumented`, `lint`; one inherent impl, as clippy's `multiple_inherent_impl` asks and build 139 needed an
  `#[expect]` for, entry.rs:10-13), `resources/linter/lint/composition.rs` (the private `compose(..)`: the one place
  that builds lint's use case, ports and adapters over the marker types of `src/domain/wiring/types.rs`, sheet 5r),
  `resources/linter/lint/types.rs` (`Linter`, `WorkerPool`, `Workers`, the machine's count for `From<Workers>`),
  `resources/linter/lint/contract.rs` (lint's SDK-facing contract the SDK runs).
- `src/resources/query.rs` (resource: `pub mod run; pub mod validate;` and the `ryo::query` re-exports),
  `resources/query/run.rs` and `resources/query/validate.rs` (module files: `mod` lines only),
  `resources/query/run/{entry,composition}.rs` (its composition calls the linter's `compose(..)`, as build 139's
  `query::run` called `Linter::new`, query/run/entry.rs:69), `resources/query/validate/{entry,composition}.rs`; no
  `errors.rs` (`RunError` is lint's).
- no `src/resources/languages.rs`: the five re-exports (`LanguageConnection`, `LanguageName`, `Recognition`,
  `SourcePath`, `PrimaryFileRole`) are `ryo::linter`'s, beside `Languages` (decision 8).
- `src/domain.rs`, `src/domain/wiring.rs` (module files: `mod` lines only), `src/domain/wiring/types.rs` (the eight
  private marker types, `SdkRefusal`, `Measured` and the private `SdkPoint` with its `From<SdkPoint> for
  ryo_measure::PointName`, shared by the three compositions; the `sdk` spec's `domain`, `domain-concept` and
  `domain-types` templates).

### 5j. Injection

Owner: dependency injection "makes testing so much easier"; the store must be swappable without contract changes.
PATTERN.md rule 3: long-lived collaborators go in at `new` as generic parameters (A), one environment trait once a
service holds another crate's service or more than three (B), `dyn` only at a boundary crossed once per call or file
(C); per-worker state (the worker's store, its dictionary layer) is made from an injected factory into the worker's
scratch; a method takes only the entity; only edges name concrete types.

The composition is 5r; `composition_test.rs` of the stub check (checks/stub-workspace.py) writes it out. The store
factory `ryo_store::Stores` is made once in `Linter::new` and passed to the scan's and the cross-file's `new` (a clone
shares the one budget); `LintPorts` has no `stores` field. Only this edge (and the command line) names
`ryo_store::Stores`; no library crate does.

**Surface.** Owner: "the ONLY contracts that we should see are the use cases". The SDK is an edge: its resources
(`Linter`, `query`) are the product's use cases for a Ryo user, so every listed line is public under USE CASES. It
declares no port, and its composition (5r) is private; the composition probe in `checks/stub-workspace.py` writes this
wiring.

### 5L. Leaks

Owner: "we also need to prove that language concepts and benchmark rules have no leaked into any of the ryo crates"; "we
dont want an engine built around rules we're benchmarking on". `checks/leaks.py` prints nothing over this crate's
listing, pages and every line its moves.tsv carries, read as the builder writes it (a row's `L<n> «old» -> «new»` and
`L<n> drop`).

- `tests/validate_contract.rs` read its refusal cases from the benchmark packs and their module catalogs: it moves to
  the benchmark tool (benchmarks moves.tsv; row 112 here is `left-behind: to benchmarks`), and the SDK proves promise 4
  with its own neutral cases under `tests/fixtures/validate/` (tests.tsv, the LEAK row). The old listing's two
  re-exports of the one-language relations go (row 6).

### 5df. Data flow

Owner: "we need to prove the data flow before we commit." `checks/dataflow.py` (the interface DAG) and the composition
probe (`idiomatic-sh-ryo-probe`, cold `cargo check -D warnings`) found what this section states. Build 139's mechanisms
are moved, not redesigned.

- **`Glob`, `GlobSchema`, `PathGlobsError` are re-exported from lint** (the path globs moved from corpus to lint,
  dataflow.md D19): `ryo::linter::{Glob, GlobSchema, PathGlobsError}` keep their names; the composition hands lint
  `ryo_lint::outbound::path_globs::factory::globset()`.

### 5r. The composition

This is the composition `checks/dataflow_paths.py` `compose_ports` writes and the composition probe type-checks, spelled
with the SDK's own marker names, each generic over the kit; `edges/sdk/fit.rs` compiles it as written here (`compose`,
`instrumented`, `rows`), 0 errors, 0 warnings. Every line is build 139's wiring moved, not a new mechanism; every
constructor is its listing's.

**The private `compose(languages, scheduler, workers, cache, budget, report, kit) -> LintPorts<SdkLint<K, B>>`**
(`src/resources/linter/lint/composition.rs`, the one file that names a lint factory), called by `Linter::new`,
`Linter::instrumented` and `query::run`:

1. `skips = languages.skipped()` (decision 4) is read first, its keys copied into `Vec<Box<str>>`, then
   `port: Arc<dyn ryo_language::LanguagePort> = Arc::new(ryo_language::outbound::language::factory::linked(languages,
   kit.clone()))`.
2. `kit` = `ryo_measure::InstrumentsOff::new()` from `Linter::new` and `query::run`, the caller's `K` from
   `instrumented`; a clone goes to every service's `new`. `stores = ryo_store::Stores::new(ColumnPoolService::new(),
   kit.clone())`, once (row 54); clones to the scan and the population, the original to the cross-file.
3. Eight private marker types in `src/domain/wiring/types.rs` (Files, below), named by this edge and no library crate
   (PATTERN.md section 7), each generic over the kit `K`:
   `SdkSyntax<K>: SyntaxEnv { Instruments = K }` (the parser reads no operator word, ledger L29);
   `SdkLower<K>: LowerEnv { Compare = CompareService<K>, Catalog = CatalogService, Operators =
   OperatorCatalogService<K>, Passes = PassesService<K>, Partition = PartitionService<K>, Instruments = K }`;
   `SdkLoad<K>: LoadEnv { Parse = ParseService<SyntaxService<SdkSyntax<K>>, K>, Lower = LowerService<SdkLower<K>>,
   Prepare = PrepareService<K>, Instruments = K }` (each rule's own load-time plan, ledger L24);
   `SdkCheck<K>: CheckEnv { Syntax = SyntaxService<SdkSyntax<K>>, Catalog = CatalogService, Operators =
   OperatorCatalogService<K>, Instruments = K }` (validate's, ledger L29);
   `SdkBind<K>: BindEnv { Lower = LowerService<SdkLower<K>>, Prepare = PrepareService<K>, Instruments = K }`;
   `SdkScan<K>: ScanEnv { Stores = Stores<ColumnPoolService, K>, ScreeningPass = ScreeningPassService<ScreenUseCaseImpl<
   ClausesService<K>, WitnessRunService<K>, K>, K>, Run = RunService<KernelsService<CompareService<K>, K>,
   StopsService<K>, K>, Bind = BindService<SdkBind<K>>, PrepareScreens = PrepareScreensUseCaseImpl<PriceService<K>,
   CompareService<K>, K>, Locate = LocateService<K>, Instruments = K }`;
   `SdkCrossFile<K, B>: CrossFileEnv { Stores, Run, Locate as the scan's, Spread = SpreadService<K>, Budget = B,
   Instruments = K }`;
   `SdkLint<K, B>: LintEnv { Scan = ScanUseCaseImpl<SdkScan<K>>, Receive = ReceiveUseCaseImpl<K>, CrossFile =
   CrossFileUseCaseImpl<SdkCrossFile<K, B>>, Spread = SpreadUseCaseImpl<K>, Instruments = K }`.
   The cross-file pair is also generic over the budget `B`: `UnboundedBudget` behind `Linter::new`, lint's
   `resident_memory(sysinfo(memory))` behind `query::run` (project spec 5.3: "`UnboundedBudget` at the lint edge, lint's
   resident-memory budget at the rows edge"), an opaque `impl RuleBudget` that no environment can name, so the marker
   takes it as a parameter the compiler fills.
4. `LintPorts<SdkLint<K, B>>`, each field built once:
   - `languages: Arc::clone(&port)`;
   - `load: Arc::new(ryo_lint::outbound::load::factory::programs(LoadService::<SdkLoad<K>>::new(ParseService::new(
     SyntaxService::new(kit), kit), lower, PrepareService::new(kit), kit)))`, where `lower` is
     `LowerService::<SdkLower<K>>::new(CompareService::new(kit), CatalogService::default(),
     OperatorCatalogService::new(kit), PassesService::new(kit), PartitionService::new(kit), kit)` (each `kit` a clone);
   - `population: Arc::new(ProjectPopulationUseCaseImpl::new(Arc::clone(&port), stores.clone(), kit))` (held directly,
     pick 4);
   - `scan: ScanUseCaseImpl::<SdkScan<K>>::new(ScreeningPassService::new(ScreenUseCaseImpl::new(ClausesService::new(kit),
     WitnessRunService::new(kit), kit), kit), run, stores.clone(), BindService::<SdkBind<K>>::new(lower,
     PrepareService::new(kit), kit), PrepareScreensUseCaseImpl::new(PriceService::new(kit), CompareService::new(kit),
     kit), LocateService::new(kit), kit)`, where `run` is `RunService::new(KernelsService::new(CompareService::new(kit),
     kit), StopsService::new(kit), kit)` (ledger L66, L47);
   - `receive: ReceiveUseCaseImpl::new(kit)`;
   - `cross_file: CrossFileUseCaseImpl::<SdkCrossFile<K, B>>::new(Arc::clone(&port), stores, run,
     LocateService::new(kit), SpreadService::new(Arc::clone(&scheduler), workers, kit), budget, kit)` (ledger L39);
   - `disk_corpus: Box::new(move |root, given| Box::new(ryo_corpus::outbound::corpus::factory::ignore(RootPath(
     root.0.clone()), given, SkippedDirectories(skips + cache.skipped(root)), kit)))`: the store's own directory beneath
     the root is build 139's `store_skip` (walk.rs:31-36), answered by the store it was handed (5b), the 8 restored
     cases of tests.tsv; the closure holds an `Arc` of the store, the other `Arc` is `kept_run`;
   - `given_corpus: Box::new(move |given| Box::new(ryo_corpus::outbound::corpus::factory::memory(given,
     GivenProjectInventory::default(), kit)))`; each called once per (root, given files) per call (decision 3);
   - `globs: Arc::new(ryo_lint::outbound::path_globs::factory::globset())`;
   - `kept_run`: the caller's store as `Arc<dyn KeptRunPort>` (5b; row 2);
   - `session_report`: `Arc::new(report::off())` from `new` and `query::run`, `Arc::new(report)` from `instrumented`;
   - `refusal: Arc::new(SdkRefusal(validate))` (below), `validate` composed as `query::validate` composes it over a
     clone of `port` (`Arc::clone(&port)`, never `languages`, which `linked` took);
   - `spread: SpreadUseCaseImpl::new(Arc::clone(&scheduler), workers, kit)` (ledger L51); `scheduler`, `workers`: the
     pool's `Arc<dyn SchedulerPort>` and its `WorkerCount`; `instruments: kit`.

**`Linter::new(languages, pool, cache)`** and **`Linter::instrumented(languages, pool, cache, kit, report)`**, the one
`impl Linter` in `src/resources/linter/lint/entry.rs`: enter `SdkPoint::LinterNew` on the kit, `compose(languages,
scheduler, workers, cache, UnboundedBudget::new(), report, kit.clone())`, `LintUseCaseImpl::new(ports)`, leave, and hold
`Linter(Box::new(Measured { inner, kit }))`: the one private field is `Box<dyn ryo_lint::LintUseCase>`, crossed once
per `lint` call. `new` is `instrumented` with `InstrumentsOff::new()` and `report::off()`. `Linter::lint(&self,
requests)` is `self.0.lint(requests)` and nothing after it (C3, row 17); `Measured` answers an empty round before any
work and measures the rest (5a).

**`impl From<Workers> for WorkerPool`** is
`WorkerPool(Arc::new(ryo_scheduler::outbound::scheduler::factory::rayon(started, kit)), started)` with `started =
WorkersToStartUseCaseImpl::new(machine, kit).workers_to_start(WorkersAsked(asked))` and `kit =
InstrumentsOff::new()`, `machine` the machine's count read here as build 139's `build_pool` reads it (scheduler A2:
`workers_to_start` is a use case). A metered image that wants the scheduler measured builds `rayon(.., its kit)` itself
and hands it with `WorkerPool::over`.
**`WorkerPool::over(scheduler, workers)`** only holds what the caller built (decision 2): it builds nothing. Tastemaker
and tools/benchmark build `rayon_over(pool, kit)` over their own `Arc<ThreadPool>` (scheduler api.txt) and depend on
`ryo_scheduler` for it.

**`query::run(languages, pool, memory, request)`** (`src/resources/query/run/composition.rs`) calls the linter's
`compose(languages, scheduler, workers, cache::off(), resident_memory(sysinfo(memory)), Arc::new(report::off()),
InstrumentsOff::new())` (one call keeps nothing, owner D4; the rows edge's budget, ledger L55), as build 139's
`query::run` built a `Linter` per call:

```text
    let linter = sdk::Linter::new(languages, pool.clone(), sdk::Cache::None);  @2a207464c:crates/ryo/crates/sdk/src/resources/query/run/entry.rs:69
```

then `RowsUseCaseImpl::new(RowsPorts { lint: ports, memory: Arc::new(ryo_lint::outbound::memory::factory::sysinfo(memory))
})` (a second `sysinfo` over the same budget) and calls `rows(request)` once (the edge holds `Box<dyn RowsUseCase>`),
mapping a refusal with lint's `RunError::from_lint(error, plurality)` (5d). **`query::validate(languages, request)`**
builds `ValidateUseCaseImpl::new(ValidatePorts { check:
Arc::new(ryoql(CheckService::<SdkCheck<K>>::new(SyntaxService::new(kit), CatalogService::default(),
OperatorCatalogService::new(kit), kit))), judge: Arc::new(plan(lower)), language:
Arc::new(linked(languages.clone(), kit)), instruments: kit })` with `kit = InstrumentsOff::new()` and calls
`validate(request)` once. The query calls take no kit of the caller's.

**The refusal: build 139's place, through a port lint declares.** Build 139 words a refused rule inside the session,
the rule's query in hand, and asks validate only on that path:

```text
    match validate(linked, ValidateRequest { query, hosted, observations: Vec::new() }) {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:200
```

The edge cannot ask after the call (`lint` moves the requests, so the query and the declarations are gone), and asking
on a copy would copy every rule's query of every request before every call (row 17's rounds). The session is lint's
(lint decision 4), so the question goes through a port lint declares because lint uses it (A3) and lint may not import
inbound/validate:

```text
/// The port lint declares and the SDK implements over validate, to word a refused rule.
pub trait ryo_lint::RefusalPort: Send + Sync
/// Takes the refused rule's query and the request's host relations; answers the spanned refusal or none.
pub fn ryo_lint::RefusalPort::refusal(&self, ryo_ryoql::RyoQlQuery, &[ryo_relations::HostedRelation]) -> ryo_lint::Refusal
/// What the refusal port answers: spanned or unspanned.
pub enum ryo_lint::Refusal
pub ryo_lint::Refusal::Spanned(ryo_ryoql::RefusedQuery)
pub ryo_lint::Refusal::Unspanned
LintPorts holds `pub refusal: std::sync::Arc<dyn ryo_lint::RefusalPort>`
```

Lint calls it only for a rule lowering refused, past `MissingParameter` and the kind check (build 139's order,
`rule_error`; a lint load runs no typed check of its own, owner D3), moving the rule's query and lending the request's
declarations; `Spanned(error)` makes `LintError::Rule { id, error }`, `Unspanned` keeps `Unrunnable { id, reason }`. The
SDK's private `struct SdkRefusal<V>(V)` with `impl<V: ValidateUseCase> RefusalPort` answers `validate(ValidateRequest {
observations: Vec::new(), text: query, hosted: hosted.to_vec() })` as build 139 maps it, every refusal `Rule`:

```text
        Ok(_) | Err(ValidateError::Catalog { .. }) => sdk::LintError::Unrunnable { id, reason },  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:201
```

`Err(Refused { error })` and `Err(Uncompilable { error })` are `Spanned(error)`; `Err(UnknownKind { reason, origin })`
is `Spanned` of the `RefusedQuery` ryoql makes from `CheckError::Located { origin, error: Invalid { span: origin.span,
message: reason } }` when the origin lies outside the root text (a module, or a trace), else from `CheckError::Invalid {
span: 0..the root text's length, message: reason }`, as build 139's SDK printed it (query/validate/schemas.rs:248-262);
only `Ok(_)` is `Unspanned` (validate has no `Catalog` refusal; ledger L87, requests/validate.md V2). The declarations
are copied on the refusal path only, where build 139 also builds a fresh list (`hosted.iter().map(..) .collect()`,
session/entry.rs:188-199). No `Option` crosses; no request is copied before the call.

**Files.** Section 5t's list. The private marker types, `SdkRefusal` and `Measured` are shared by three functions
(`Linter::new`, `query::run`, `query::validate`), so they sit where the `sdk` spec puts a value more than one function
shares: the SDK's own domain, `src/domain/wiring/types.rs` (module files `src/domain.rs` and `src/domain/wiring.rs`,
`mod` lines only), each composition importing them from `crate::domain::wiring`, never from a sibling function; they are
crate-private and name no factory. `src/resources/languages.rs` is not built: the five `pub use` lines are
`ryo::linter`'s (decision 8, accepted as pick 10), so Tastemaker's `hollow-artifacts` has no file of only imports to
refuse.

**Manifest (moves row 3).** `[dependencies]`: the 18 Ryo crates of section 9 and no outside crate (the SDK defines no
error: `RunError` is lint's); no `[features]` (F1, F16);
`[dev-dependencies]`: `tempfile`, `idiomatic-sh-ryo-toml` (the carried integration tests' language; an edge's tests may
link a language, checks/leaks.py), `idiomatic-sh-ryo-lint` with `fixtures` (the lint contract, tests.tsv),
`idiomatic-sh-ryo-scheduler` with `fixtures` (its `CountingSchedulerFake` for the `WorkerPool::over` test), `dhat` (the
profiler that test runs under, ledger L78),
`idiomatic-sh-ryo-measure` with `fixtures` (`RecordingInstruments`: the active-workers test counts
`store.factory.worker`, and `sdk_enters_every_point`), `divan` (the PROFILE bench); `[[bench]] name = "performance",
harness = false`.

**Tastemaker paths (E3).** The `idiomatic-rust` placement's `test-contracts` (tip `crates/ryo/tastemaker.toml:125`;
tm-entries.md section 4 row 125 keeps "the 35 SDK paths of line 125") hard-codes 36 `ryo::` paths. Its new version, for
this listing: kept as they are: `ryo::linter::{CaseSource, Cell::File, Cell::Text, Corpus, Glob, Glob::try_from,
Languages, LintRequest, MemoryBudget, Rule, RuleApplicability::Always, RuleId, Slot::Is, SourceLanguage::Recognized,
SourceText, WorkerPool, WorkerPool::from, Workers}`, `ryo::query::{RowLimit, RunRequest, RyoQlQuery, ValidateRequest,
run, validate}`; renamed: `ryo::languages::Language` -> `ryo::languages::LanguageConnection`,
`ryo::linter::RelativePath` -> `ryo::linter::FilePath`, `ryo::linter::lint` -> `ryo::linter::Linter::lint`,
`ryo::query::ValidateError::Invalid` -> `ryo::query::ValidateError::Refused`, `ryo::linter::Cache` ->
`ryo::linter::cache::{off, memory, at}`; gone: `ryo::languages::ReadItem` (outbound/language's),
`ryo::operator::{DescribeRequest, describe, list}`, `ryo::relation::{DescribeRequest, describe, list}` ("crate? delete
both."). The entry is shared (tm-entries.md), so the edit is listed in the contract review, "Needs other crates".

**The rule tests.tsv's Tastemaker row relies on (E4), drafted.** `the-sdk-picks-nothing-below` 0.1.0, a product rule
beside `env-beside-struct` (tm-assets/tastemaker/rules): intent: the edge keeps no process-global state and picks no
allocator, so the caller's choices (the cache, the pool) reach the composition only as `Linter::new`'s arguments
(promise 5; build 139's `LINKED`/`NEXT_SESSION` statics and thread-local session map are what it refuses); include
`crates/edges/idiomatic-sh-ryo-sdk/src/**/*.rs`, exclude `**/*_test.rs`; a finding for each `static` item, each
`thread_local!` call, each path naming `OnceLock`, `LazyLock` or `OnceCell`, and each `#[global_allocator]` attribute.
Scenarios: a `static LINKED: OnceLock<..>` in `lint/entry.rs` is refused; the same in a `*_test.rs` passes; a `const`
passes. It is placed in tm-entries.md.

## 6. Proof it brings

| Proof | Source | Fate |
|---|---|---|
| the 42 lint integration tests (8 files) | tip `crates/ryo/crates/sdk/tests/` | **carried as they are**, paths of re-exported types updated. They are the end-to-end seam of the public surface with a real language (toml); inbound/lint cannot run them because it cannot compose (edges compose). `a_lint_leaves_what_the_cache_keeps_on_disk_before_it_returns` (`lint_cache.rs:109`) is perf row 52's gate |
| `a_rule_without_an_id_is_refused_where_the_id_is_made`, `a_glob_that_is_not_one_is_refused_where_it_is_made` | `lint_refusals.rs:93`, `:99` | **carried, and at risk**: plan drafts `RuleId(pub Box<str>)` and corpus `Glob(pub Box<str>)`, public fields with no check, so both would fail to compile as written (decision 5) |
| `validate_contract.rs` (2) | tip | **restated**: `ValidateError` becomes validate's `Refused { error }` (decision 1) |
| the unit tests of the four catalog verbs and `query run`/`validate` schemas (21) | tip `src/resources/**/*_test.rs` | `query run` schemas (1) and entry (2) **carried**; the other 18 test schema mapping that the draft deletes (re-export instead of mirror): validate's two (`succeeds`, `fails`) are restated in validate's use_case_test.rs; the rest go with the mapping or with describe (dropped) |
| `walk_test.rs` (1), `entry_test.rs` (1: the linked executor counts rounds and closed sessions), the test in `session/entry.rs` | tip | the walk test to outbound/corpus; the linked-executor test **goes** with the link point (its property, one round per call, becomes a lint seam test); the session test to inbound/lint |
| main's 8 `store_skip` cases | main `crates/ryo/crates/sdk/src/resources/linter/lint/composition_test.rs` | **restored** here, against `store_skip` in `resources/linter/cache/composition.rs`: `cache::at`'s `KeptRun::skipped` answers the cache directory beneath the root and the `disk_corpus` closure adds it (5b, decision 3); the tip moved the function to `walk.rs` and has no table for it; each row a plain `#[test]` |
| the trybuild runner and its 14 cases | tip `tests/compile_fail.rs`, `tests/ui/` | to outbound/language with the macros (its sheet section 6) |
| missing | — | a seam test that a rule refused by lint is answered `Rule { id, error }` through `RefusalPort` (`SdkRefusal`) for every validate refusal, and `Unrunnable` when validate accepts (ledger L87); a test that a request with fewer files than workers opens each store with the active count (row 54) |
| missing | — | a test that `Linter` and `WorkerPool` are `Send + Sync` (Tastemaker keeps the linter in a `OnceLock` shared across threads); a test that `lint(vec![])` answers `vec![]` before any work and enters no point; a test that `cache::at` answers an unidentified build where it is composed (ledger L79); a walk test over `cache::at` and a reuse test over `cache::memory()` (owner D4); a `compile_fail` doctest that `Linter` exposes no third method (the tip has two for removed names, `types.rs:123-128`) |

## 7. Perf gains it carries

From `perf-gains.tsv`, the rows whose concept or files touch the SDK: rows 2, 17 and 52 (the SDK edge), and rows 6, 10,
13, 37 and 54, whose crate columns name other crates but whose files or callers sit in the SDK at the tip:

| Row | Gain (measured) | What in the draft keeps it |
|---|---|---|
| 2 | bench composition in the product; kept store holds the session (Django kept cache 690 KB -> 290 MB; product check 52.4 s and 291 MB before plain composition; defect ryo-fmx3.1.11.14 open) | the kept-run adapter is the only knob and the edge's: `cache::off()` keeps nothing, `cache::at(path)` keeps over the cache's `file(..)`; built once by the caller and held as `Arc<dyn KeptRunPort>`, read and kept once per call. What the kept cache holds is decided behind the cache's port (cache sheet); no plan or frontier column crosses the SDK. A new mode (row 53's findings-only mode) is a new adapter, not a break |
| 17 | the Tastemaker check submits its calls in rounds (Ryo part 29.013 -> 25.541 CPU-s) | `Linter::lint(Vec<LintRequest>) -> Vec<Result<..>>` verbatim; it is one call into `LintUseCase::lint(Vec<..>)`, which spreads the list over workers. (ADV) Only with the `refuse` part (5d): wording refusals after the call, as first drafted, needs a copy of every rule's query per request per call |
| 37 | allocator swap and per-worker pools (jemalloc -14 to -17%) | the SDK names no allocator (`#[global_allocator]` is in the command line, the benchmark, the lint images and Asymptote only, by `git grep` at the tip) and keeps none; the pools are the store's, opened per job on the job's thread by the scan from its injected store factory |
| 52 | plain composition; teardown skipped by forgetting the services (CPU 52.4 -> 29.7 s; store 291 MB -> 2,477,287 bytes) | the documented promise of `lint` stays: when it returns, everything the cache keeps is on disk, so a host may `std::mem::forget` the linter (Tastemaker does: `std::mem::forget(composed);  @2a207464c:crates/tastemaker/cli/src/resources/workspace/check/command.rs:82`) or `process::exit` (the lint image: `exit_process(outcome)  @2a207464c:crates/ryo/crates/executor/benches/lint_image/main.rs:204`). No `Drop` impl of the SDK does work |
| 54 (crate column store; scheduler) | per-worker pool budget (ten workers, peak down 7 to 10%; the one-worker 1,257.5 -> 480.1 MiB is row 7's) | `Stores::new(..)` once in `new`; the scan opens each job's store with the workers active in it, as build 139's `PoolBudget::for_workers(shards.len())`, so a round with fewer files than workers keeps half or all of the pool, not a tenth (store S3) |
| 6, 10 (SDK files at the tip) | one admission per pack; request keys once per rule text | (ADV) the SDK's `admit`, `call_cache.rs` and `sdk_request.rs` leave for lint and cache; the SDK hashes and admits nothing, so the tip's double admission (row 6) goes |
| 13 (parked) | frozen prepared set shared by workers | (ADV) `Linter: Send + Sync`: every handle is `Send + Sync`; the prepared set is lint's |

**Under this draft, which of the 48 history changes would have landed inside the SDK alone?** None of the measured ones:
the SDK holds no hot code. Row 2's edge part (picking the mode) and row 52's (relying on "on disk before return") are
each a change of one caller (Tastemaker) plus the cache crate; row 17 is Tastemaker plus lint. **Which would still cross
into another crate through the SDK?** Only a new edge choice: a new cache mode (row 53) is a new kept-run adapter in
lint and the cache crate; a pool shared differently (row 13, parked) touches nothing here beyond what `WorkerPool`
already carries. At the tip the opposite held: rows 10 (call cache), 13 (workers), 14 (warm store) and 17 all edited
`sdk/src/resources/linter/lint/session/*`, because the driver sat in the edge.

## 8. Benchmarks that cover it

| Benchmark | What it calls in the SDK today (tip) | After the draft |
|---|---|---|
| lint images `vec`, `vec_ts`, `vec_rust` (`executor/benches/lint_image`, own workspace) | `ryo::linter::{Languages, Linter::new, lint, Workers -> WorkerPool, Cache::{None, At}, LintRequest, Corpus::Listed, RelativePath, ProjectSearchScope, SourceLanguage::Named, Rule, RuleApplicability, Glob::try_from, RuleId::try_from, Slot, Cell::{File, Span}, LintReport, LintError, print_measurement}`, `ryo::query::{QueryModuleCatalog, QueryModuleSource, RyoQlQuery::with_modules}`, `ryo::languages::Language`; feature `bench-hooks` (`ryo = { package = "idiomatic-sh-ryo-sdk", path = "../../../sdk", features = ["bench-hooks"] }  @2a207464c:crates/ryo/crates/executor/benches/lint_image/Cargo.toml:28`) | the same paths and calls, except: `RelativePath` is written `FilePath`; `ryo::languages::Language` becomes `ryo::linter::LanguageConnection`; `Cache::At(dir)` becomes `cache::at(dir)?` (the warm and one-edit images), `Cache::None` becomes `cache::off()` (the cold images) or `cache::memory()` (the image that replays the check) (owner D4); `print_measurement` becomes `report::check_session_line()` passed to `Linter::instrumented` with `InstrumentsOff` and its `write` on a kept clone (owner D6); `RyoQlQuery::with_modules` and `QueryModuleSource::try_new` take `ryo::query::QueryView`; no `bench-hooks` feature; `Cell::Span`'s fields read the same (`start.0`, `end.0`). The images move to `tools/` with the benchmark (plan section 4) and keep calling only the SDK, so nothing internal they reach can move under them |
| the Tastemaker check (`tm` image, Tastemaker's live benchmark project, `bench-hooks`) | `Linter::new` over `WorkerPool::from(Arc<ThreadPool>)`, `lint` in rounds, `Cache`, `query::{validate, describe}`, `operator::{list, describe}`, `relation::{list, describe}`, `Languages`, `print_measurement`; `ValidateError::{Catalog, UnknownRelation}` matched | Tastemaker stays pinned to build 139's Ryo in this build, so its check measures the old SDK. When it moves: the two matched variants become `ValidateError::Refused { error }` (decision 1), `WorkerPool::from(Arc<ThreadPool>)` becomes `WorkerPool::over(rayon_over(pool), ..)`, and its `query::describe`, `operator::*`, `relation::*` calls are removed with the describe crate; Tastemaker's `library-surface` allowlist gets a new version naming these paths |
| Ruff, Clippy, Oxlint linter benchmarks (through `benchmark`'s local engine adapter and `benchmark_contracts`) | `Linter::new` (2 sites), `lint`, `RuleId`, `RelativePath`, `SourceText`, `Skipped`, `SkipReason`, `ObservationProducer`, `HostDeclaration`/`HostColumn`/`HostKind` (Ruff), `query::validate`, `RyoQlQuery::try_from`, `QueryModuleCatalog::try_new`, `ryo::languages::{LanguageName, SourcePath, PrimaryFileRole}` | the same through the SDK, `HostDeclaration` written as `HostedRelation`, `HostColumn` as `HostedColumn` (ADV), `RelativePath` as `FilePath`, `ObservationProducer` as `ProducerSelection`; `ryo::languages::{LanguageName, SourcePath, PrimaryFileRole}` are written `ryo::linter::*` (decision 8) |
| the benchmark's evidence reader | the tracing target string `"ryo::node_counters"` (`const NODE_COUNTERS_TARGET: &str = "ryo::node_counters";  @2a207464c:crates/ryo/crates/benchmark/src/outbound/engine/adapters/local/writer.rs:24`), emitted by the SDK's session (`tracing::event!(name: "run", target: "ryo::node_counters", tracing::Level::INFO, runs = runs, nodes = nodes);  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:405`) | emitted by inbound/lint with the same target and fields: a string contract between two crates that no type holds; it must be named on the lint sheet and in the benchmarks sheet |
| `sdk/benches/performance.rs` | an empty divan main at both revisions | rewritten as the PROFILE bench: `linter/new`, `linter/lint`, `query/run`, `query/validate` at N and 4N (brief item 10) |

## 9. Checks

IMPORTS: lint,validate,programs,ryoql,plan,operators,relations,table,tree,screen,execute,project,language,store,cache,corpus,scheduler,measure

The edge composes `ryo_measure::InstrumentsOff` in `Linter::new` for the product and gate images and takes the
caller's kit in `Linter::instrumented` for the metered images.

CROSSED: per request

- Imports: an edge imports inbound and "the factories of the crates they compose" (the plan's first draft). Every Ryo
  crate above is either inbound or composed here; `table` and `relations` are named only through re-exports. Outside
  Ryo: none (`RunError` and its `thiserror` impls are lint's); globset, blake3, rustc-hash and tracing leave with the
  code that used them (to corpus, cache, lint and lint). Not `ryo_symbols`, not the languages.
- No layout word in a signature: none of the 125 public lines names a column store, row slot, `Vec<Vec<u64>>`, `Batch`,
  `World` or `Live`.
- Crossed: once per `lint` call into `LintUseCase::lint` (and once per `query` call).
  The handles the SDK hands down are `dyn` because they cannot be named otherwise (5a): the kept run (once per
  call), the scheduler (`run` once per set, one `dyn FnMut` per job), the corpus factories (once per distinct root and
  given files), the refusal port (once per refused rule). No per-file, per-step, per-row or
  per-cell crossing passes through the SDK, and no request or report is copied.
- Direction rule to update: `edges-apart` (`crates/ryo/tastemaker.toml:36`) says the command line depends on no SDK
  crate, yet `ryo_sdk = { package = "idiomatic-sh-ryo-sdk", path = "../crates/sdk" }  @2a207464c:crates/ryo/cli/Cargo.toml:22`.
  How the rule passes today is not checked; after the draft the command line composes `inbound/lint` itself and drops
  the SDK (command-line sheet).

## 10. Decisions for the owner

1. **Re-export, or keep the SDK's own public copies?** Example: the tip's `query::ValidateError` is a 7-variant mirror
   of query_language's `TypecheckError`, kept in step by `validate/schemas.rs` (318 lines); Tastemaker matches
   `ValidateError::Catalog` (`adapter.rs:99`). Why it matters: copies are a second definition of each concept ("one
   definition per concept") and the mapping code is where drift lives; re-exports make every inbound type a public
   promise of the SDK, so a change in inbound/lint is an SDK semver change. What we get by re-exporting: the schema
   mapping goes (validate 318, relation 157, operator 140, lint 59, describe 52: about 700), 111 names have one owner
   each, and the lint and validate sheets already assume it. One inconsistency had to be settled either way: lint's
   `LintError::Rule` and `query::validate`'s `ValidateError::Refused` must carry one shape for one refused query. The
   lint listing now carries `RefusedQuery` in `Rule`, as validate does, so `ryo::linter::CheckError` is not re-exported.
   **Pick: re-export.** The review confirms it for validate (section B, "SDK wins":
   `ryo::query::{ValidateRequest, ValidateReport, ValidateError}` are validate's, `StepCount` plan's). Accepted (owner:
   accept all picks for now): the SDK re-exports the lower crates' types; the mapping code goes.
2. **Keep `From<Arc<rayon::ThreadPool>> for WorkerPool`?** Example: Tastemaker builds the linter over its own pool
   (`adapter.rs:75`), so one pool serves the whole check. Why: it puts a rayon type in the SDK's public API (the
   scheduler sheet flags it), so a rayon major version is an SDK major version. What we get by keeping it: one pool per
   process for every host that already has one. Tastemaker's `no-sync-in-public-api` and `client-at-adapter` refuse a
   client type in the public API. **Outcome: drop it and add `WorkerPool::over(Arc<dyn SchedulerPort>, WorkerCount)`**:
   Tastemaker builds `rayon_over(pool, kit)` in its own composition, so still one pool in one process, and `WorkerPool`
   keeps build 139's `Arc<dyn SchedulerPort>` (`rayon_over` returns an opaque type). Accepted (owner: accept all picks for
   now): `From<Arc<rayon::ThreadPool>> for WorkerPool` is dropped; `WorkerPool::over(Arc<dyn SchedulerPort>,
   WorkerCount)` is added.
3. **The corpus is per request.** Example: the corpus needs the request's root and given files, and main built it
   inside the per-call composition (`composition.rs:103`), but lint's parts are fixed at `Linter::new`, before any
   request exists. **Settled (review B7): lint takes two corpus factories**, `disk_corpus: Box<dyn Fn(&RootPath,
   Vec<CorpusFile>) -> Box<dyn CorpusPort> + Send + Sync>` over `factory::ignore` and `given_corpus` over
   `factory::memory`, each called once per (root, given files) per call, each request's listing the argument of
   `inventory` (outbound/corpus decision 6); the cache directory skip (`store_skip`) is read in the disk closure from
   the store it was handed (`KeptRun::skipped`, decision 13).
4. **What `ryo::languages` keeps.** Example: Tastemaker's command line calls `linked().reads(&scenario) !=
   ryo::languages::Recognition::Declines` (`create/composition.rs:45`) and `linked().skipped()`; the benchmark calls
   `language.primary_role(ryo::languages::SourcePath(..))`. `reads` and `skipped` are `#[doc(hidden)]` inherent methods
   of the SDK's `Languages`, which moves to outbound/language, whose listing does not carry them. Why: an inherent
   method can only live with its type. What we get: users link languages through three names (`LanguageConnection`,
   `LanguageName`, `Recognition`) and the language crate owns everything about a language. **Pick: `reads` and `skipped`
   become public methods of `ryo_language::Languages`** (on the language listing); the benchmarks write `SourcePath` and
   `PrimaryFileRole`, so they are re-exported too (five names, decision 8). Accepted (owner: accept all picks for now):
   `ryo::languages` keeps three names (`LanguageConnection`, `LanguageName`, `Recognition`); `reads` and `skipped`
   become methods of the language crate's `Languages`.

5. **One home for query text and for the checked names.** Example: `RyoQlQuery::try_from`, `RyoQlQuery::with_modules`,
   `QueryModuleCatalog::try_new` and `QueryModuleSource::try_new` are called by all three linter benchmarks, the lint
   images, the command line and Tastemaker; the ryoql listing has `QueryBundle` opaque with no constructor and no
   catalog types. Likewise `RuleId::try_from` refuses blank text and `Glob::try_from` refuses a bad glob today, but plan
   and corpus draft `RuleId(pub Box<str>)` and `Glob(pub Box<str>)`. Why: a user must be able to make a query, an id and
   a glob, and an invalid one must be refused where it is made (two carried tests prove it). What we get: the
   constructors live with the type they make, the SDK re-exports them. **Pick: ryoql defines `RyoQlQuery` (the name
   users write; `QueryBundle` renamed) with its constructors and the catalog types; plan's `RuleId` and corpus' `Glob`
   get private fields with `TryFrom` and their schema errors.** The ryoql listing defines `RyoQlQuery` and the catalog
   types, plan's `RuleId` and lint's `Glob` (`TryFrom<GlobSchema>`) have private fields, and both schema errors are
   listed. Accepted (owner: accept all picks for now): ryoql defines `RyoQlQuery` and the catalog types; plan's `RuleId`
   and corpus' `Glob` get private fields with checked construction.
6. **The SDK's eight UNPROVEN names, now that the table spike failed.** Example: `ryo::linter::ColumnName`,
   `CellKind`, `ryo::query::RowCount` and the `ByteSpan` inside `Cell::Span` are `ryo_table`'s (`FindingColumn.name`,
   `ObservationColumn.kind`, `RunReport.total`). Why it matters: the spike (variant B +0.49% dagster against +0.2%)
   failed on readers built per cell, not on these names, and nothing reads a table through the SDK: the names are
   decoded once per finding when a call ends. But a re-scoped or dropped table contract would leave eight public
   SDK names on an unagreed crate. What we get: one home for each name whatever the reader becomes. **Pick: keep the
   four vocabulary types in `ryo_table` even if its read contract is reshaped; if the crate itself goes, they move to
   `ryo_relations` (whose `host_cell_kind` already answers `CellKind`), never back to SDK copies.**
   Accepted (owner: accept all picks for now): the eight table names stay in `table`; never SDK copies.

7. **The edges row: may an edge re-export the lower types its inbound requests and reports name?** Example: the plan's
   first draft allows an edge "inbound, plus the factories of the crates they compose", yet `ryo::linter`
   re-exports `ryo_plan::RuleId`, `ryo_table::{CellKind, ColumnName, RowCount}`, twelve ryoql types and, after this
   review, `ryo_corpus::CorpusListing`, `ryo_language::{SourcePath, PrimaryFileRole}` (35+ lines). Why: a user cannot
   build a `LintRequest` without naming them, and a private SDK copy of each is the translation layer the owner removed.
   What we get: one definition per concept, the user-facing names unchanged. Pick: **widen the row to "inbound, the
   factories of the crates they compose, and re-exports of the types an inbound request or report names"**;
   `check-graph.py` already allows it. Accepted (owner: accept all picks for now): the rule is widened: an edge may also
   re-export the types an inbound request or report names.

8. **Does `ryo::languages` stay a resource of five re-exports, or do they join `ryo::linter`?** Example: decision 4
   (accepted: "`ryo::languages` keeps three names") left `src/resources/languages.rs` holding only `pub use
   ryo_language::{LanguageConnection, Recognition, PrimaryFileRole, SourcePath}` and `pub use
   ryo_relations::LanguageName` (five: added `SourcePath` and `PrimaryFileRole`, which the benchmarks write, before the
   acceptance named three). Why it matters: a file of only imports is what the `sdk` spec's `hollow-artifacts` rule
   refuses, so the work order's `tm check` line cannot pass, and check-files.py (review D2) finds no `languages/`
   directory beside it; a resource with no verb is also what the spec's `verb-resolves` does not expect. What we get
   by folding: the five names at `ryo::linter::{LanguageConnection, LanguageName, Recognition, SourcePath,
   PrimaryFileRole}`, beside `ryo::linter::Languages`, whose items they are; one file and one resource fewer; every
   caller already rewrites these paths (`Language` becomes `LanguageConnection`, Tastemaker stays pinned). The cost:
   `ryo::languages::*` paths users write today change. **Pick: fold them into `ryo::linter`.** Until the owner answers,
   the listing keeps decision 4 as accepted, and D2 stays FAIL for this one file (the contract review). Accepted (owner:
   "sure whatever those look fine"): fold them into `ryo::linter`: the five names are re-exported there beside
   `Languages`; `src/resources/languages.rs` goes, so `hollow-artifacts` has nothing to refuse; today's
   `ryo::languages::*` paths change.
9. **Review check A2 for an edge.** Example: A2 reads "each use case is one trait with one method named like it"; the
   SDK's USE CASES are entry functions (`Linter::new`, `Linter::lint`, `query::run`, `query::validate`), as the `sdk`
   spec places them ("one public function per resource and entry"; PATTERN.md section 4) and as the owner set ("i want
   to extrmeleyu limit the methodd we can call on it": `new` and `lint`). Why it matters: making each a trait would make
   a Ryo user import a trait to call `lint`, and puts a second form beside the spec the SDK is checked by. **Pick: A2
   reads "entry" for an edge: each entry one function, nothing public but its signature's types and the re-exports
   decision 7 admits.** The review scores A2 FAIL as written until the owner answers. Accepted (owner: "sure whatever
   those look fine"): checklist A2 reads "entry" for an edge: the SDK's use cases are plain functions (`Linter::new`,
   `Linter::lint`, `query::run`, `query::validate`), as its Tastemaker spec places them; no trait to import.

10. **`Linter::instrumented`'s fifth argument, the session report.** Example: the lint images print build 139's
    `CHECK_SESSION` lines through `report::check_session_line()` and the harness emits `ryo::node_counters` through
    `report::node_counters_event()`. **Kept:** `instrumented(languages, pool, cache, kit, report)`; `new` passes
    `report::off()`; `Linter::new` and `Linter::lint` stay exactly as the owner fixed them. Accepted (owner decision D6):
    "6. we want maxium instrumentation so we can default make great decisions".
11. **The cache a caller passes.** Example: build 139's `Cache::None` on Tastemaker's dry run and `Cache::At(dir)` on
    its check. **Outcome:** there is no "no cache"; one of three stores is always passed, one path, no branch:
    `cache::off()` (a one-call process; `query::run`), `cache::memory()` (a linter called again), `cache::at(path)`
    (build 139's `Cache::At`). Accepted (owner decision D4): "4. you should do what is best for ryo's perf profile and tm
    will figure it out after" / "why no cache" / "cache was one of our crates and concepts" / "wgy wouldw e have a
    switch" / "we've worked hard to avoid ... many paths and just hve a single one"; which store each caller passes is
    the PM's application.
12. **Who answers a store whose build cannot be identified.** `cache::at` answers the cache's `CacheError` (build 139's
    text) where the edge composes the store, before the first `lint`; build 139 refused every request of the call
    inside it (sdk session/entry.rs:297). Made, structure: who composes the store (ledger L79).
13. **Where the walk learns the store's directory.** The store is a `cache::KeptRun` (lint's `KeptRunPort` plus
    `skipped(root)`); `cache::at` holds its directory and answers build 139's `store_skip`; the `disk_corpus` closure adds
    it on every walk. Build 139 read the directory from `Cache::At` (walk.rs:31-36). Made, structure: the same skip, read
    from the adapter in place of the enum (finding 1; requests/sdk.md R-SDK-1).
14. **One composition for `Linter::new` and `query::run`.** One private `compose(..)` over eight markers generic over the
    kit; the cross-file pair also over the budget, because lint's `resident_memory` answers an opaque type no
    environment can name: `UnboundedBudget` behind `Linter::new`, `resident_memory(sysinfo(memory))` behind `query::run`
    (project spec 5.3). Made, structure (ledger L55; requests/sdk.md R-SDK-2).
15. **Which validate answers word a refused rule.** Every refusal is `LintError::Rule`: `Refused` and `Uncompilable`
    hand their `RefusedQuery`; `UnknownKind` is spanned at its origin when that lies outside the root text, else over the
    whole root text, as build 139's SDK printed it (query/validate/schemas.rs:248-262); only `Ok` stays `Unrunnable`;
    state Made, the code's way (session/entry.rs:200-203; ledger L87).
16. **A cache directory that is not UTF-8.** `cache::at` writes it into `CacheDirectory` lossily, as build 139's walk
    read paths (`to_string_lossy`, walk.rs:39, :107). Made, a reading of the code (review note 12).

## 11. Not checked

- **Cross-sheet names**: every type this listing names is defined by some listing (check-types.py's "defined nowhere"
  pass); the defining bodies were read at their defining lines only.
- `ryo::query::ObservationScope` has one reader outside the SDK: the python Ruff bench test
  `languages/python/benchmarks/linters/ruff/engine_test/authored_queries_test.rs`.
- ryoql's `TryFrom<&str> for RyoQlQuery` answers `QueryBundleError` (`BlankRootText`), so `RyoQlQuerySchemaError` goes
  (ryoql api.txt:100).
- Main's 29 lint-entry case rows and 20 fixtures against the tip's 42 integration tests: 25 rows, 22 with no successor,
  all restated (section 4 item 2; tests.tsv).
- A private enum over the stores cannot be written (opaque types), so the store is an adapter the caller passes
  (`C: cache::KeptRun`).
- How `edges-apart` passes while the command line's `Cargo.toml` names the SDK.
- The SDK's README and doctests were not read. The `idiomatic.arch/sdk` spec's re-export allowlist (build 139 line 124,
  463 entries: languages 313, linter 76, query 40, relation 19, operator 15) needs a new version listing this listing's
  106 re-exports (tm-entries.md `reexports` for crate-sdk).
- Build 133: no SDK file names `ryo_executor` at f0219b3b3 (0 files; 5 at the tip).
- Line counts are mechanical (`wc -l` of `git show` output) and the public-item counts follow the method of 5g; a
  different method gives different totals.

## Reconciled with the other crates

Applied to this crate from the other crates' "Needs other crates" lists; the lines above agree with it.

- The composition (5r) adds `BindService::new(LowerService, PrepareService, kit)`, `PrepareScreensUseCaseImpl::new(price,
  compare, kit)` and `LocateService::new(kit)` to execute's `ScanUseCaseImpl::new` (`LocateService` also to the
  cross-file); `SpreadUseCaseImpl::new(Arc::clone(&scheduler), workers, kit)` into `LintPorts.spread`; lint's `refusal`
  is the private `SdkRefusal` over the composed `ValidateUseCaseImpl` (every validate refusal is spanned, ledger L87);
  `query::run` composes `RowsUseCaseImpl` per call and holds `Box<dyn RowsUseCase>`; `From<Workers>` calls
  `WorkersToStartUseCaseImpl::new(machine, kit).workers_to_start(..)`; `WorkerPool::over` builds nothing; the SDK takes
  `Languages` from its caller. IMPORTS names `tree` (`LocateService`). The store is `Arc<dyn ryo_lint::KeptRunPort>` in
  `LintPorts.kept_run`. The ledger's constructor shapes (L24, L29, L39, L47, L51, L66) are written in 5r and compiled by
  `edges/sdk/fit.rs` and the composition probe.
  edges/sdk/tests.tsv owns `validate_accepts_each_operator_example`. tm-entries.md: the SDK spec's `reexports` example
  names `ryo_lint::PathGlobsError`, `test-contracts` lists 5r's paths, `the-sdk-picks-nothing-below` is placed.
  check-files.py admits the sdk spec's `resource` template. DECIDED 20.8, 20.9.

## Profiling (spec.md section 9; PATTERN.md section 9)

Composes the kit and opens two private points on it, `sdk.linter.new` (around the composition) and `sdk.linter.lint`
(in `Measured`, which `Linter` holds; `SdkPoint`, `src/domain/wiring/types.rs`); see the work order's PROFILE item.
Owner (D6): "we want maxium instrumentation so we can default make great decisions": `instrumented` keeps the session
report.

No point here (one line per place: per cell, per row, per element or per token; measured out of process by crate):

- none

Swappable parts injected through `new`: the kit the SDK composes (`InstrumentsOff` in `new`, the caller's in
`instrumented`); the session report (`report::off()` in `new`, the caller's in `instrumented`; `check_session_line()`
writes build 139's lines, `node_counters_event()` its `ryo::node_counters` event); the store (`cache::{off, memory,
at}`); `SdkRefusal` (lint's `RefusalPort` over validate); the scheduler pool; the walk of a
request's corpus; the owner-thread hop.
