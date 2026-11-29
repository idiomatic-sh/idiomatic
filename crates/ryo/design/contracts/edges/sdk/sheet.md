# edges/sdk
DESCRIBE DROPPED 29 Nov (owner: "crate? delete both."; bead ryo-fmx3.1.13.23.4.131): `query::describe`, `operator::{list, describe}`, `relation::{list, describe}` and the `ryo::operator` and `ryo::relation` resources go with their tests (api.txt header and NO LONGER PUBLIC; moves.tsv and tests.tsv rows say so); `describe` leaves IMPORTS. Tastemaker stays on its pinned Ryo release (brief item 8). Sections below that name these calls are the record.
STATUS: drafted (28 Nov 2026; not reviewed, not agreed by the owner)
Revised after review.md (28 Nov): four re-export paths no listing defined are corrected (B1), `query run`'s table is
re-exported from inbound/lint instead of shaped here (B8), lint takes the corpus factory this sheet asked for (B7), and
validate's types and port follow the review (section B); 131 items, 17 of them the SDK's own.
Adversarial review (28 Nov): `Linter`'s field is spelled out with named handles (boxed closures, `Box<dyn CachePort>`,
`Arc<dyn SchedulerPort>`, each crossed per call, request or job, never per file), the stores follow the store's
per-job share, refusals are worded through a lint part instead of after the call, the catalog re-exports use their
definers' names and `HostedColumn` is added; 132 items (adversarial-review.md; lines it changed say "(ADV)").
System review (28 Nov): the composition closes: `St` = `move |active| stores.worker(active)` serves the scan and cross-file jobs alike (project `run` takes the opener), `Gl` = `Box<dyn PathGlobsUseCase>` (corpus forwarding impl), `Ca` = `Box<dyn CachePort>`, `Sd` = `Arc<dyn SchedulerPort>`, languages cloned or lent through the new `Clone`/`Arc<L>`/`&L` impls; an `Unrunnable` rule's spanned refusal is composed here by validate; the re-exports the benchmarks need are added; the edges row is owner decision 7.

Revisions: MAIN = f4ae3bd802 (release 0.2.0, live). TIP = 2a207464c (perf branch, build 139). Read through
`git -C /workspaces/idiomatic-public-benchmark show "REV:PATH"` only. Every quote is `line  @rev:path:line`.
Bead ryo-fmx3.1.13.23.4.21. The listing is `api.txt` beside this sheet.

SIMPLER 29 Nov: `Instruments` has no clock read (`enter`, `leave`, `outcome` only), so this crate reads no thread CPU: build 139's clock keys it fed (`ScanClocks`, `child_cpu`/`worker_cpu`, `workers_cpu`, the `CHECK_SESSION` clock keys) are `ryo_profile::outbound::instruments::adapters::run_counters::adapter::InstrumentsRunCountersAdapter`' readings at this crate's points, printed by that adapter as one `CHECK_SESSION clocks` line under build 139's names; the fields that carried them are removed from api.txt. [changed: SIMPLER 29 Nov: owner "simplify it"]

FLAGS 29 Nov: F5: `Linter::new(languages, pool, cache)` keeps its shape; `cache` is an injected kept-run adapter, `ryo::linter::cache::off()` (CacheOff) or `cache::at(path)`, in place of the `Cache { None, At }` enum. F1: `Linter::instrumented(languages, pool, cache, instruments, report)` also takes the session-report adapter (`ryo::linter::report::{off, check_session_line}`); `Linter::new` passes `report::off()`; no `bench-hooks`. F16: the SDK has no `fixtures` feature. [changed: FLAGS 29 Nov: F5] [changed: FLAGS 29 Nov: F1] [changed: FLAGS 29 Nov: F16]

## 1. Owns
The composed calls a user of Ryo makes. [changed: REVIEW 29 Nov: H1: the sentence below had an "and"; the one thing is
the composed call, which is both the surface and its wiring.]
What a user of Ryo calls, and the composition behind it: the SDK builds every port and use case once and hands them
down ("the edge owned by the sdk composes", owner, 2 Oct; memory `sdk-is-an-edge`). One thing. Two words in that
sentence ("calls" and "composition") are one job on the hex map: an edge is where the product's surface meets its
wiring, and the owner placed both in the SDK on purpose. It owns no behaviour: it does not lint, validate, describe,
keep, list files or schedule. Today it owns far more (section 3), which is the crate being wrong, not this sentence.

## 2. On main (f4ae3bd802)
**Where.** `crates/ryo/crates/sdk`, package `idiomatic-sh-ryo-sdk`, library `ryo`; 6,294 Rust lines without tests or
fixtures under `src/` (counted with `git show` over every `src/**/*.rs` that is not `*_test.rs` and not under
`fixtures`); `api.txt` 3,672 lines. Five resources:
```
pub use resources::{languages, linter, operator, query, relation};  @f4ae3bd802:crates/ryo/crates/sdk/src/lib.rs:19
```
**The linter contract, verbatim.**
```
pub fn lint(  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:24
    pub fn new(languages: Languages, pool: WorkerPool, memory: MemoryBudget, cache: Cache) -> Self {  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:46
    pub fn prepare(  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:86
pub fn lint_with(linter: &Linter, mut request: LintRequest) -> Result<LintReport, LintError> {  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:114
impl From<Workers> for WorkerPool {  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:145
impl From<Arc<rayon::ThreadPool>> for WorkerPool {  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:263
pub struct Linter(LinterLintEngine);  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/types.rs:155
pub struct Workers(pub NonZeroUsize);  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/types.rs:77
pub enum Cache {  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/types.rs:94
pub struct WorkerPool(Arc<dyn SchedulerPort>, WorkerCount);  @f4ae3bd802:crates/ryo/crates/sdk/src/domain/capacity/types.rs:11
pub struct Languages(pub Vec<Language>);  @f4ae3bd802:crates/ryo/crates/sdk/src/domain/language/types.rs:135
pub fn run(  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/query/run/entry.rs:18
```
**It was an edge in the owner's sense.** `lint_with` converted the request into core's request and called core's use
case, which the SDK composed per call in `composition.rs`:
```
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
**Where.** Same crate; 6,809 Rust lines by the same count; `api.txt` 3,642 lines. The linter surface is the owner's
(24 Nov):
```
    pub fn new(languages: Languages, pool: WorkerPool, cache: Cache) -> Self {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:18
    pub fn lint(&self, requests: Vec<LintRequest>) -> Vec<Result<LintReport, LintError>> {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:31
impl Drop for Linter {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:82
impl From<super::types::Workers> for WorkerPool {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:92
impl From<Arc<rayon::ThreadPool>> for WorkerPool {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:68
pub struct Linter(LinterLintEngine);  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/types.rs:129
pub struct Workers(pub NonZeroUsize);  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/types.rs:72
pub enum Cache {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/types.rs:77
pub struct WorkerPool(Arc<dyn SchedulerPort>, WorkerCount);  @2a207464c:crates/ryo/crates/sdk/src/domain/capacity/types.rs:11
pub enum MemoryBudget {  @2a207464c:crates/ryo/crates/sdk/src/domain/capacity/types.rs:34
pub use lint::session::print_measurement;  @2a207464c:crates/ryo/crates/sdk/src/resources/linter.rs:12
```
**It is not an edge any more: it is the driver's front half.** `Linter` holds a session number, not a use case:
```
pub(crate) struct LinterLintEngine {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/types.rs:133
pub(crate) fn build_engine(languages: Vec<Language>, pool: WorkerPool, cache: super::types::Cache) -> LinterLintEngine {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:17
```
and `lint` walks each request, then runs a function pointer on the scheduler's owner thread:
```
        let (execute, _) = super::executor::in_use();  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:35
            match Arc::clone(&engine.scheduler).on_owner(&mut job) {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:62
pub(crate) type Execute = fn(usize, Vec<LintRequest>, &Languages, &Cache, NonZeroUsize) -> Vec<Result<LintReport, LintError>>;  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/executor.rs:14
static LINKED: OnceLock<(Execute, fn(usize))> = OnceLock::new();  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/executor.rs:17
pub(super) fn in_use() -> (Execute, fn(usize)) {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/executor.rs:23
```
The session lives in a thread-local map keyed by that number, which is why every call goes through `on_owner`:
```
    static SESSIONS: std::cell::RefCell<HashMap<usize, Live>> = Default::default();  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:4
    fn admit(&mut self, req: sdk::LintRequest, linked: &sdk::Languages, unbounded: bool) -> Result<RoundRequest, sdk::LintError> {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:477
```
About 2,000 of the 2,523 lines under `resources/linter` are session, admission, call cache, path globs, walk and
measurement (mapping findings, `trunk-kept-crates.findings.md`; confirmed by the file list: `session/entry.rs` 911,
`call_cache.rs` 338, `walk.rs` 124, `sdk_request.rs` 94, `measure.rs` 75, `rows.rs` 68, `executor.rs` 59). The SDK
imports the executor's internals directly:
```
ryo_executor = { package = "idiomatic-sh-ryo-executor", path = "../executor", version = "0.2.0" }  @2a207464c:crates/ryo/crates/sdk/Cargo.toml:26
```
plus core, execution, matching, language, values, query_language, relations; globset, blake3, rustc-hash, rayon,
thiserror, tracing.
`query run` builds a fresh `Linter` per call and reaches a crate-private entry:
```
    let linter = sdk::Linter::new(languages, pool.clone(), sdk::Cache::None);  @2a207464c:crates/ryo/crates/sdk/src/resources/query/run/entry.rs:69
    let report = sdk::lint::rows::answer(&linter, lint, usize::try_from(request.limit.0).unwrap_or(usize::MAX), memory)  @2a207464c:crates/ryo/crates/sdk/src/resources/query/run/entry.rs:70
pub(crate) fn answer(linter: &Linter, request: LintRequest, limit: usize, memory: MemoryBudget) -> Result<LintReport, LintError> {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/rows.rs:29
```
`query validate`, `query describe`, `operator list|describe`, `relation list|describe` are unchanged from main: each
composes a core or query_language use case and maps the SDK's public types to it (`validate/schemas.rs` 318 lines).
**Who calls it.** As on main, plus the lint images (`executor/benches/lint_image`, feature `bench-hooks`) and
Tastemaker's live benchmark project (`crates/tastemaker/benchmarks/project/live`, `bench-hooks`). `Linter::new` outside
the SDK: Tastemaker's adapter, the benchmark's local adapter (2), the lint image, 6 replay-test sites of the command
line. The Tastemaker adapter is the product caller:
```
                Ok(ryo::linter::Linter::new(  @2a207464c:crates/tastemaker/crates/core/src/outbound/analysis/adapters/ryo/adapter.rs:73
                    ryo::linter::WorkerPool::from(std::sync::Arc::clone(pool)),  @2a207464c:crates/tastemaker/crates/core/src/outbound/analysis/adapters/ryo/adapter.rs:75
        match ryo::query::validate(  @2a207464c:crates/tastemaker/crates/core/src/outbound/analysis/adapters/ryo/adapter.rs:89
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
  bench-hooks": `lint`, `lint_with`, `prepare` go; `lint(Vec<..>) -> Vec<Result<..>>` arrives (perf row 17). Owner, 24
  Nov: "no one is worjing on the sdk we can do whatever we want" (STATE.md 7215).
- The memory budget leaves `Linter::new` (owner, 24 Nov: "why does it need a memory budget"; STATE.md 7225).
- `ce8077f9af` "the session glue lives in the sdk crate over the SDK-free executor": the driver's session moves INTO
  the SDK. This is the change the draft undoes: an edge holding the driver.
- `5897aea060` the walk moves into the SDK; `73689ba059` lint publishes what the cache keeps before it returns (a host
  may exit without destructors; perf row 52).
- `f5cf2a74d3` `LintRequest.given_project_inventory` and `LintReport.dependencies` leave; with them 8 public types
  (`DependencyBytes`, `DependencyFingerprint`, `GivenProjectInventory`, `ProjectDependency`,
  `ProjectDependencyState`, `ProjectEntryObservation`, `ProjectEntryState`, `ProjectInventoryCompleteness`).
- `6cbc3df41a`, `dd44e732ae` the old engine's request and report conversions and the execution_runtime dependency go.
- `aee1b561d7` the session emits the `ryo::node_counters` tracing event the benchmark reads (section 8).
**Lost that should not have been.** (1) The edge's shape: on main the SDK composed a use case behind a contract; at
the tip it runs the driver itself through a fn-pointer link point. (2) main's 29 lint-entry case rows (cached absence
and contract-change replay, observations, budget refusal) and their 20 fixture files: the tip's 42 integration tests
re-point groups 1 to 6 of them (`105de2243b`), not all; which rows have no successor is not checked row by row.
(3) The `Uncompilable` refusal of `query validate` (validate sheet). Nothing of the public surface was lost that the
owner did not drop. FACT 29 Nov: main's `lint/entry_test.rs` has 25 case rows (`@f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/entry_test.rs`, `CaseName(` counted; not 29); matched by name against the tip's 45 sdk integration tests: 3 have a successor (`a_listed_corpus_*` 2 and `a_rule_with_wrong_text_is_refused_with_its_id`), 22 none (cached-absence replay 4, observations 5, permission 1, hosted text 1, given and text files 2, keeps nothing 1, placed file 1, shared linter 1, host row refusals 3, budget 1, roots 2); all 25 now have a restated row in tests.tsv (added). [changed: FACT 29 Nov: was "not checked row by row"]

## 5. The drafted public interface
The listing is `api.txt`: **134 public items** (ADV: +`HostedColumn`; OWNER 28 Nov no Option: +`query::Attribution`,
+`relation::ColumnWords`), of which 17 are the SDK's own (5 types, 5
functions on them, 7 free functions) and 117 are re-exports; 8 are UNPROVEN (they name `ryo_table`; ADV: + `ColumnDescription`). Appendix A 3.19
(`PLAN.md:1458-1473`) is the claim; checked against the code it is right on every signature (the seven entries match
the tip verbatim) and right that the SDK "becomes thin". It did not say what the SDK still defines, what it
re-exports from whom, or how `Linter` holds the composed use case; this part does.

### 5a. The two calls (owner, 24 Nov), unchanged
`Linter::new(Languages, WorkerPool, Cache)` and `Linter::lint(&self, Vec<LintRequest>)` keep the tip's signatures
verbatim. What changes is inside: `Linter` holds one `ryo_lint::LintUseCaseImpl<..>` built in `new`. (ADV) Its field
is a private type alias the SDK writes out, because `Linter` is not generic and a struct field cannot name a closure
or an `impl Trait` return on stable Rust:
- `Ld` = `LoadService<ParseService<SyntaxService>, LowerService<CompareService, CatalogService, OperatorCatalogService>, PrepareService>`
  (programs over ryoql, plan, operators; `ParseService::new(SyntaxService::new())`, `LowerService::new(CompareService::new(),
  ryo_relations::CatalogService, OperatorCatalogService::new())`; DOMAIN 28 Nov: every collaborator a type parameter, no `Arc<dyn ..>`);
- `Sc` = `Screen`; `Ex` = `ScanUseCaseImpl<Screen, RunService>` (DI 28 Nov, 5j: `ScanUseCaseImpl<SdkScan>`, the store factory in its environment);
- `Pj` = `CrossFileUseCaseImpl<Languages, Arc<dyn SchedulerPort>>` (a second `Languages`: needs `Clone`, below);
- `Cf` = two boxed closures (OWNER 28 Nov no Option, 5s), `Co` = `ryo_corpus::CorpusAdapter`: `disk_corpus` over
  `factory::ignore` (skipping the languages' `skips()` and the cache directory beneath the root, main's `store_skip`)
  and `given_corpus` over `factory::memory` (a `Given` corpus); their arguments are lint's to settle (corpus adv: root, given files, whether
  `Given`; the lint listing still writes `(&RootPath, CorpusListing, Vec<CorpusFile>)`, review B7);
- `Gl` = the matcher `factory::globset()` makes, once corpus names its type (it returns `impl PathGlobsUseCase` today);
- `Ca` = `Box<dyn CachePort>` (5b); `Sd` = `Arc<dyn SchedulerPort>`, the pool's (5b);
- `St` (DI 28 Nov, 5j: gone; `Stores::new()` goes to the scan's and the cross-file's `new`) = `Box<dyn Fn(WorkerCount) -> Store + Send + Sync>`, `S` = `ryo_store::Store`: `Stores::new()` built once and
  handed as `move |active| stores.worker(active)`, called by lint in each job with the workers active in it (store adv
  S3, perf row 54; the lint listing still writes `St: Fn() -> S` and `S: Send`, which the store refuses by design);
- `Rf`: withdrawn (SYS 28 Nov: no `refuse` part on lint, 5s; OWNER 28 Nov no Option: it was
  `Box<dyn Fn(&RyoQlQuery, &[HostedRelation]) -> Option<RefusedQuery> + Send + Sync>`). The edge asks the composed
  `ValidateUseCaseImpl` itself and reads validate's own answer: `Err(Refused { error })` makes `LintError::Rule { id,
  error }`, an accepted query keeps `Unrunnable`. No "maybe a refusal" value crosses.
Every handle is crossed once per call, per (root, given files), per scheduler job or per set; none per file, row or
cell. `Linter` is `Send + Sync` because every part is. `impl Debug for Linter` is written by hand (a boxed closure is
not `Debug`). `lint` is one call: `self.0.lint(requests)`. So `executor.rs` (`LINKED`, `in_use`,
`link_executor`, `NEXT_SESSION`), the thread-local session map and the `on_owner` hop leave the SDK: the session's
state is the lint use case's own, privately (lint sheet decision 4). The tip's `impl Drop for Linter` goes: the
owner's words on 26 Nov were "no" to `retire` and an ordinary drop; dropping the composed use case is that drop.

### 5b. The edge's own choices: `Cache`, `WorkerPool`, `Workers`
These are what a caller decides and nothing below the edge may decide (the edge picks the cache mode: perf rows 2,
52; the binary picks the allocator: row 37). `Cache { None, At(PathBuf) }` stays `#[non_exhaustive]`, so a later
mode (the parked `Cache::Session` of row 53, or a findings-only mode) is additive. `new` maps `None` to
`Box::new(ryo_cache::discard())` and `At(path)` to `Box::new(ryo_cache::file(CacheLocation { directory, build }))`,
the build identity taken here, once (cache sheet decision 2 says what goes in it); both are opaque types, so lint's
`Ca` is `Box<dyn CachePort>` through cache's forwarding impl (ADV; read and kept once per call). `WorkerPool` stays
opaque and keeps the tip's shape (ADV: the first draft's "one concrete scheduler, no `dyn`" cannot be named, since
`rayon` and `rayon_over` return `impl SchedulerPort`):
```
pub struct WorkerPool(Arc<dyn SchedulerPort>, WorkerCount);  @2a207464c:crates/ryo/crates/sdk/src/domain/capacity/types.rs:11
```
`From<Workers>` is `ryo_scheduler::rayon(workers_to_start(asked, machine))`, the machine's count read here, as the
tip's `build_pool` does; `From<Arc<rayon::ThreadPool>>` is `rayon_over(pool)` with the pool's thread count. Lint's
`Sd` and project's `W` are clones of that `Arc` (scheduler's forwarding impl): `run` once per set, one `dyn FnMut` per
job. The pool's `WorkerCount` is lint's `workers`; it no longer sizes the stores (ADV: the store divides by each job's
active workers, row 54). `From<Arc<rayon::ThreadPool>>` is decision 2.

### 5c. What it re-exports, and from whom
The rule (decision 1): the SDK defines nothing a crate below defines; every type a user writes is re-exported from
its one definition, at the resource path users write today (`ryo::linter::LintRequest`, `ryo::query::ValidateError`).
That is what the lint listing already assumes (its decision 1 and "pub struct ryo::linter::Linter -- stays in the SDK
edge, over LintUseCaseImpl (sdk sheet)"). Re-exported from inbound/lint: the 42 request, report and error types,
`print_measurement`, and `query run`'s `RunRequest`, `RunReport`, `Heading`, `Row`, `RowLimit` (review B8). The lint
listing renamed two of the tip's names, so the SDK writes them as lint defines them: `Column` is `LineColumn`,
`ObservationProducer` is `ProducerSelection` (review B1 found `ryo_lint::Column` and `ryo_lint::ObservationProducer`
defined nowhere). From the concepts their fields name: `RuleId` (plan), `Glob` and `ExecutablePermission` (corpus),
`ParameterName` (programs), `ObservationName` (ryoql), `ProviderFault` (execute), `HostedRelation`, `HostedColumn`
(ADV: a caller builds a declaration's columns, as the Ruff benchmark does today) and the three host names (relations),
`LanguageName` (relations, ADV: not the language crate's), `Languages`, `ProjectSearchScope` and `FilePath` (language;
the tip's `RelativePath`), `ColumnName` and `CellKind` (table, UNPROVEN). Folded: `ProviderName` into `LanguageName`
(one name of a language), `ObservationColumnName` into `ColumnName`, `ObservationKind` into `CellKind` (the tip
already converts one into the other), `HostDeclaration` into `HostedRelation` and `HostColumn` into `HostedColumn`
(ADV), `ProviderCode` into `ProviderFault`. `query`: validate's three types, ryoql's describe types and query-bundle
constructors (decision 5), `StepCount` (plan), `RelationName`, `RowCount` (table, UNPROVEN). (ADV) `operator` and
`relation`: 29 types, each under the name its definer gives it (decision 1): 18 from inbound/describe
(`DescribeOperatorRequest`, `ListRelationsReport`, `RelationReadability`, `AbsenceReason`, ...), 8 from operators
(`OperatorName`, moved here from `query` because `OperatorSummary.name` carries it, `OperatorDescription`, `Purpose`,
`Example`, `FieldDescription`, `FieldName`, `FieldRequirement`, `OptionLine`) and 3 from relations (`Holds`,
`KindWord`, `UnknownName`). The first draft kept today's SDK names, of which `Reading`, `Reason`, `Choice` and
`Requirement` exist on no listing and `DescribeRequest` would be one re-export for two resources (describe adv X4).

### 5d. What the SDK still defines
Five types and seven free functions: `Linter`, `Cache`, `WorkerPool`, `Workers` (5a, 5b); `query::{run, validate,
describe}`, `operator::{list, describe}`, `relation::{list, describe}` with the tip's signatures verbatim; and
`RunError`. `query run`'s table (`RunRequest`, `RunReport`, `Heading`, `Row`, and `DEFAULT_LIMIT` as
`RowLimit::DEFAULT`) is no longer the SDK's: my first draft kept the shaping here as "the edge's presentation", but the
command line composes `query run` itself (cli decision 1), so the 85 lines (`query/run/entry.rs:46-99`) would exist
twice; review B8 puts them in `LintUseCase::rows`, which answers the finished table, and the SDK re-exports it under the
names users write today. Changed: `RunReport.total`/`shown` use the table's `RowCount`; `RunError` keeps the 7 variants the tip builds and drops
`Facts`, `Memory`, `Scheduler`, `Output`, `OutputClosed` (never constructed at the tip; the last two are matched only
by the command line's `remedy.rs`); and `Corpus` becomes `Io { what: Port, reason }`, because today every port's
failure is reported as the corpus's:
```
        LintError::Io { reason, .. } => RunError::Corpus { reason },  @2a207464c:crates/ryo/crates/sdk/src/resources/query/run/schemas.rs:56
```
`query::run` composes a `LintUseCaseImpl` over `Cache::None`, calls `rows(request, &ryo_lint::memory::sysinfo(memory))`
once and returns the `RunReport` it answers, mapping a `LintError` to `RunError` (with an `Unrunnable` rule worded by
validate through the same `refuse` part as `lint`, below): the tip's `rows::answer` and its shaping move to
`LintUseCase::rows` (lint sheet decision 2). `query::validate` composes `ValidateUseCaseImpl::new(ValidatePorts { check: ryoql(CheckService::new(SyntaxService::new(),
ryo_relations::CatalogService)), judge: plan(LowerService::new(..)), language: languages })` (each an `Arc`; DOMAIN 28 Nov), and
`query::run` takes its headings from plan's `JudgedQuery.headings` (was ryoql's `Checked::Lowered.headings`, `query/run/schemas.rs:26`): validate keeps the language port (review B, "Language
port"), and `Languages` implements it.
(ADV) `Linter::lint` cannot ask validate after the call: `lint` moves the requests into `LintUseCase::lint`, so when
`Unrunnable { id, .. }` comes back the rule's query and the request's host declarations are gone, and keeping them
would mean copying every rule's query of every request before every call (row 17's rounds). The tip words the refusal
inside the session, query in hand:
```
    match validate(linked, ValidateRequest { query, hosted, observations: Vec::new() }) {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:200
```
So the SDK hands lint the `refuse` part (5a): a closure over the composed `ValidateUseCaseImpl`, borrowing the query
and declarations, called by lint only for a rule it refuses; a refusal carrying a `RefusedQuery` makes `LintError::Rule { id, error }`
(lint 5d, validate decision 3), any other answer (validate accepts, or answers `UnknownKind`, which has no `RefusedQuery`) keeps
`Unrunnable`. (SYS 28 Nov withdrew this part, 5s; OWNER 28 Nov no Option: its `Option<RefusedQuery>` return goes with
it, the edge reading validate's `Result` directly.) Lint does not list this part yet (adversarial-review.md, Needs other sheets 1); lint still may not
import inbound/validate, and does not: it sees a closure.

### 5e. The author surface leaves
`ryo::languages` keeps three re-exports for users who link languages (`LanguageConnection`, `LanguageName`,
`Recognition`; decision 4). The 569 author re-exports, the four macros and `languages::contract` go to
outbound/language, as its listing already records (`pub macro ryo_sdk::{link!, fills!, reads!} -- moved here`). That
is 757 of the tip's 3,642 api.txt lines and most of the SDK's public items.

### 5f. Features
`bench-hooks` forwards to `ryo_lint/bench-hooks` and adds one item, `ryo::linter::print_measurement`; it changes no
behaviour of `lint` (criterion 13: features additive). `fixtures` goes from the SDK: its users were the SDK's own
tests (`ryo::cases`), the conformance kit (to outbound/language) and core/values fixtures that leave with those
crates.

### 5g. Counts and what stops being public
Method: per resource, named types (struct, enum, trait, const, type) by last path segment, plus free functions, plus
inherent methods (trait-impl methods such as `clone`, `fmt`, `from` left out), plus macros, plus `pub use` lines, from
each side's `api.txt` (`cargo public-api` output; `#[doc(hidden)]` items such as `Languages::reads` are absent from it).

| Side | linter | query | operator | relation | languages | total |
|---|---|---|---|---|---|---|
| main | 78 (74 types, `lint`, `lint_with`, `new`, `prepare`) | 43 | 15 | 19 | 520 (495 `pub use`, 7 types, 15 methods, 3 macros) | **675** |
| tip | 70 (66 types, two paths of `print_measurement`, `new`, `lint`) | 43 | 15 | 19 | 592 (569, 7, 12, 4) | **739** |
| draft | 84 (ADV: +`HostedColumn`) | 33 (ADV: `OperatorName` to `operator`; +`Attribution`) | 16 | 18 (+`ColumnWords`) | 3 | **134** (17 own) |

The `# NO LONGER PUBLIC` section names each item. The ones that matter: the author surface (592 items, to
outbound/language); the `Drop` impl; the duplicate paths (`lint::session::print_measurement`, `query::{Cell, Slot}`,
the observation types under `query`); `ryo::cases`.

### 5s. System review (SYS 28 Nov)
- **How each part is named (scheduler review A1, store S3, corpus A1, cache N1).** `Ld`, `Sc`, `Ex`, `Pj`: the named
  `*UseCaseImpl` types; `Cf`: two named factories in place of one over `Option<&RootPath>` (OWNER 28 Nov no Option:
  was `Box<dyn Fn(Option<&RootPath>, Vec<CorpusFile>) -> CorpusAdapter + Send + Sync>`, where `Some(root)` was a disk
  corpus and `None` a `Given` one, as the tip's `Corpus::Given(files) => (Authority::Given, ..)` at
  `session/entry.rs:480`): `disk_corpus: Box<dyn Fn(&RootPath, Vec<CorpusFile>) -> CorpusAdapter + Send + Sync>` over
  `factory::ignore` (the skipped directories, the cache directory among them, inside) and `given_corpus: Box<dyn
  Fn(Vec<CorpusFile>) -> CorpusAdapter + Send + Sync>` over `factory::memory`; lint calls the one its request's
  `Corpus` variant names. Names (reconcile, 28 Nov): lint's `LintParts` field names `disk_corpus`/`given_corpus` are
  the one spelling (lint owns the struct; this sheet's `disk`/`given` are dropped); `Gl`:
  `Box<dyn PathGlobsUseCase>` (corpus' new `Box<P>` impl); `Ca`: `Box<dyn CachePort>` (cache's forwarding impl); `Sd`:
  `Arc<dyn SchedulerPort>`; `St`: `Box<dyn Fn(WorkerCount) -> Store + Send + Sync>` over one `Stores::new()`, which lint
  also hands to project's `run`. `Linter` holds `Box<dyn LintUseCase>`. No builder choice is left.
- **`Unrunnable` -> `LintError::Rule { id, error }`.** Lint promises rule ids are query places from 1; the edge calls
  validate on that rule's text and answers its `RefusedQuery` (compose at the edge; no `refuse` part on lint).
- **Re-exports for the benchmarks (A3).** `ryo::languages::{SourcePath, PrimaryFileRole}`; `ryo::query::
  {ObservationBindingName, ObservationColumn}` (ryoql's one definition); `ryo::linter::CorpusListing`.
- **Tastemaker's operator word.** `OperatorSummary.name` is the typed `OperatorName`; the adapter reads
  `catalog.word(name)` (operators' `OperatorCatalog::word` on `OperatorCatalogService`, re-exported as `ryo::operator::{OperatorCatalog, OperatorCatalogService}`; DOMAIN 28 Nov, was `name.word()`) where it read `operator.name.0` (adapter.rs:200).
- **No Option, from the crates it re-exports (OWNER 28 Nov, reconcile).** `ryo::query::Attribution` (ryoql's
  `Located(QueryOrigin)` / `Unlocated`) is re-exported, since validate's `UnknownKind.origin` and `RefusedQuery.origin`
  hold it; `ryo::relation::ColumnWords` (describe's `AnyText` / `Closed(words)`) is re-exported for
  `ColumnDescription.words`; `LanguageDescription` has no `reason`, `RelationReadability::DoesNotRead` carries the
  `AbsenceReason`. At the build: the tip's `Some`/`None` match on the origin (`schemas.rs:251-266`) goes with the
  re-export, and Tastemaker's ryo adapter (`schemas.rs:737`, `:741-744`) maps `ColumnWords` and reads the reason from
  `DoesNotRead(reason)`.

### 5t. Tastemaker (TM 28 Nov, bead ryo-fmx3.1.13.23.4.104)

Every line obeys the rules of tm-rules.md that reach this crate (`crate-sdk`, the `sdk` spec with its regenerated `reexports`,
`idiomatic-rust`; tm-entries.md): rows V69 and V88 FIXED, and the six `RunError` lines the owner's rule adds.

- **No `Arc` of a client type** (V69, SDK decision 2): `impl From<Arc<rayon_core::ThreadPool>> for WorkerPool` goes; a caller that owns a
  pool builds `ryo_scheduler::outbound::scheduler::factory::rayon_over(pool)` in its own composition and hands it with
  `WorkerPool::over(Arc<dyn SchedulerPort>, WorkerCount)` (`Arc<dyn ..Port>` is the form the rule admits).
- **The SDK's direct dependencies** (V88): the SDK re-exports vocabulary from table, relations, operators, plan, ryoql and execute and
  composes the application and outbound crates; the fix is the SDK's `internal-package-allowlist` entry naming exactly those packages
  and the edge row of the direction table reading "inbound, factories, and the vocabulary it re-exports" (tm-entries.md, section 3).
- `PathGlobsError` (was `GlobSchemaError`: a schema name outside a schemas.rs); `RunError`'s reasons are `Message`/`ReadFailure`, its sizes
  `MemoryBytes`/`FileSize` (re-exported from lint and corpus).
- The compositions name use-case structs and factories by their full paths (`ryo_lint::inbound::use_cases::lint::use_case::LintUseCaseImpl`,
  `ryo_corpus::outbound::corpus::factory::ignore`, ..); only `src/resources/<resource>/composition.rs` names a factory (`factory-calls`).

**Files (TM 28 Nov), per the `sdk` spec.**
[changed: REVIEW 29 Nov: D2, J3: the list below replaces the one that still named the dropped `operator`, `relation` and
`query/describe` files; each resource module file is the `sdk` spec's `resource` template (PATTERN.md section 4), holding
its `mod` lines and its resource's `pub use` lines]
- `src/lib.rs`: `mod resources;`, `mod domain;` and `pub use resources::{linter, query};`.
- `src/resources.rs`: the two `pub mod` lines. [changed: RECHECK 29 Nov: D2, J3: was `{languages, linter, query}` and three lines: `languages.rs` is not built (pick 10, below)]
- `src/resources/linter/cache.rs` and `src/resources/linter/report.rs` (module files: `mod composition;` and the `pub use` of their two factories), `resources/linter/cache/composition.rs` (`off`, `at`), `resources/linter/report/composition.rs` (`off`, `check_session_line`) [changed: GAPS 29 Nov: gap 12: the F1 and F5 factories placed, as moves.tsv].
- `src/resources/linter.rs` (resource: `pub mod lint; pub mod cache; pub mod report;` and the `ryo::linter` re-exports), `resources/linter/lint.rs` (module file:
  `mod` lines only), `resources/linter/lint/entry.rs` (`Linter::lint`), `resources/linter/lint/composition.rs` (`Linter::new`: the one
  place that builds lint's use case, ports and adapters over the marker types of `src/domain/wiring/types.rs`, sheet 5r),
  `resources/linter/lint/types.rs` (`Linter`, `Cache`, `WorkerPool`, `Workers`), `resources/linter/lint/contract.rs` (lint's
  SDK-facing contract the SDK runs).
- `src/resources/query.rs` (resource: `pub mod run; pub mod validate;` and the `ryo::query` re-exports), `resources/query/run.rs` and
  `resources/query/validate.rs` (module files: `mod` lines only), `resources/query/run/{entry,composition,errors}.rs` (`RunError` in
  errors.rs), `resources/query/validate/{entry,composition}.rs`.
- [changed: PICKS 29 Nov: pick 10 (sdk 20.8): the five `ryo::languages` names fold into `ryo::linter`; `languages.rs` goes] no `src/resources/languages.rs`: the five re-exports (`LanguageConnection`, `LanguageName`, `Recognition`,
  `SourcePath`, `PrimaryFileRole`) are `ryo::linter`'s, beside `Languages`; was "`src/resources/languages.rs` (resource: the five `ryo::languages` re-exports and nothing else; decision 8)".
- `src/domain.rs`, `src/domain/wiring.rs` (module files: `mod` lines only), `src/domain/wiring/types.rs` (the six private marker
  types, `SdkRefusal` and the private `SdkPoint` with its `From<SdkPoint> for ryo_measure::PointName`, shared by the three compositions [changed: RECHECK 29 Nov: N50: + `SdkPoint`, profiling-beads/20-sdk.md]; the `sdk` spec's `domain`, `domain-concept` and `domain-types` templates).

### 5j. Injection (DI 28 Nov, bead ryo-fmx3.1.13.23.4.114; PATTERN.md rule 3)
Owner, 28 Nov: dependency injection "makes testing so much easier"; the store must be swappable without contract changes. PATTERN.md rule 3: long-lived collaborators go in at `new` as generic parameters (A), one environment trait once a service holds another crate's service or more than three (B), `dyn` only at a boundary crossed once per call or file (C); per-worker state (the worker's store, its dictionary layer) is made from an injected factory into the worker's scratch; a method takes only the entity; only edges name concrete types. Every changed api.txt line is tagged `[changed: DI 28 Nov: ..]` with its old text.

The composition (5a) changes in three places; `composition_test.rs` of the stub check (checks/stub-workspace.py) writes it out:
- `Ex` = `ScanUseCaseImpl<SdkScan>`, where the SDK's private `struct SdkScan; impl ScanEnv for SdkScan { type Stores =
  ryo_store::Stores; type Screen = ScreenUseCaseImpl; type Run = RunService; }`, built as
  `ScanUseCaseImpl::new(ScreenUseCaseImpl::new(), RunService::new(), stores.clone())`.
- `Cf` = `CrossFileUseCaseImpl<ryo_store::Stores>`, built as `CrossFileUseCaseImpl::new(languages, Arc::clone(&scheduler), stores)`;
  `Rv` = `ReceiveUseCaseImpl::new()`.
- `St` goes: `stores = ryo_store::Stores::new()` is made once in `Linter::new` and passed to the two `new`s above (a clone
  shares the one budget); `LintPorts` has no `stores` field. The lint use case is `LintUseCaseImpl<SdkLint>` with the
  private `struct SdkLint; impl LintEnv for SdkLint { type Scan = Ex; type Receive = Rv; type CrossFile = Cf; }`.
Only this edge (and the command line) names `ryo_store::Stores`; no library crate does.

**Surface (SURFACE 28 Nov, bead ryo-fmx3.1.13.23.4.115).** Owner, 28 Nov: "the ONLY contracts that we should see are the use cases". api.txt now has three sections. Public lines: 150 before, 150 after (150 USE CASES, 0 PORTS, 0 FACTORIES). 0 lines are listed private, each with its reason. The SDK is an edge. Its resources (`Linter`, `query`, `operator`, `relation`, `languages`) are the product's use cases for a Ryo user, so every listed line stays public under USE CASES. It declares no port, and its composition (sheet 5a) is private. Its wiring now passes the four form-B environments (load, lowering, parser, checker) and wraps cache and corpus with lint's three new port factories. The composition probe in `checks/stub-workspace.py` writes this wiring.

### 5L. Leaks (LEAK 29 Nov, bead ryo-fmx3.1.13.23.4.134; leaks.md)

Owner, 29 Nov: "we also need to prove that language concepts and benchmark rules have no leaked into any of the ryo crates"; "we dont want an engine built around rules we're benchmarking on". `checks/leaks.py` prints nothing over this crate's listing, pages and every line its moves.tsv carries, read as the builder writes it (a row's `L<n> «old» -> «new»` and `L<n> drop`).
- `tests/validate_contract.rs` read its refusal cases from the benchmark packs and their module catalogs: it moves to the
  benchmark tool (benchmarks moves.tsv; row 112 here is `left-behind: to benchmarks`), and the SDK proves promise 4 with its
  own neutral cases under `tests/fixtures/validate/` (tests.tsv, the LEAK row). The old listing's two re-exports of the
  one-language relations go (row 6).

### 5df. Data flow (DATAFLOW 29 Nov, bead ryo-fmx3.1.13.23.4.132; dataflow.md)

Owner, 29 Nov: "we need to prove the data flow before we commit." `checks/dataflow.py` (the interface DAG) and the composition probe (`idiomatic-sh-ryo-probe`, cold `cargo check -D warnings`) found what this section changes; each api.txt line is tagged `[changed: DATAFLOW 29 Nov: ..]`. Build 139's mechanisms are moved, not redesigned.

- **`Glob`, `GlobSchema`, `PathGlobsError` are re-exported from lint** (the path globs moved from corpus to lint, dataflow.md
  D19): `ryo::linter::{Glob, GlobSchema, PathGlobsError}` keep their names; the composition hands lint
  `ryo_lint::outbound::path_globs::factory::globset()` (was corpus' `globset()` wrapped by lint's `path_globs(..)`).

### 5r. Re-review (REVIEW 29 Nov, bead ryo-fmx3.1.13.23.4.159; review.md beside this sheet)

Where this section and 5a, 5j or 5s differ, this section holds. It is the composition `checks/dataflow_paths.py` `compose`
writes and the composition probe type-checks (dataflow.md: 0 errors, 0 warnings), spelled with the SDK's own marker
names. Every line is build 139's wiring moved (5a), not a new mechanism; the one place it differs from 5s is the refusal,
where 5s could not be built (below).

**`Linter::new(languages, pool, cache)`** (`src/resources/linter/lint/composition.rs`, the one file that names a factory):
1. `skips = languages.skipped()` (decision 4) is read first, then
   `port: Arc<dyn ryo_language::LanguagePort> = Arc::new(ryo_language::outbound::language::factory::linked(languages))`.
2. `stores = ryo_store::Stores::new(kit.clone())`, once (row 54) [changed: RECHECK 29 Nov: J3, K1: was `Stores::new()`; the store's factory takes the kit, outbound/store api.txt:160]; a clone goes to the scan, the original to the cross-file.  [changed: RECHECK-SHARED 29 Nov: N52, N49: the store takes its column pool, `Stores::new(ColumnPoolService::new(), kit.clone())`; `LocateService::new(kit.clone())` takes the kit (`Locate` is crossed per file)]
3. Six private marker types in `src/domain/wiring/types.rs` (Files, below), named by this edge and no library crate (PATTERN.md section 7):
   `SdkSyntax: SyntaxEnv { Operators = OperatorCatalogService }`;
   `SdkLower: LowerEnv { Compare = CompareService, Catalog = CatalogService, Operators = OperatorCatalogService }`;
   `SdkLoad: LoadEnv { Parse = ParseService<SyntaxService<SdkSyntax>>, Lower = LowerService<SdkLower>, Prepare = PrepareService }`;
   `SdkCheck: CheckEnv { Syntax = SyntaxService<SdkSyntax>, Catalog = CatalogService }` (for validate, below);
   `SdkScan: ScanEnv { Stores = ryo_store::Stores, Screen = ScreenUseCaseImpl, Run = RunService }`;
   `SdkLint: LintEnv { Scan = ScanUseCaseImpl<SdkScan>, Receive = ReceiveUseCaseImpl, CrossFile = CrossFileUseCaseImpl<ryo_store::Stores> }`.
4. `LintPorts<SdkLint>`, each field built once:
   - `languages: Arc::clone(&port)`;
   - `load: Arc::new(ryo_lint::outbound::load::factory::programs(LoadService::<SdkLoad>::new(ParseService::new(SyntaxService::new(OperatorCatalogService::new())), LowerService::<SdkLower>::new(CompareService::new(), CatalogService::default(), OperatorCatalogService::new()), PrepareService::new())))`;
   - `screens: Arc::new(ryo_lint::outbound::screens::factory::screen(Box::new(PrepareScreensUseCaseImpl::new())))`;
   - `population: Arc::new(ryo_lint::outbound::population::factory::project(Box::new(ProjectPopulationUseCaseImpl::new(Arc::clone(&port)))))`;
   - `scan: ScanUseCaseImpl::<SdkScan>::new(ScreenUseCaseImpl::new(), RunService::new(), stores.clone())`; `receive: ReceiveUseCaseImpl::new()`;
     `cross_file: CrossFileUseCaseImpl::new(port, Arc::clone(&scheduler), stores)`;
   - `disk_corpus: Box::new(move |root, given| Box::new(ryo_corpus::outbound::corpus::factory::ignore(RootPath(root.0.clone()), given, SkippedDirectories(skips + the cache directory beneath root))))` [changed: FIXES 29 Nov: pick 5's fix applied to corpus: the corpus's own `CorpusPort`, boxed with no wrapper; was wrapped by `ryo_lint::outbound::corpus::factory::corpus`]:
     the cache directory beneath the root is main's `store_skip` (decision 3; the 8 restored cases of tests.tsv);
   - `given_corpus: Box::new(|given| Box::new(ryo_corpus::outbound::corpus::factory::memory(given, GivenProjectInventory::default())))` [changed: FIXES 29 Nov: pick 5's fix applied to corpus: the corpus's own `CorpusPort`, boxed with no wrapper; was wrapped by `ryo_lint::outbound::corpus::factory::corpus`];
   - `globs: Arc::new(ryo_lint::outbound::path_globs::factory::globset())`;
   - `cache: Arc<dyn ryo_cache::outbound::cache::interface::CachePort>`: `Cache::None` -> `Arc::new(ryo_cache::outbound::cache::factory::discard())` [changed: PICKS 29 Nov: pick 5: the cache's own port, no lint wrapper; was `Arc<dyn ryo_lint::CachePort>` over `ryo_lint::outbound::cache::factory::cache(..)`],
     `Cache::At(path)` -> the same over `ryo_cache::outbound::cache::factory::file(CacheLocation { directory: CacheDirectory(path), build })`, `build` the
     `BuildIdentity` the cache sheet's decision 2 fixes, made here once (row 2);
   - `scheduler`, `workers`: the pool's `Arc<dyn SchedulerPort>` (a clone) and its `WorkerCount`;
   - `refusal: Arc::new(SdkRefusal(validate))` (REQUESTED from inbound/lint, below), `validate` composed as `query::validate` composes it.
5. `Linter(Box::new(LintUseCaseImpl::new(ports)))`: the one private field is `Box<dyn ryo_lint::LintUseCase>`, crossed once
   per `lint` call. `Linter::lint(&self, requests)` is `self.0.lint(requests)` and nothing after it (C3, row 17).

**`impl From<Workers> for WorkerPool`** is `WorkerPool(Arc::new(ryo_scheduler::outbound::scheduler::factory::rayon(started)), started)` with
`started = WorkersToStartUseCaseImpl::new(machine).workers_to_start(WorkersAsked(asked))`, `machine` the machine's count read here as
build 139's `build_pool` reads it (scheduler REVIEW 29 Nov, A2: `workers_to_start` is a use case now). **`WorkerPool::over(scheduler,
workers)`** only holds what the caller built (decision 2): it builds nothing.

**`query::run(languages, pool, memory, request)`** builds the same `LintPorts<SdkLint>` over `Cache::None`, then
`RowsUseCaseImpl::new(RowsPorts { lint: ports, memory: Arc::new(ryo_lint::outbound::memory::factory::sysinfo(memory)) })` and
calls `rows(request)` once (lint REVIEW 29 Nov, A2: `rows` is lint's `RowsUseCase`; was `LintUseCase::rows(request, &memory)`),
mapping `LintError` to `RunError` in `errors.rs`. **`query::validate(languages, request)`** builds
`ValidateUseCaseImpl::new(ValidatePorts { check: Arc::new(ryoql(CheckService::<SdkCheck>::new(SyntaxService::new(OperatorCatalogService::new()), CatalogService::default()))), judge: Arc::new(plan(LowerService::<SdkLower>::new(CompareService::new(), CatalogService::default(), OperatorCatalogService::new()))), language: Arc::new(linked(languages.clone())) })`
and calls `validate(request)` once.

**The refusal: build 139's place, through a port lint declares.** Build 139 words a refused rule inside the session,
the rule's query in hand, and asks validate only on that path:
```
    match validate(linked, ValidateRequest { query, hosted, observations: Vec::new() }) {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:200
```
5d (ADV) showed that the edge cannot ask after the call (`lint` moves the requests, so the query and the declarations are
gone); 5s (SYS) withdrew lint's part and had the edge "call validate on rule `id`'s text", which the edge holds only by
copying every rule's query of every request before every call (row 17's rounds; "no copies"). Neither can be built as
written. The session moves to lint (lint sheet decision 4), so the question moves with it, through a port lint declares
because lint uses it (A3) and lint may not import inbound/validate. REQUESTED from inbound/lint (review.md, "Needs other
crates" 1), exactly:
```
pub trait ryo_lint::RefusalPort: Send + Sync
pub fn ryo_lint::RefusalPort::refusal(&self, ryo_ryoql::RyoQlQuery, &[ryo_relations::HostedRelation]) -> ryo_lint::Refusal
pub enum ryo_lint::Refusal
pub ryo_lint::Refusal::Spanned(ryo_ryoql::RefusedQuery)
pub ryo_lint::Refusal::Unspanned
LintPorts gains `pub refusal: std::sync::Arc<dyn ryo_lint::RefusalPort>`
```
Lint calls it only for a rule it refuses past `MissingParameter` and the kind check (build 139's order, `rule_error`), moving
the rule's query and lending the request's declarations; `Spanned(error)` makes `LintError::Rule { id, error }`, `Unspanned`
keeps `Unrunnable { id, reason }`. The SDK's private `struct SdkRefusal<V>(V)` with `impl<V: ValidateUseCase> RefusalPort`
answers `validate(ValidateRequest { observations: Vec::new(), text: query, hosted: hosted.to_vec() })`: `Err(Refused { error })`
is `Spanned(error)`, every other answer `Unspanned` (lint api.txt `LintError::Rule`, FACT 29 Nov: only `Refused` becomes
`Rule`). The declarations are copied on the refusal path only, where build 139 also builds a fresh list (`hosted.iter().map(..)
.collect()`, session/entry.rs:188-199). No `Option` crosses; no request is copied before the call.

**Files.** Section 5t's list (revised in this review). The six marker types and `SdkRefusal` are shared by three functions (`Linter::new`, `query::run`, `query::validate`), so they sit where the `sdk` spec puts a value more than one function shares: the SDK's own domain, `src/domain/wiring/types.rs` (module files `src/domain.rs` and `src/domain/wiring.rs`, `mod` lines only), each composition importing them from `crate::domain::wiring`, never from a sibling function; they are crate-private and name no factory. `src/resources/languages.rs` is not built: the five `pub use` lines are `ryo::linter`'s (decision 8, accepted as pick 10), so Tastemaker's `hollow-artifacts` has no file of only imports to refuse [changed: RECHECK 29 Nov: D2, J3: was "holds five `pub use` lines and nothing else .. decision 8", the question before its answer]

**Manifest (moves row 3, revised).** `[dependencies]`: the 17 Ryo crates and `measure` of section 9 and `thiserror` [changed: RECHECK 29 Nov: I4: was "the 16 crates"]; `[features] bench-hooks =
["idiomatic-sh-ryo-lint/bench-hooks"]`; `[dev-dependencies]`: `tempfile`, `idiomatic-sh-ryo-toml` (the carried integration
tests' language; an edge's tests may link a language, leaks.md allowlist row 9), `idiomatic-sh-ryo-lint` with `fixtures`
(the lint contract, tests.tsv), `idiomatic-sh-ryo-scheduler` with `fixtures` (its `CountingSchedulerFake`
for the `WorkerPool::over` test), `idiomatic-sh-ryo-measure` with `fixtures` (`RecordingInstruments`: the active-workers test counts [changed: SIMPLER 29 Nov: owner "simplify it"]
`store.factory.worker`, and `sdk_enters_every_point`), `divan` (the PROFILE bench); `[[bench]] name = "performance", harness = false` [changed: RECHECK 29 Nov: D5, N36: was `idiomatic-sh-ryo-store` with `crossings`, a feature PROFILING 29 Nov dropped (settlement 5; outbound/store api.txt:38)].

**Tastemaker paths (E3).** The `idiomatic-rust` placement's `test-contracts` (tip `crates/ryo/tastemaker.toml:125`; tm-entries.md
section 4 row 125 keeps "the 35 SDK paths of line 125") hard-codes 36 `ryo::` paths. Its new version, for this listing: kept as
they are: `ryo::linter::{Cache, CaseSource, Cell::File, Cell::Text, Corpus, Glob, Glob::try_from, Languages, LintRequest,
MemoryBudget, Rule, RuleApplicability::Always, RuleId, Slot::Is, SourceLanguage::Recognized, SourceText, WorkerPool,
WorkerPool::from, Workers}`, `ryo::query::{RowLimit, RunRequest, RyoQlQuery, ValidateRequest, run, validate}`; renamed:
`ryo::languages::Language` -> `ryo::languages::LanguageConnection`, `ryo::linter::RelativePath` -> `ryo::linter::FilePath`,
`ryo::linter::lint` -> `ryo::linter::Linter::lint`, `ryo::query::ValidateError::Invalid` -> `ryo::query::ValidateError::Refused`;
gone: `ryo::languages::ReadItem` (outbound/language's), `ryo::operator::{DescribeRequest, describe, list}`,
`ryo::relation::{DescribeRequest, describe, list}` ("crate? delete both."). The entry is shared (tm-entries.md), so the
edit is listed in review.md, "Needs other crates".

**The rule tests.tsv's Tastemaker row relies on (E4), drafted.** `the-sdk-picks-nothing-below` 0.1.0, a product rule beside
`env-beside-struct` (tm-assets/tastemaker/rules): intent: the edge keeps no process-global state and picks no allocator, so
the caller's choices (the cache, the pool) reach the composition only as `Linter::new`'s arguments (promise 5; build 139's
`LINKED`/`NEXT_SESSION` statics and thread-local session map are what it refuses); include
`crates/edges/idiomatic-sh-ryo-sdk/src/**/*.rs`, exclude `**/*_test.rs`; a finding for each `static` item, each `thread_local!`
call, each path naming `OnceLock`, `LazyLock` or `OnceCell`, and each `#[global_allocator]` attribute. Scenarios: a `static
LINKED: OnceLock<..>` in `lint/entry.rs` is refused; the same in a `*_test.rs` passes; a `const` passes. Placing it is
tm-entries.md's (review.md, "Needs other crates"); until then brief item 7's `git grep` line holds the promise.

## 6. Proof it brings
| Proof | Source | Fate |
|---|---|---|
| the 42 lint integration tests (8 files) | tip `crates/ryo/crates/sdk/tests/` | **carried as they are**, paths of re-exported types updated. They are the end-to-end seam of the public surface with a real language (toml); inbound/lint cannot run them because it cannot compose (edges compose). `a_lint_leaves_what_the_cache_keeps_on_disk_before_it_returns` (`lint_cache.rs:109`) is perf row 52's gate |
| `a_rule_without_an_id_is_refused_where_the_id_is_made`, `a_glob_that_is_not_one_is_refused_where_it_is_made` | `lint_refusals.rs:93`, `:99` | **carried, and at risk**: plan drafts `RuleId(pub Box<str>)` and corpus `Glob(pub Box<str>)`, public fields with no check, so both would fail to compile as written (decision 5) |
| `validate_contract.rs` (2) | tip | **restated**: `ValidateError` becomes validate's `Refused { error }` (decision 1) |
| the unit tests of the four catalog verbs and `query run`/`validate` schemas (21) | tip `src/resources/**/*_test.rs` | `query run` schemas (1) and entry (2) **carried**; the other 18 test schema mapping that the draft deletes (re-export instead of mirror): **move** to inbound/validate and inbound/describe as their own seam tests, or go with the mapping |
| `walk_test.rs` (1), `entry_test.rs` (1: the linked executor counts rounds and closed sessions), the test in `session/entry.rs` | tip | the walk test to outbound/corpus; the linked-executor test **goes** with the link point (its property, one round per call, becomes a lint seam test); the session test to inbound/lint |
| main's 8 `store_skip` cases | main `crates/ryo/crates/sdk/src/resources/linter/lint/composition_test.rs` | **restored** here: the corpus factory closure is where the cache directory beneath the root is skipped (5a, decision 3); the tip moved the function to `walk.rs` and has no table for it |
| the trybuild runner and its 14 cases | tip `tests/compile_fail.rs`, `tests/ui/` | to outbound/language with the macros (its sheet section 6) |
| missing (ADV) | — | a seam test that a rule refused by lint is answered `Rule { id, error }` with validate's span through `refuse`, and `Unrunnable` when validate accepts; a test that a request with fewer files than workers opens each store with the active count (row 54) |
| missing | — | a test that `Linter` and `WorkerPool` are `Send + Sync` (Tastemaker keeps the linter in a `OnceLock` shared across threads); a test that `lint(vec![])` answers `vec![]` without composing work; a `compile_fail` doctest that `Linter` exposes no third method (the tip has two for removed names, `types.rs:123-128`) |

## 7. Perf gains it carries
From `perf-gains.tsv`, the rows whose crate column names `edges/sdk`:

| Row | Gain (measured) | What in the draft keeps it |
|---|---|---|
| 2 | bench composition in the product; kept store holds the session (Django kept cache 690 KB -> 290 MB; product check 52.4 s and 291 MB before plain composition; defect ryo-fmx3.1.11.14 open) | `Cache` is the only knob and the edge's: `None` -> `discard()`, `At` -> `file(..)`, boxed once in `new` (ADV: `Box<dyn CachePort>`, read and kept once per call). What the kept cache holds is decided behind `CachePort` (cache sheet); no plan or frontier column crosses the SDK. `#[non_exhaustive]` leaves room for row 53's findings-only mode without a break |
| 17 | the Tastemaker check submits its calls in rounds (Ryo part 29.013 -> 25.541 CPU-s) | `Linter::lint(Vec<LintRequest>) -> Vec<Result<..>>` verbatim; it is one call into `LintUseCase::lint(Vec<..>)`, which spreads the list over workers. (ADV) Only with the `refuse` part (5d): wording refusals after the call, as first drafted, needs a copy of every rule's query per request per call |
| 37 | allocator swap and per-worker pools (jemalloc -14 to -17%) | the SDK names no allocator (`#[global_allocator]` is in the command line, the benchmark, the lint images and Asymptote only, by `git grep` at the tip) and keeps none; the pools are the store's, opened per job on the job's thread (ADV: `move |active| stores.worker(active)`; the store is not `Send`, so lint's `S: Send` must go) |
| 52 | plain composition; teardown skipped by forgetting the services (CPU 52.4 -> 29.7 s; store 291 MB -> 2,477,287 bytes) | the documented promise of `lint` stays: when it returns, everything the cache keeps is on disk, so a host may `std::mem::forget` the linter (Tastemaker does: `std::mem::forget(composed);  @2a207464c:crates/tastemaker/cli/src/resources/workspace/check/command.rs:82`) or `process::exit` (the lint image: `exit_process(outcome)  @2a207464c:crates/ryo/crates/executor/benches/lint_image/main.rs:204`). No `Drop` impl of the SDK does work |
| 54 (crate column store; scheduler) | per-worker pool budget (ten workers, peak down 7 to 10%; SYS 28 Nov: the one-worker 1,257.5 -> 480.1 MiB is row 7's) | (ADV) `Stores::new()` once in `new`; lint opens `stores.worker(active)` in each job with the workers active in it, as the tip's `PoolBudget::for_workers(shards.len())`. The first draft's `Stores::new(pool's WorkerCount)` divided by the pool size, so a round with fewer files than workers kept a tenth of the pool where the tip keeps half or all (store adv S3): lost |
| 6, 10 (SDK files at the tip) | one admission per pack; request keys once per rule text | (ADV) the SDK's `admit`, `call_cache.rs` and `sdk_request.rs` leave for lint and cache; the SDK hashes and admits nothing, so the tip's double admission (row 6) goes |  [changed: PICKS 29 Nov: pick 14: one admission is a later perf iteration (mechanisms.md M48): the SDK still admits nothing; the double admission moves whole into lint (entry.rs's `admit`) and programs (`Admission::prepare`), as build 139]
| 13 (parked) | frozen prepared set shared by workers | (ADV) `Linter: Send + Sync`: every handle is `Send + Sync`; the prepared set is lint's |

**Under this draft, which of the 48 history changes would have landed inside the SDK alone?** None of the measured
ones: the SDK holds no hot code. Row 2's edge part (choosing the mode) and row 52's (relying on "on disk before return")
are each a change of one caller (Tastemaker) plus the cache crate; row 17 is Tastemaker plus lint. **Which would still
cross into another crate through the SDK?** Only a new edge choice: a new cache mode (row 53) touches `Cache` and the
cache crate; a pool shared differently (row 13, parked) touches nothing here beyond what `WorkerPool` already carries.
At the tip the opposite held: rows 10 (call cache), 13 (workers), 14 (warm store) and 17 all edited
`sdk/src/resources/linter/lint/session/*`, because the driver sat in the edge.

## 8. Benchmarks that cover it
| Benchmark | What it calls in the SDK today (tip) | After the draft |
|---|---|---|
| lint images `vec`, `vec_ts`, `vec_rust` (`executor/benches/lint_image`, own workspace) | `ryo::linter::{Languages, Linter::new, lint, Workers -> WorkerPool, Cache::{None, At}, LintRequest, Corpus::Listed, RelativePath, ProjectSearchScope, SourceLanguage::Named, Rule, RuleApplicability, Glob::try_from, RuleId::try_from, Slot, Cell::{File, Span}, LintReport, LintError, print_measurement}`, `ryo::query::{QueryModuleCatalog, QueryModuleSource, RyoQlQuery::with_modules}`, `ryo::languages::Language`; feature `bench-hooks` (`ryo = { package = "idiomatic-sh-ryo-sdk", path = "../../../sdk", features = ["bench-hooks"] }  @2a207464c:crates/ryo/crates/executor/benches/lint_image/Cargo.toml:28`) | the same paths and calls, except `RelativePath`, written `FilePath` (review B1); `ryo::languages::Language` becomes `LanguageConnection`; `Cell::Span`'s fields read the same (`start.0`, `end.0`). The images move to `tools/` with the benchmark (plan section 4) and keep calling only the SDK, so nothing internal they reach can move under them |
| the Tastemaker check (`tm` image, Tastemaker's live benchmark project, `bench-hooks`) | `Linter::new` over `WorkerPool::from(Arc<ThreadPool>)`, `lint` in rounds, `Cache`, `query::{validate, describe}`, `operator::{list, describe}`, `relation::{list, describe}`, `Languages`, `print_measurement`; `ValidateError::{Catalog, UnknownRelation}` matched | the same calls; the two matched variants become `ValidateError::Refused { error }` (decision 1) and Tastemaker's `library-surface` allowlist gets a new version naming the draft's paths. (ADV) The catalog calls take describe's names: `ryo::operator::DescribeOperatorRequest { name: name.0.clone() }` in place of `ryo::query::OperatorName(..)` (adapter.rs:209), `DescribeOperatorError::UnknownOperator`, `DescribeRelationRequest`, `DescribeRelationError::UnknownRelation`; `operator.name` is the operators' enum, read as text through `OperatorName::word` (describe adv, operators' to add) |
| Ruff, Clippy, Oxlint linter benchmarks (through `benchmark`'s local engine adapter and `benchmark_contracts`) | `Linter::new` (2 sites), `lint`, `RuleId`, `RelativePath`, `SourceText`, `Skipped`, `SkipReason`, `ObservationProducer`, `HostDeclaration`/`HostColumn`/`HostKind` (Ruff), `query::validate`, `RyoQlQuery::try_from`, `QueryModuleCatalog::try_new`, `ryo::languages::{LanguageName, SourcePath, PrimaryFileRole}` | the same through the SDK, `HostDeclaration` written as `HostedRelation`, `HostColumn` as `HostedColumn` (ADV), `RelativePath` as `FilePath`, `ObservationProducer` as `ProducerSelection`; `SourcePath` and `PrimaryFileRole` are author-surface names the draft no longer re-exports (decision 4) |
| the benchmark's evidence reader | the tracing target string `"ryo::node_counters"` (`const NODE_COUNTERS_TARGET: &str = "ryo::node_counters";  @2a207464c:crates/ryo/crates/benchmark/src/outbound/engine/adapters/local/writer.rs:24`), emitted by the SDK's session (`tracing::event!(name: "run", target: "ryo::node_counters", tracing::Level::INFO, runs = runs, nodes = nodes);  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:405`) | emitted by inbound/lint with the same target and fields: a string contract between two crates that no type holds; it must be named on the lint sheet and in the benchmarks sheet |
| `sdk/benches/performance.rs` | an empty divan main at both revisions | rewritten as the PROFILE bench: `linter/new`, `linter/lint`, `query/run`, `query/validate` at N and 4N (brief item 10) [changed: RECHECK 29 Nov: N36: was "nothing to keep"] |

## 9. Checks
IMPORTS: lint, validate, programs, ryoql, plan, operators, relations, table, tree, screen, execute, project, language, store, cache, corpus, scheduler, measure (describe dropped 29 Nov, owner: "crate? delete both."; measure: the edge composes `ryo_measure::InstrumentsOff` in `Linter::new` for the product and gate images and takes the caller's kit in `Linter::instrumented` for the metered images; [changed: SIMPLER 29 Nov: owner "simplify it"])
[changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was `ryo_scheduler::GateKit` (every slot Off but RunCounters, O8); now `AllOff` in the product and every gate image, build 139's clock keys read in the measuring images (profiling.md 1.7)] (on the IMPORTS line above: the edge composes `InstrumentsOff`) [changed: SIMPLER 29 Nov: owner "simplify it"]
[changed: RECHECK 29 Nov: N57, N58: the line above said the edge composes `MeterOff` and `MeterClock`, the withdrawn meter design's names]
[changed: PROFILING 29 Nov: IMPORTS + measure: the edge composes the meter every service takes through `new` (domain/measure)]
CROSSED: per request

- Imports: an edge imports inbound and "the factories of the crates they compose" (Appendix A section 2). Every Ryo
  crate above is either inbound or composed here; `table` and `relations` are named only through re-exports. Outside
  Ryo: thiserror (`RunError`) only [changed: REVIEW 29 Nov: D5, I1: was "rayon (for `From<Arc<rayon::ThreadPool>>`,
  decision 2) and thiserror": decision 2 is accepted, the impl goes and rayon with it; `project` is the package
  `idiomatic-sh-ryo-cross_file`, library `ryo_cross_file`]; globset, blake3, rustc-hash
  and tracing leave with the code that used them (to corpus, cache, lint and lint). Not `ryo_symbols`, not the
  languages.
- No layout word in a signature: none of the 134 items names a column store, row slot, `Vec<Vec<u64>>`, `Batch`,
  `World` or `Live`.
- Crossed: once per `lint` call into `LintUseCase::lint` (and once per `query`/`operator`/`relation` call), not `dyn`.
  (ADV) The handles the SDK hands down are `dyn` because they cannot be named otherwise (5a): the cache (once per
  call), the scheduler (`run` once per set, one `dyn FnMut` per job), the corpus factory (once per distinct root and
  given files), the store opener (once per job), `refuse` (once per refused rule). No per-file, per-step, per-row or
  per-cell crossing passes through the SDK, and no request or report is copied.
- Direction rule to update: `edges-apart` (`crates/ryo/tastemaker.toml:36`) says the command line depends on no SDK
  crate, yet `ryo_sdk = { package = "idiomatic-sh-ryo-sdk", path = "../crates/sdk" }  @2a207464c:crates/ryo/cli/Cargo.toml:22`.
  How the rule passes today is not checked; after the draft the command line composes `inbound/lint` itself and drops
  the SDK (command-line sheet).

## 10. Decisions for the owner
1. **Re-export, or keep the SDK's own public copies?** Example: the tip's `query::ValidateError` is a 7-variant mirror
   of query_language's `TypecheckError`, kept in step by `validate/schemas.rs` (318 lines); Tastemaker matches
   `ValidateError::Catalog` (`adapter.rs:99`). Why it matters: copies are a second definition of each concept
   ("one definition per concept") and the mapping code is where drift lives; re-exports make every inbound type a
   public promise of the SDK, so a change in inbound/lint is an SDK semver change. What we get by re-exporting: the
   schema mapping goes (validate 318, relation 157, operator 140, lint 59, describe 52: about 700), 111 names have one owner each, and the lint and validate sheets already assume it. One
   inconsistency had to be settled either way: lint's `LintError::Rule` and `query::validate`'s
   `ValidateError::Refused` must carry one shape for one refused query. The lint listing now carries `RefusedQuery` in
   `Rule`, as validate does, so `ryo::linter::CheckError` is not re-exported. **Pick: re-export.** The review confirms
   it for validate (section B, "SDK wins": `ryo::query::{ValidateRequest, ValidateReport, ValidateError}` are
   validate's, `StepCount` plan's).
   Accepted 29 Nov (owner: accept all picks for now): the SDK re-exports the lower crates' types; the mapping code goes.
2. **Keep `From<Arc<rayon::ThreadPool>> for WorkerPool`?** Example: Tastemaker builds the linter over its own pool
   (`adapter.rs:75`), so one pool serves the whole check. Why: it puts a rayon type in the SDK's public API (the
   scheduler sheet flags it), so a rayon major version is an SDK major version. What we get by keeping it: one pool
   per process for every host that already has one; dropping it means a second pool beside Tastemaker's. **Pick:
   keep it.** (ADV) The first draft also made it the one path so that `WorkerPool` would hold one concrete scheduler
   and no `dyn`; that cannot be written (`rayon_over` returns an opaque type), so `WorkerPool` keeps the tip's
   `Arc<dyn SchedulerPort>` and both `From`s stay as the tip has them. The review records this as your call
   (section C, sdk row); the draft is written with it kept.
   Accepted 29 Nov (owner: accept all picks for now): `From<Arc<rayon::ThreadPool>> for WorkerPool` is dropped; `WorkerPool::over(Arc<dyn SchedulerPort>, WorkerCount)` is added.
3. **The corpus is per request; lint's `LintParts` takes one.** Example: `ryo_corpus::factory::ignore(RootPath,
   CorpusListing, Vec<CorpusFile>, SkippedDirectories)` needs the request's root, listing and given files, and main
   built it inside the per-call composition (`composition.rs:103`); the drafted `LintParts { corpus: Co, .. }` is fixed
   at `Linter::new`, before any request exists. Why: as drafted the SDK cannot compose lint at all. What we get: the
   SDK hands lint a corpus factory, `Fn(&RootPath, CorpusListing, Vec<CorpusFile>) -> Co`, as `LintParts` already does
   for stores (`St: Fn(WorkerCount) -> S`), and the cache directory skip (`store_skip`) lives in that closure, at the
   edge where the cache directory is known. **Pick: a factory in `LintParts`.** Settled: review B7 adopts it and the
   lint listing now has `corpus: Cf` with `Cf: Fn(&RootPath, CorpusListing, Vec<CorpusFile>) -> Co`. (ADV) Since
   then corpus moved the listing to `inventory` and gave both factories one return, `CorpusAdapter`; a `Given` request
   needs `factory::memory` with a `GivenProjectInventory` that lint's signature does not pass. The SDK's closures cover
   both factories; lint's listing names them (`disk_corpus: Cd`, `given_corpus: Cg`; SYS 28 Nov, S7).
4. **What `ryo::languages` keeps.** Example: Tastemaker's command line calls `linked().reads(&scenario) !=
   ryo::languages::Recognition::Declines` (`create/composition.rs:45`) and `linked().skipped()`; the benchmark calls
   `language.primary_role(ryo::languages::SourcePath(..))`. `reads` and `skipped` are `#[doc(hidden)]` inherent
   methods of the SDK's `Languages`, which moves to outbound/language, whose listing does not carry them. Why: an
   inherent method can only live with its type. What we get: users link languages through three names
   (`LanguageConnection`, `LanguageName`, `Recognition`) and the language crate owns everything about a language.
   **Pick: `reads` and `skipped` become public methods of `ryo_language::Languages`** (Made 28 Nov: on the language
   listing); `SourcePath` and `PrimaryFileRole` are not re-exported, and the benchmark asks `LanguageConnection` through
   a method the language sheet names, or depends on the language contract as a tool may.**
   Accepted 29 Nov (owner: accept all picks for now): `ryo::languages` keeps three names (`LanguageConnection`, `LanguageName`, `Recognition`); `reads` and `skipped` become methods of the language crate's `Languages`.
   [changed: REVIEW 29 Nov: J3: the listing carries five, the three plus `SourcePath` and `PrimaryFileRole` (SYS 28 Nov, for the benchmarks), so the pick's "not re-exported" above is superseded; where they live is decision 8]
5. **One home for query text and for the checked names.** Example: `RyoQlQuery::try_from`, `RyoQlQuery::with_modules`,
   `QueryModuleCatalog::try_new` and `QueryModuleSource::try_new` are called by all three linter benchmarks, the lint
   images, the command line and Tastemaker; the ryoql listing has `QueryBundle` opaque with no constructor and no
   catalog types. Likewise `RuleId::try_from` refuses blank text and `Glob::try_from` refuses a bad glob today, but
   plan and corpus draft `RuleId(pub Box<str>)` and `Glob(pub Box<str>)`. Why: a user must be able to make a query,
   an id and a glob, and an invalid one must be refused where it is made (two carried tests prove it). What we get:
   the constructors live with the type they make, the SDK re-exports them. **Pick: ryoql defines `RyoQlQuery` (the
   name users write; `QueryBundle` renamed) with its constructors and the catalog types; plan's `RuleId` and corpus'
   `Glob` get private fields with `TryFrom<&str>` and their schema errors (changes for three sheets).** In the review
   round the ryoql listing defines `RyoQlQuery` and the catalog types, plan's `RuleId` and corpus' `Glob` have private
   fields, and both schema errors are listed; read only at their defining lines.
   Accepted 29 Nov (owner: accept all picks for now): ryoql defines `RyoQlQuery` and the catalog types; plan's `RuleId` and corpus' `Glob` get private fields with checked construction.
6. **(ADV) The SDK's eight UNPROVEN names, now that the table spike failed.** Example: `ryo::linter::ColumnName`,
   `CellKind`, `ryo::query::RowCount` and the `ByteSpan` inside `Cell::Span` are `ryo_table`'s (`FindingColumn.name`,
   `ObservationColumn.kind`, `RunReport.total`). Why it matters: the spike (variant B +0.49% dagster against +0.2%)
   failed on readers built per cell, not on these names, and nothing reads a table through the SDK: the names are
   decoded once per finding when a call ends. But a re-scoped or dropped table contract would leave eight public
   SDK names on an unagreed crate. What we get: one home for each name whatever the reader becomes. **Pick: keep the
   four vocabulary types in `ryo_table` even if its read contract is reshaped; if the crate itself goes, they move to
   `ryo_relations` (whose `host_cell_kind` already answers `CellKind`), never back to SDK copies.**
   Accepted 29 Nov (owner: accept all picks for now): the eight table names stay in `table`; never SDK copies.

7. **(SYS) The edges row: may an edge re-export the lower types its inbound requests and reports name?** Example: PLAN
   Appendix A section 2 allows an edge "inbound, plus the factories of the crates they compose", yet `ryo::linter`
   re-exports `ryo_plan::RuleId`, `ryo_table::{CellKind, ColumnName, RowCount}`, twelve ryoql types and, after this
   review, `ryo_corpus::CorpusListing`, `ryo_language::{SourcePath, PrimaryFileRole}` (35+ lines). Why: a user cannot
   build a `LintRequest` without naming them, and a private SDK copy of each is the translation layer the owner
   removed. What we get: one definition per concept, the user-facing names unchanged. Pick: **widen the row to
   "inbound, the factories of the crates they compose, and re-exports of the types an inbound request or report
   names"**; `check-graph.py` already allows it.
   Accepted 29 Nov (owner: accept all picks for now): the rule is widened: an edge may also re-export the types an inbound request or report names.

8. **(REVIEW 29 Nov) Does `ryo::languages` stay a resource of five re-exports, or do they join `ryo::linter`?** Example:
   decision 4 (accepted: "`ryo::languages` keeps three names") left `src/resources/languages.rs` holding only
   `pub use ryo_language::{LanguageConnection, Recognition, PrimaryFileRole, SourcePath}` and `pub use
   ryo_relations::LanguageName` (five: SYS 28 Nov added `SourcePath` and `PrimaryFileRole`, which the benchmarks write,
   before the acceptance named three). Why it matters: a file of only imports is what the `sdk` spec's
   `hollow-artifacts` rule refuses, so the work order's `tm check` line cannot pass, and check-files.py (review D2) finds
   no `languages/` directory beside it; a resource with no verb is also what the spec's `verb-resolves` does not expect.
   What we get by folding: the five names at `ryo::linter::{LanguageConnection, LanguageName, Recognition, SourcePath,
   PrimaryFileRole}`, beside `ryo::linter::Languages`, whose items they are; one file and one resource fewer; every
   caller already rewrites these paths (`Language` becomes `LanguageConnection`, Tastemaker stays pinned). The cost:
   `ryo::languages::*` paths users write today change. **Pick: fold them into `ryo::linter`.** Until the owner answers,
   the listing keeps decision 4 as accepted, and D2 stays FAIL for this one file (review.md).
   Accepted 29 Nov (owner: "sure whatever those look fine"): fold them into `ryo::linter`: the five names are re-exported there beside `Languages`; `src/resources/languages.rs` goes, so `hollow-artifacts` has nothing to refuse; today's `ryo::languages::*` paths change.
9. **(REVIEW 29 Nov) Review check A2 for an edge.** Example: A2 reads "each use case is one trait with one method named
   like it"; the SDK's USE CASES are entry functions (`Linter::new`, `Linter::lint`, `query::run`, `query::validate`), as
   the `sdk` spec places them ("one public function per resource and entry"; PATTERN.md section 4) and as the owner set
   on 24 Nov ("i want to extrmeleyu limit the methodd we can call on it": `new` and `lint`). Why it matters: making each a
   trait would make a Ryo user import a trait to call `lint`, and puts a second form beside the spec the SDK is checked
   by. **Pick: A2 reads "entry" for an edge: each entry one function, nothing public but its signature's types and the
   re-exports decision 7 admits.** The review scores A2 FAIL as written until the owner answers.
   Accepted 29 Nov (owner: "sure whatever those look fine"): checklist A2 reads "entry" for an edge: the SDK's use cases are plain functions (`Linter::new`, `Linter::lint`, `query::run`, `query::validate`), as its Tastemaker spec places them; no trait to import.

## 11. Not checked
- **Cross-sheet names** (check-types.py's "defined nowhere" pass, run at the end of this revision): every type this
  listing names is now defined by some listing. The four `ryo_lint` paths the review found are corrected here; the
  relations, ryoql, plan and corpus sheets added the rest in the same round (review B1); lint's `RowTotal` is gone (the
  table's `RowCount` is used). Their bodies were not re-read beyond the defining line.
- (ADV) Reconciled: the `operator` and `relation` lines use the describe, operators and relations listings' names
  (5c); the fields of those types were read at their defining lines only.
- Whether `ryo::query::ObservationScope` has any reader outside the SDK (only the SDK's own use at the tip was seen). FACT 29 Nov: one reader outside the SDK: the python Ruff bench test `languages/python/benchmarks/linters/ruff/engine_test/authored_queries_test.rs` (plus `tastemaker.toml`'s allowlist); `git grep -lw ObservationScope 2a207464c`. [changed: FACT 29 Nov]
- (ADV) Settled: ryoql's `TryFrom<&str> for RyoQlQuery` answers `QueryBundleError` (`BlankRootText`), so
  `RyoQlQuerySchemaError` goes (ryoql api.txt:100).
- Which of main's 29 lint-entry case rows and 20 fixtures have no successor among the tip's 42 integration tests: the
  rows were listed, not matched one by one. FACT 29 Nov: 25 rows, 22 with no successor, all restated (section 4 item 2; tests.tsv, added). [changed: FACT 29 Nov: was "listed, not matched"]
- (ADV) The concrete type of `Linter`'s field is written out in 5a. Met by the system review (S7): `Gl` is
  `Box<dyn PathGlobsUseCase>` (corpus forwards it through `Box<P>`); `Cf`, `St`'s `WorkerCount` are on lint's listing and
  the spanned refusal is composed by validate (no `refuse` part); `Languages: Clone` is on the language listing. A private enum over
  `discard` and `file` cannot be written (two opaque types); the cache is `Box<dyn CachePort>`.
- How `edges-apart` passes while the command line's `Cargo.toml` names the SDK.
- The SDK's README and doctests were not read; the `idiomatic.arch/sdk` spec's re-export allowlist (tip line 124) was
  read only in its first 200 characters and must get a new version listing the draft's 117 re-exports (ADV; OWNER 28 Nov no Option: +2). FACT 29 Nov: read: the allowlist at tip line 124 has 463 entries (languages 313, linter 76, query 40, relation 19, operator 15), and tm-entries.md:183 already regenerates `reexports` from this listing's `pub use` lines. The README (35 lines) names `ryo::linter::{Languages, MemoryBudget, WorkerPool, Workers}`, `ryo::query::{DEFAULT_LIMIT, RunRequest, RyoQlQuery, run, validate}`, all on this listing, and `ryo::relation::list`, dropped with describe ("crate? delete both."), so its relation example goes. The 9 doc blocks: the macros' (`fills!`, `link!`, `reads!`, `languages::walking`) go with the macros to outbound/language (api.txt:248), and `Linter`'s two `compile_fail` blocks (no `ExecutionOptions`, no `with_execution`, `lint/types.rs:122-127`) prove an absence the draft keeps. [changed: FACT 29 Nov: was "not read"]
- Build 133 was not read for this crate (the SDK there did not name the executor, per the plan; not re-verified). FACT 29 Nov: re-verified: no SDK file names `ryo_executor` at f0219b3b3 (0 files; 5 at the tip). [changed: FACT 29 Nov]
- Line counts are mechanical (`wc -l` of `git show` output) and the public-item counts follow the method of 5g; a
  different method gives different totals. The draft row's per-resource columns (first draft 84 + 34 + 15 + 17 + 3)
  do not sum to the listing's item count (133, now 131); this revision moved each column by the lines it changed (linter
  -1, query -1) and did not reconcile the method.
- Quotes: every `@rev:path:line` in this sheet was re-checked with `git show "REV:PATH" | sed -n 'LINEp'` (count in
  the final report). (ADV) `check-quotes.py`, `check-types.py` and `check-graph.py` were run over the contracts after
  the adversarial fixes.

## RECONCILE 29 Nov (bead ryo-fmx3.1.13.23.4.164; the other crates' re-reviews, reconcile.md)

Applied to this crate from the other crates' "Needs other crates" lists. Where a line above says otherwise, this section holds; the listing (api.txt) carries each change in a `[changed: RECONCILE 29 Nov: ..]` tag.

- The composition (sheet 5r) adds `BindService::new(LowerService, PrepareService)` to execute's `ScanUseCaseImpl::new`, with `PrepareScreensUseCaseImpl::new()`, `ProfileService::new()` and `LocateService::default()`; `ProfileService::new()` also to the load, cross-file, the population and lint; `SpreadUseCaseImpl::new(Arc::clone(&scheduler), workers)` into `LintPorts.spread`; lint's `refusal` is the private `SdkRefusal` over the composed `ValidateUseCaseImpl` (only validate's `Refused` is spanned); `query::run` composes `RowsUseCaseImpl` per call and holds `Box<dyn RowsUseCase>`; `From<Workers>` calls `WorkersToStartUseCaseImpl::new(machine).workers_to_start(..)`; `WorkerPool::over` builds nothing; the SDK takes `Languages` from its caller. IMPORTS gains `tree` (`LocateService`). The cache is `Arc<dyn ryo_lint::CachePort>` (lines 7, 11, 190, 211, 319, 684 are the pre-SURFACE record). tests.tsv owns `validate_accepts_each_operator_example`. tm-entries.md: the SDK spec's `reexports` example names `ryo_lint::PathGlobsError`, `test-contracts` lists sheet 5r's paths, `the-sdk-picks-nothing-below` placed. check-files.py admits the sdk spec's `resource` template. DECIDED (PICKS 29 Nov, owner: "sure whatever those look fine"; was WAITING) 20.8, 20.9. [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]  [changed: RECHECK-SHARED 29 Nov: N52, N49: the store takes its column pool, `Stores::new(ColumnPoolService::new(), kit.clone())`; `LocateService::new(kit.clone())` takes the kit (`Locate` is crossed per file)]

## PROFILING 29 Nov (bead ryo-fmx3.1.13.23.4.166.20; locked spec profiling-beads/20-sdk.md; PATTERN.md section 9)

Composes the kit and opens two private points on the kit `Linter` holds, `sdk.linter.new` and `sdk.linter.lint` (`SdkPoint`, `src/domain/wiring/types.rs`); see the work order's PROFILE item. [changed: RECHECK 29 Nov: N50: was "no point of its own"; the locked spec's four `query` points are not carried (brief item 10)]

No point here (one line per place: per cell, per row, per element or per token; measured out of process by crate):
- none

Swappable parts injected through `new`: the kit the SDK composes (`InstrumentsOff` in `new`, the caller's in `instrumented`); `print_measurement`: build 139's lines (the metered image writes its kit's METER lines) [changed: RECHECK 29 Nov: N52: as brief item 10]; `SdkRefusal` (lint's `RefusalPort` over validate); the scheduler pool; the walk of a request's corpus; the owner-thread hop.  [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was `ryo_scheduler::GateKit` (every slot Off but RunCounters, O8); now `AllOff` in the product and every gate image, build 139's clock keys read in the measuring images (profiling.md 1.7)] [changed: SIMPLER 29 Nov: owner "simplify it"]
