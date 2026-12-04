# inbound/lint

Revisions: MAIN = f4ae3bd802 (release 0.2.0, live). TIP = 2a207464c (perf branch, build 139). B133 = f0219b3b3 (not
needed here: main already has the designed lint use case). Read only with `git -C /workspaces/idiomatic-public-benchmark
show "REV:PATH"`. Every `@rev:path:line` quote below was re-checked by script (section 11).

`Instruments` has no clock read (`enter`, `leave`, `outcome` only), so this crate reads no thread CPU: build 139's clock
keys it fed (`ScanClocks`, `child_cpu`/`worker_cpu`, `workers_cpu`, the `CHECK_SESSION` clock keys) are
`ryo_profile::outbound::instruments::adapters::run_counters::adapter::InstrumentsRunCountersAdapter`' readings at this
crate's points, printed by that adapter as one `CHECK_SESSION clocks` line under build 139's names; the fields that
carried them are removed from api.txt.

F1: no `bench-hooks`, `print_measurement` or `MEASURED` static: `SessionReportPort::round(&RoundTally)` is called at the
end of every `lint` call (adapters `off()`, `check_session_line()`, F3 `node_counters_event()`). F4: the keyed replay is
the injected `KeptRunPort` (`lookup`, `keep`; `off()`, `cached(C)`), called unconditionally. F6: lint's rows edge
composes `resident_memory(M)` as the cross-file `RuleBudget`. F7: if the whole-call memo returns, it comes back as an
injected `CallMemoPort` (`CallMemoOffAdapter`, `RecentCallsAdapter`), applied to every request whatever its corpus or
cache; nothing is built now.

## 1. Owns

One run of rule requests over files, answered per request (`lint`) or as one table (`rows`).

One thing. Everything it does is in service of that call: turn the requests into one load, ask the cache first, spread
the files over workers, collect each file's answers and the cross-file answers, decode them into findings and split them
back per request. What it calls (programs, screen, execute, project, corpus, cache, scheduler) each owns its own thing;
lint owns none of their work. Composition (the worker pool, the walker, the store, the cache adapter) stays at the
edges, as the owner decided ("the edge owned by the sdk composes"; plan section 8.2, Agent G).

## 2. On main (f4ae3bd802)

**Where.** Two places, one designed and one wiring:

- `crates/ryo/crates/core/src/inbound/use_cases/lint/` (1,479 Rust lines without tests: `use_case.rs` 384,
  `service.rs` 400, `errors.rs` 348, `types.rs` 319, `interface.rs` 17, `constants.rs` 11), with core's
  `inbound/use_cases/open/` (113 lines) called before it, and two outbound ports of core it uses: `outbound/memory`
  (125 lines without tests) and `outbound/row_sink` (190).
- The SDK's `crates/ryo/crates/sdk/src/resources/linter/lint/` (1,696 lines without tests: `schemas.rs` 457,
  `types.rs` 382, `composition.rs` 340, `errors.rs` 230, `entry.rs` 150, `connections.rs` 121, `lint.rs` 16), which
  converts the SDK's types into core's and composes core's use case.

**The contract, verbatim.**

```text
/// Main's lint use case: the designed contract this crate puts the SDK's session behind.
pub trait LintUseCase: Send + Sync {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/lint/interface.rs:7
/// Main's one call took one request; the new `lint` takes the round's list and answers one result per request.
fn lint(&self, request: LintRequest) -> Result<LintReport, LintError>;  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/lint/interface.rs:16
/// Main's implementor, which held fourteen positional collaborators; replaced by `LintUseCaseImpl<E>` over `LintPorts`.
pub struct LintUseCaseImpl {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/lint/use_case.rs:66
/// Main's constructor; the new one takes one `LintPorts<E>` bundle.
pub fn new(  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/lint/use_case.rs:111
/// Main's builder that kept compiled plans between calls; the compiled-plan cache is programs' now.
pub fn compiling_into(mut self, plans: CompiledPlans) -> Self {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/lint/use_case.rs:162
/// Main's per-row observer hook; it goes, the kit's points replace it.
pub fn counting(mut self, observer: fn() -> Arc<dyn ObserverPort>) -> Self {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/lint/use_case.rs:170
/// Main's request type; its fields carry over, typed by their owners.
pub struct LintRequest {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/lint/types.rs:36
/// Main's answer shape that picked findings or rows; `rows` is its own use case now.
pub answer: AnswerShape,  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/lint/types.rs:48
/// Main's report with counts nothing fills at build 139; decision 8 drops the four extras.
pub struct LintReport {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/lint/types.rs:143
/// Main's lint error enum; build 139's sixteen SDK variants are the ones kept.
pub enum LintError {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/lint/errors.rs:18
pub const DEFAULT_LIMIT: u64 = 20;  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/lint/constants.rs:4
```

`new` takes 14 positional arguments, all but `workers` an `Arc<dyn ..>`: `file_analysis, cross_file, corpus, facts,
language, matching, query_language, memory, operators, scheduler, workers, rows, digest, store` (lines 111-126). The
answer is written to the rows port (`RowSinkPort`), not returned; `LintRequest.answer: AnswerShape` selects findings or
rows. One request per call.

Called before it, on every SDK lint, and its two ports:

```text
/// Main's open use case; decision 5 folds it into lint.
pub trait OpenUseCase: Send + Sync {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/open/interface.rs:7
/// Main's open call, which checked the catalog before a run; that check becomes lint's step 1.
fn open(&self, request: OpenRequest) -> Result<OpenReport, OpenError>;  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/open/interface.rs:13
/// Main's open constructor over the language and memory ports.
pub fn new(language: Arc<dyn LanguagePort>, memory: Arc<dyn MemoryPort>) -> Self {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/open/use_case.rs:30
/// Main's memory port, carried verbatim for `rows`' budget.
pub trait MemoryPort: Send + Sync {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/memory/interface.rs:7
/// The budget `rows` may use, read before the run.
fn budget(&self) -> Result<MemoryBytes, MemoryError>;  @f4ae3bd802:crates/ryo/crates/core/src/outbound/memory/interface.rs:15
/// The bytes held now, read before the first file and after the last.
fn resident_bytes(&self) -> Result<MemoryBytes, MemoryError>;  @f4ae3bd802:crates/ryo/crates/core/src/outbound/memory/interface.rs:22
/// Main's memory factory, kept as `memory::factory::sysinfo`, called only by edges.
pub fn sysinfo(  @f4ae3bd802:crates/ryo/crates/core/src/outbound/memory/factory.rs:8
/// Main's row sink; decision 5 moves it to the command line's output.
pub trait RowSinkPort: Send + Sync {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/row_sink/interface.rs:10
```

`open` checks that the language catalog answers and that the machine has the budget, then wraps the session (56 lines,
read in full).

**The SDK's entries over it** (each one request per call; the linter holds a memory budget):

```text
/// Main's free `lint` entry; build 139 removed it and the owner kept only `new` and `lint`.
pub fn lint(  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:24
/// Main's `Linter::new` with a memory budget; the budget left the constructor.
pub fn new(languages: Languages, pool: WorkerPool, memory: MemoryBudget, cache: Cache) -> Self {  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:46
/// Main's `prepare`; removed at build 139, no released caller.
pub fn prepare(  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:86
/// Main's `lint_with`; removed at build 139 with the free entry.
pub fn lint_with(linter: &Linter, mut request: LintRequest) -> Result<LintReport, LintError> {  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:114
let opened = super::composition::build_open(budget)  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:122
ryo_core::inbound::use_cases::lint::use_case::LintUseCaseImpl::new(  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:154
```

**Implementors and callers.** `LintUseCaseImpl` is the one implementor. Callers of `ryo_core`'s lint module outside
core: the SDK 12 files, the command line 8 files in `src` (its `query run` composes `LintUseCaseImpl` itself:
`service: LintUseCaseImpl::new(  @f4ae3bd802:crates/ryo/cli/src/resources/query/run/composition.rs:68`) and 10 in
`tests`. `OpenUseCase`: the SDK only (`composition.rs:7`, `entry.rs:5`).

**Public items** (counted by `^\s*pub (const fn|fn|struct|enum|trait|type|const|static|use|mod)\s` per file, tests and
fixtures excluded): core lint 21 (types 14, use_case 4, interface 1, errors 1, constants 1), open 6, memory 3,
row_sink 11: **41**; the SDK's lint module **37** (types 26, entry 4, `pub mod` 3, errors 2, schemas 2).

**Proof.** Core lint: 19 `#[test]` driving 97 case rows (`use_case_test.rs` 10, `guards` 10, `inapplicable_identity` 6,
`lifecycle` 23, `project_budget` 6, `refusals` 4, `rules` 19, `runs` 16, plus 3 in the contract fixture), 2 scenario
outlines with 4 examples (`acceptance.feature`), and a contract test any implementor runs:
`pub fn check(subject: &impl LintUseCase) {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/lint/fixtures/contract.rs:122`.
Open: 3 `#[test]`, 2 examples. Memory: 2 (sysinfo adapter) + 3 (fake). Row sink: 1 + 3. SDK lint: 6 `#[test]` over 47
case rows (`entry_test.rs` 25, `schemas_test.rs` 14, `composition_test.rs` 8).

**Tastemaker entries** (`crates/ryo/tastemaker.toml` at main): line 123, `idiomatic.arch/pipeline` over
`crates/core/src/inbound/use_cases/lint` ("Retained work preserves source freshness, bounded resource lifetimes and
exact serial/parallel outcomes"); line 94, `lint-allocation-test` (`crates/core/tests/allocation.rs`); line 95,
`lint-call-count-test` (`cli/tests/call_count.rs`: "a port is called for a file, never for a row"); the SDK spec's
re-export list naming `ryo::linter::{LintRequest, Rule, RuleId, Glob, Corpus, MemoryBudget, WorkerPool, lint, ..}`
(lines 137-157).

## 3. On the perf branch (2a207464c)

**Where.** The working lint is the SDK's: `crates/ryo/crates/sdk/src/resources/linter/lint/` (2,523 lines without tests;
`session/entry.rs` 911, `types.rs` 347, `session/call_cache.rs` 338, `errors.rs` 159, `walk.rs` 124, `entry.rs` 97,
`session/sdk_request.rs` 94, `composition.rs` 80, `session/measure.rs` 75, `rows.rs` 68, `session.rs` 62,
`executor.rs` 59, `schemas.rs` 59, `session/modules.rs` 23, `lint.rs` 18, `connections.rs` 9). Core keeps the trait
with no implementor and a second family of types (`core/src/inbound/use_cases/lint/`: 541 lines; `types.rs` 259,
`errors.rs` 215, `coordinates.rs` 46, `interface.rs` 17, `constants.rs` 4), and the memory and row-sink ports unchanged
(the memory fake deleted).

**The interface actually called** is the SDK's, fixed by the owner ("FINAL SDK LINTER SURFACE: exactly
Linter::new(languages, pool, cache) and Linter::lint(&self, Vec<LintRequest>)", engine/STATE.md:10923):

```text
/// Build 139's `Linter::new`: the owner's constructor, kept with the kept-run adapter in place of `Cache`.
pub fn new(languages: Languages, pool: WorkerPool, cache: Cache) -> Self {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:18
/// Build 139's round call, `Vec` in and `Vec` out; this crate's `LintUseCase::lint` takes the same shape.
pub fn lint(&self, requests: Vec<LintRequest>) -> Vec<Result<LintReport, LintError>> {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:31
/// Build 139's linter holds the executor-driving engine; the new `Linter` holds the composed lint use case.
pub struct Linter(LinterLintEngine);  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/types.rs:129
/// Build 139's request in the SDK; it moves here, one definition per word.
pub struct LintRequest {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/types.rs:169
/// Build 139's report in the SDK; it moves here without `rows_total`.
pub struct LintReport {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/types.rs:281
/// The hidden row total `query run` read; `RunReport.total` replaces it.
pub(crate) rows_total: usize,  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/types.rs:292
/// Build 139's sixteen lint errors; kept, with `Rule` carrying ryoql's `RefusedQuery`.
pub enum LintError {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/errors.rs:11
/// Build 139's provider codes; folded into execute's `ProviderFault` (same four variants).
pub enum ProviderCode {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/errors.rs:141
```

`LintError` has 16 variants (errors.rs:14-130). `Linter::lint` walks each walked corpus itself
(`match super::walk::listed(request, engine) {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:42`),
then runs the whole list on the pool's owner thread
(`match Arc::clone(&engine.scheduler).on_owner(&mut job) {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:62`)
through a function pointer a test may replace:

```text
/// Build 139's function pointer to the linked executor; it goes with the link point.
pub(crate) type Execute = fn(usize, Vec<LintRequest>, &Languages, &Cache, NonZeroUsize) -> Vec<Result<LintReport, LintError>>;  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/executor.rs:14
LINKED.get().copied().unwrap_or((super::session::execute_round, super::session::release_session))  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/executor.rs:24
```

**The session it reaches** (all crate-private; this is what the crate is built from):

```text
static SESSIONS: std::cell::RefCell<HashMap<usize, Live>> = Default::default();  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:4
/// Build 139's round driver on the owner thread; its steps become `lint`'s nine steps.
pub(crate) fn execute_round(  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:37
/// Build 139's rows driver; it becomes `RowsUseCase::rows`.
pub(crate) fn execute_rows(  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:16
let result = self.admit(request, linked, true);  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:382
/// Build 139's admission of one request; it becomes step 1 (`domain/admit`).
fn admit(&mut self, req: sdk::LintRequest, linked: &sdk::Languages, unbounded: bool) -> Result<RoundRequest, sdk::LintError> {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:477
self.batch.prepare_rules(items);  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:605
self.batch.epoch_with_store(&self.languages, &mut self.state, Some(store));  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:392
/// Build 139's decode of answer rows into findings; it becomes step 9 (`domain/decode`).
fn deliver(&mut self, request: Pending, linked: &sdk::Languages) -> Reply {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:726
let receipt = Batch::answer(&self.batch.work[*i], &self.state.answers)  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:736
tracing::event!(name: "run", target: "ryo::node_counters", tracing::Level::INFO, runs = runs, nodes = nodes);  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:405
match validate(linked, ValidateRequest { query, hosted, observations: Vec::new() }) {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:200
completed_calls: [VecDeque<(CallKey, sdk::LintReport)>; 2],  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:103
let memoize = unbounded && self.store.is_none() && authority == Authority::Given  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:529
&& let Some((_, report)) = self.completed_calls[memo_pool].iter().find(|(saved, _)| saved == &memo)  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:549
let proof = self.store.as_mut().unwrap().request_inputs(  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:585
/// Build 139's whole-call memo; decision 3 drops it.
pub(super) struct CallCache {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/call_cache.rs:117
/// Build 139's per-request rehash of a rule text; keys are made once per rule text per call now.
pub(super) fn query(&mut self, query: &str) -> (Rc<str>, stored::Key) {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/call_cache.rs:216
/// Build 139's rows answer under a memory budget; it becomes the rows use case.
pub(crate) fn answer(linter: &Linter, request: LintRequest, limit: usize, memory: MemoryBudget) -> Result<LintReport, LintError> {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/rows.rs:29
let port = ryo_core::outbound::memory::factory::sysinfo(budgeted(memory));  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/rows.rs:33
/// Build 139's walk of a listed corpus; it moves to the corpus's `inventory`.
pub(super) fn listed(request: LintRequest, engine: &LinterLintEngine) -> Result<(LintRequest, Vec<(RelativePath, Box<str>)>), LintError> {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/walk.rs:18
let walk = ryo_core::outbound::corpus::factory::ignore(  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/walk.rs:38
/// Build 139's naming of unread files; it stays in lint's report split.
pub(super) fn naming_unread(mut report: LintReport, failed: Vec<(RelativePath, Box<str>)>) -> LintReport {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/walk.rs:116
/// Build 139's public measurement print behind `bench-hooks`; replaced by the session-report adapter.
pub fn print_measurement() {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session.rs:42
/// Build 139's private printer of the `CHECK_SESSION` lines; `check_session_line()` writes the same lines.
pub(crate) fn print_measurement() {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/measure.rs:47
```

In words: a thread-local map holds one `Live` session per `Linter` across calls (its `Batch`, kept `Store`, file
versions, glob filters, call memo). Per request, `admit` lowers the request's rules once (`prepare_rules`), types each
rule's parameters (spread over workers when 128 or more), keys it for the kept store, registers each rule with the
executor's `Batch` (which admits it a second time: bead ryo-fmx3.1.13.19); then one `epoch` runs every request's files;
`deliver` renders each rule's receipt into findings; the round ends with the `ryo::node_counters` event. A refused rule
is worded by calling the SDK's own `query::validate` (entry.rs:200). `query run` reaches the same session through
`rows::answer` (`execute_rows`), the only place the memory port is used.

**Callers.** `Linter::new`/`Linter::lint` outside the SDK's `src`: the command line's replay tests (5 files plus 1
fixture), the SDK's tests (8), the benchmark crate (1, `outbound/engine/adapters/local/adapter.rs`), the lint image (1),
Tastemaker's analysis adapter (1) and its check worker (1). `rows::answer`: the SDK's `query::run` only
(`query/run/entry.rs:70`). Core's dead family is still read by the command line (`remedy.rs:71`, `command.rs:24`, the
replay fixtures), and core's `FindingCoordinates` by the executor and the SDK's language contract:

```text
/// Main's line and column helper; decision 5 moves it to domain/tree as `ryo_tree::Locate`.
pub struct FindingCoordinates(LineStarts);  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/lint/coordinates.rs:11
pub use ryo_core::inbound::use_cases::lint::coordinates::FindingCoordinates;  @2a207464c:crates/ryo/crates/executor/src/languages.rs:74
impl Remedy for ryo_core::inbound::use_cases::lint::errors::LintError {  @2a207464c:crates/ryo/cli/src/outcome/remedy.rs:71
#[arg(long, default_value_t = ryo_core::inbound::use_cases::lint::constants::DEFAULT_LIMIT)]  @2a207464c:crates/ryo/cli/src/resources/query/run/command.rs:24
```

**Public items** (same count): core lint 20 (types 15, coordinates 2, interface, errors, constants 1 each), memory 3,
row_sink 11: **34**; the SDK's lint module **38** (types 26, `pub mod` 5, entry 2 (`Linter::new`, `Linter::lint`),
errors 2, schemas 2, `print_measurement` 1). The SDK's `linter` module re-exports 31 items of the lint module and 36
lines of its own `domain` types (`sdk/src/resources/linter.rs`).

**Proof.** The SDK: 42 `#[test]` in `sdk/tests/lint*.rs` (lint 5, lint_cache 7, lint_host 3, lint_parse 2, lint_provider
7, lint_refusals 8, lint_unadvertised 2, lint_unread 8), all through `Linter`; 3 in `src` (`entry_test.rs` 1,
`walk_test.rs` 1, `session/entry.rs` 1). Core: 1 (`coordinates.rs`). Memory 2, row sink 4. No scenario.

**Tastemaker entries** (`tastemaker.toml` at the tip): line 113, the `pipeline` spec still names
`crates/core/src/inbound/use_cases/lint`, which holds no use case any more (stale); line 88, `lint-allocation-test`
names `crates/core/tests/allocation.rs`, absent at the tip (stale); the call-count entry is gone; the SDK spec's list
(lines 127-147) still names `ryo::linter::lint`, which is now the module, not the function.

## 4. What changed between them

- **Removed.** Core's implementation and its proof: `ff4533b99a` ("core: the old engine arms are deleted")
  took `use_case.rs`, `service.rs`, the 19 tests, 97 case rows, 2 scenario outlines and the contract fixture. The SDK's
  entries `lint`, `lint_with`, `prepare` and the memory argument of `Linter::new` went in `cd615d61c9` ("the
  linter's public surface is new and lint"), on the owner's decision. The SDK's 6 unit tests (47 rows) went in
  `ce8077f9af`. `cli/tests/call_count.rs` went in `791c136b69`. `OpenUseCase` and the memory fake went in `35b6eaf0cf`
  ("stage 2: delete what audit B lists (modules nothing calls ...)").
- **Added.** The session over the executor, moved into the SDK in `5094c6add3` and `ce8077f9af`; the linked
  executor point in `f186cf7a0e`; `Vec` in, `Vec` out came with the Tastemaker rounds (`db28b15d9`; perf row 17);
  the per-request hashing and whole-call memo (`b640148bed`; perf row 10); the walk listed by the SDK
  (`5897aea060`); `query run`'s rows path made crate-private to the SDK (`2bde413a94`: "no hidden Linter method, no
  hidden LintReport field"). 53 commits touch the SDK's linter folder after the branch left main.
- **Changed.** One request per call became a list per call; the answer is returned, not written to a rows port; the
  memory budget left the linter and survives only on the rows path; the rule's refusal is worded through `validate`
  instead of core's `Query`/`UnknownKind` variants (21 core variants against the SDK's 16).
- **Lost that should not have been.**
  1. A lint use case behind a contract. Main had `LintUseCase` with one implementor and a contract test; the tip has
     the trait with none and puts the whole call in a 911-line SDK file over the executor's `Batch`, reached through a
     thread-local map.
  2. Its proof: 19 tests over 97 rows, 4 scenario examples, the contract fixture, the call-count test.
  3. `OpenUseCase`, deleted on "nothing calls it" evidence the day the owner stopped exactly that ("contracts are not
     dead code"). Its fate is decision 5.
  4. The memory port's fake, deleted with it, so the port has no test double at the tip.

## 5. The drafted public interface        (explains every line of api.txt that is changed or new)

The listing has 213 public lines above NO LONGER PUBLIC: 143 USE CASES, 38 PORTS, 32 FACTORIES.
Against 41 + 37 on main and 34 + 38 at the tip.

### 5a. The claim it starts from, checked

The plan's first draft drafts `LintUseCase::lint(Vec<LintRequest>) -> Vec<Result<..>>`, `LintUseCaseImpl::new(languages,
scheduler: Arc<dyn SchedulerPort>, workers, corpus: Arc<dyn CorpusPort>, cache: Arc<dyn CachePort>, memory: Arc<dyn
MemoryPort>)`, its own ports `MemoryPort` and `RowSinkPort`, and the SDK's one family of types. Checked:

- **Right:** the trait's name and bounds; the list in, list out (the tip SDK's, entry.rs:31); one family of types, the
  SDK's (core's at the tip is read only by the command line); `MemoryPort` as lint's port.
- **Wrong, 1: `RowSinkPort` is not lint's.** At the tip nothing in the engine writes rows to it; its one implementor and
  only caller is the command line's output (`cli/src/resources/query/run/rendering.rs:33`,
  `cli/src/output/schemas.rs:13`). Lint returns reports. Decision 5.
- **Wrong, 2: the constructor misses what the call needs.** It names no `load`, no screen, no file run, no cross-file
  phase and no store. The draft hands in every use case lint calls (5c).
- **Missing:** `query run`'s rows answer (the tip's `rows::answer`), which the command line also needs and which an
  edge cannot reach inside another edge (decision 2); wording a refused rule without importing inbound/validate (the
  validate sheet's decision 3: lint answers `Unrunnable`, the SDK edge asks validate and answers `Rule`; confirmed
  here, see 5d).

### 5b. The calls: `lint` and `rows`

```text
/// The lint use case, at its full path; object safe so an edge holds `Box<dyn LintUseCase>`.
pub trait LintUseCase: Send + Sync {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/lint/interface.rs:7
    /// Runs one round: N requests in, N results out, in request order.
    fn lint(&self, requests: Vec<LintRequest>) -> Vec<Result<LintReport, LintError>>;   @new
}
/// `query run`'s table from the same run, its own use case.
pub trait RowsUseCase: Send + Sync {   @new
    /// Answers the finished table, every row counted and the first `limit` kept, under the memory port.
    fn rows(&self, request: RunRequest) -> Result<RunReport, LintError>;   @new
}
```

`lint` is the tip SDK's `Linter::lint` signature on core's trait. Both traits are object safe (no generic method),
because no edge can name the composed `LintUseCaseImpl<..>`: its corpus and store parts are closures and the corpus
factory's return is opaque. The edges build it inside one function and keep `Box<dyn LintUseCase>`: one indirect call
per `lint` call. One call does, in order:

1. Per request: check what needs no file (root is text, the named source language is linked once, host relations
   unique and well formed, globs compile). Once per distinct (root, given files) of the call: make one corpus value with
   `disk_corpus(root, beside)` for a request with a disk root (the given files beside it) or `given_corpus(files)` for
   a `Corpus::Given` request (no Option: was one `corpus` factory taking `Option<&RootPath>`; the tip tells
   the same two cases apart as `Authority::Disk` and `Authority::Given`, session/entry.rs:479-483; review B7, corpus
   review C2/C3); per request: `CorpusPort::inventory(listing)` on its value (a listed file gets no syscall,
   row 51; a walked corpus is walked there, today `walk.rs:18` in the SDK). The value and its observation memo live one
   call, shared by every request over that root, as the tip's root id and `Environment` (session/entry.rs:439).
2. On every call, through `KeptRunPort` (owner D4: one path; lint never branches on the adapter it holds): per request,
   `lookup(&ScopeInputs)` before any load. The `cached` adapter reads its store once per call into a snapshot behind a
   lock, makes the scope key with the cache's `KeyWriter` from the request's `ScopeInputs { rules, globs, inputs }` (one
   field per distinct rule text made once per call, cache review N-b) and answers an owned clone,
   `KeptLookup::Found(KeptScope)` or `Missing` (a record whose `RecordReader::number`/`bytes` answers `RecordTruncated`
   makes its scope `Missing`); `off()` makes no key, reads nothing and answers `Missing`. A store that cannot be read
   answers its `CacheError`, and lint refuses that request with `Execution` and the store's text, as build 139 refuses
   every request of a call whose store cannot be opened (session/entry.rs:51-53, :297). Only for a request whose scope
   is kept (`Found`): re-observe the entries recorded in `KeptScope.whole` (cache review A2) and read its files spread
   over the workers (`self.spread.spread(jobs, work)`, the `SpreadUseCase` the edge builds, `LintEnv::Spread`), each
   read once per version and hashed once into a content key; a file whose record hits drops its bytes, a file that
   misses keeps them for its scan, so memory scales with the misses, not the workspace (corpus review, Needs 1). A
   request whose files all hit and whose rules are all replayable is answered without loading anything (perf row 14).
   A request with no kept scope reads nothing here, so a cold run reads each file once, inside step 6.
3. Once per distinct host-declaration set of the call (each relation's name and its columns' names and kinds; one set
   in the usual case; build 139 admits per program and host schema, replay/batch.rs:265-273, programs decision 6): the
   set's remaining rules, deduplicated by text, parameters and observations, become ONE `ryo_programs::LoadRequest` (one
   `PackSource` per module catalog, `RyoQlQuery::modules()`; `RuleSource.rule`, `.role` and `.observes` with plan's
   types; the set's host declarations), and `Load::load` runs once per set (rows 6, 8, 13). The session keeps each set's
   `LoadedRules` with one `ScreenRequirements::default()` made beside it (ledger L85) and reuses both for an equal rule
   set on a later call. A lint load only lowers (owner D3): it runs no typed check. A refused rule refuses its request
   (`RuleRefusal` to `LintError`), in build 139's `rule_error` order (session/entry.rs:173-203): `MissingParameter` from
   `RuleRefusal::Plan(PlanError::Unplanned(PlanLoweringError::NotGiven(..)))`; `Unrunnable { id, reason }` for an
   unknown kind; `PlanError::UnplannedPack` is an unrunnable rule with plan's text (lower.rs:216); an operator fault
   prints its own text, a render refusal with its reason (ledger L81); every other refusal is worded through
   `RefusalPort` (validate's full check, composed by the edge): `Spanned` answers `Rule`, `Unspanned` `Unrunnable`.
   Linking the call's languages checks the file-relation declarations once (build 139's `Catalog::from_readers`,
   named.rs:10-29: "empty file relation declaration {name}", "conflicting file relation {name}", each refusing the
   whole call; moves.tsv, ledger L73).
4. Lint builds each language's `ScreenLanguage` for `ScanLanguage.screen`; execute's `scan` prepares the screens per
   worker, once per language and once for the files no language claims, on the worker's first file of each (row 19,
   M14; execute decision 2: build 139
   keeps `Retained` in each shard's `ReaderState` and calls `state.screens.merged(..)` per visit,
   check_session.rs:843-847, :904).
5. Number the call's distinct file versions (`FileId` n, `ScanInputs.paths[n]` its path; execute review) and, for each,
   compute its enabled rules over the requests that list it (their `files`, `include`, `exclude` through lint's own
   `PathGlobsPort::select`, their source language), with `EnabledRule.rows: RowKeeping` from the rule's `every_row`,
   and number each distinct selection of the call (`EnabledRules.selection: SelectionNumber`, build 139's
   `jobs.common_id()`, check_session.rs:917-931). A rule whose load-time plan names no host relation
   (`Programs::hosted(rule)` empty, ledger L24) runs once for every request listing the file; a rule that names one runs
   once per distinct host-row set, since its answer depends on the request's rows (the tip keys the binding by the
   referenced host tables only, replay/batch.rs:252-259, and binds host tables per binding, check_session.rs:957). The
   closed route of registration (build 139's `register_query`, replay/batch.rs:274-365) reads
   `Programs::admission(rule)`: `file_cells` for the inventory fallback (batch.rs:319, ledger L72), `sliced_host`,
   `file_inventory`, `layout` for the closed or per-file choice and its refusals ("partial {name}", "incomplete project
   inventory"; ledger L63), entered at `lint.lint.register` (ledger L86). A shard's weight is a `PathStat::Found` size
   and zero otherwise; only `PathStat::Missing` makes a listed file absent (ledger L50). Group a path across requests
   by corpus value and path; one path seen under
   two values is grouped by identity (the `FileIdentity` of its `Stamp.origin`, `FileOrigin::Disk`; a `Given` file is
   never grouped, no Option) with one `stat` per member, as the tip does (check_session.rs:782). Lint keeps the
   map from (request, rule) to the load's `RuleOrdinal` and from a file version to the requests that list it (the tip's
   `ReportSlots`, `PairAliases`, which the execute sheet hands to lint). Shard the groups over workers by size times
   requests, as the tip's `dispatch` does (worker.rs:108-133), each job's files one language's, as build 139's
   per-reader dispatch (replay/batch.rs:599-606, ledger L84). Each file's `ScanFile` always carries a
   `FileLanguage` (`Claimed(number)` or `Unclaimed`), the walk's bridge as `observe` (a path given beside the disk
   answers `File` and a prefix of one `Directory` first, then `CorpusPort::observe_entry`, build 139's
   `Environment::entry`, project.rs:637-646; ledger L80), the per-file population as `project_tables`, and
   `project: ProjectNotes` (`Wanted` when the file is in a request's project inventory and its notes were not yet
   given, with `ManifestRole::Manifest` when its name is one of the languages' manifest names; else `Unwanted`; build
   139's project slots and `manifests`, check_session.rs:1075-1092; execute decision 18).
6. `scan.share(inputs)` once per call (`ScanInputs.requirements` the loaded set's `ScreenRequirements`, ledger L85),
   then `SchedulerPort::run` through `LintEnv::Spread`, one job per worker share (`min(workers, shards)` jobs): inside
   the job, `scan.open(&shared, WorkerShare(active), JobRules(&job_rules))` makes the worker's store from the factory the
   scan use case holds, seeds its dictionary, binds only the rules the job's files select (build 139's `needed`,
   check_session.rs:898-906; ledger L46, L84) and makes each request's host tables from `ScanInputs.hosted`, and `close`
   drops it before the job ends (row 54; store review S3, scheduler review A2); per file, read through
   `CorpusPort::read` inside the job and `scan`, handing it `Handover::file()` (project's `FileHandover`, one file's
   intake into the job's `Handover`) as its `cross_file: &mut impl CrossFileSink<S>` (a file with nothing that crosses
   calls none of the port's methods); keep the file's `FileAnswers`: outcome i answers `ScanFile.rules.rules[i]`;
   `RuleAnswer::SyntaxRejected` becomes a `Skipped { rule, path, reason: SyntaxRejected }`; `RuleAnswer::Refused` (an
   `Unbound` one carries the binding's sentence, a `Project` one its own text, ledger L84) becomes the rule's refusal;
   each `PartialRead` of an answer becomes an `Unknown`: a `PartialRelation::Catalog` one worded by `decode`'s
   `unknown_message` (build 139's `coverage/service.rs:69`), a `PartialRelation::Named` one with its cause as it is
   (check_session.rs:1514-1523); each `RuleAnswer::Rows` is decoded through the `AnswerWords` beside it (`read` once per
   decoding loop, as `render_chunk` holds one guard per dictionary, sdk entry.rs:826-833); `ScanCounters.files_lent` is
   summed into the counts build 139 prints as `files` (entry.rs:351); a cut rule is reported from project's
   `CrossFileAnswer`, not from this outcome; each `RuleAnswer::Rows { rows: S::Answers }` is the store's packed answer
   rows (build 139's `Reported.rows`, typed and placed once by `Tables::answers` while the tree is lent; mechanisms.md
   M1), `Send + Sync`; then give that `FileHandover` to `ReceiveUseCase::receive` with the worker's scratch
   (`&ScanScratch`), which packs its tables (`Tables::pack`); `close`. What leaves the job is the answer rows, counters,
   unread, the job's `Handover` (`S::Packed` only) and the `FileVersion` of each file listed by a request with
   cross-file rules: lint holds those until step 7 and drops them after; every other file's bytes are dropped inside
   the job (build 139's reader states hold "only the bytes a pending closed reader still needs", check_session.rs:841-847,
   cleared after the closed phase, replay/batch.rs:553-554; ledger L44).
7. Once: `CrossFileUseCase::cross_file(CrossFileRun { programs, requests }, handovers)` over the workers' hand-overs
   (each cross-file job opens its own store from the factory the cross-file use case holds), one `CrossFileRequest {
   inputs, rules, files, hosted }` per request with cross-file rules (ledger L83: the run is lent no population).
   Before the run, lint asks the request's corpus value for its `root()` and fills `ProjectInputs { root, repository,
   root_check, inventory, observe }`: `root_check` is `ProjectRoot::Usable`, or `Refused` with build 139's text,
   "project root is not a directory: {root}" or "unavailable project root {root}: {e}" (project.rs:413-418; PM
   ruling R3, ledger L80); `observe` is the collection's bridge (`CorpusPort::observe_entry` alone, build 139's `physical`,
   project.rs:470-473). Each file is `RequestFile::Read { file, path, version }` over a version held from step 6,
   `Unread { file, refused }` with the `Refused` the corpus answered, or `Absent { file, path }` for a `PathStat::Missing`
   path (ledger L37, L50). The per-file route (`project_population`, keyed by root, repository, inventory and relation
   set, batch.rs:293) answers an owned `ProjectPopulation` the session keeps between calls (ledger L45 item 2), lent to
   the scan only through `ScanFile.project_tables`. Its answers are packed answer rows too (M1), decoded in step 9
   through each answer's own `RuleAnswer::Rows.words` (ledger L41).
8. Before returning, on every call: write each scanned file's record with the cache's `RecordWriter` under a key over
   the scope key, the path, the executable bit and the version's content key (made once per version, never per scope),
   gather the scopes that ran into one `KeptRound { scopes: Vec<RoundScope { inputs, scope }> }` and call
   `KeptRunPort::keep` once; the `cached` adapter puts each scope, calls `CachePort::keep` once and drops its snapshot,
   so everything kept is on disk when `lint` returns (row 52; tip
   `a_lint_leaves_what_the_cache_keeps_on_disk_before_it_returns`); a store that cannot be written is written to
   standard error with build 139's text and the answers stand (`Live::publish`, session/entry.rs:58, :113-115); `off()`
   does nothing. The records and content keys are made on the one path whatever adapter is held (owner D4); their cost
   under `off()` is a lever measured after the move (levers.md).
9. Decode the answer rows into findings as build 139's `deliver` does after the epoch (entry.rs:726-755, in parallel
   chunks of 128 or more): per rule, one `TableRead::column` cursor per column of its `S::Answers` and `ColumnRead::at`
   per cell, generic, no reader built per cell, Symbol cells through the answer words execute keeps beside the rows (`Row::decode`,
   finish/answer.rs:142-164; M1, M2); hand the round's `RoundTally` to `SessionReportPort::round` (the
   `node_counters_event()` adapter emits the `ryo::node_counters` event from the summed `ScanCounters::{step_runs,
   nodes_made}`, same target, name and fields as entry.rs:405; `check_session_line()` writes the `CHECK_SESSION live`
   line); split the reports per request, in request order; name unread files. Steps 1 to 9 run on the pool's owner
   thread (`SchedulerPort::on_owner`), where the call takes this use case's session out of the thread-local map and puts
   it back after (build 139's `execute_round`, session/entry.rs:37-61). The session keeps between calls the six things
   build 139's `Live` keeps (owner D4, decision 4, mechanisms.md M19, fate KEEP): (1) answered (file version, binding)
   pairs, behind the cache's record through `cached(memory)` or `cached(file)` (check_session.rs:265-275, :518; replay/batch.rs:486);
   (2) built project populations, owned, keyed by root, repository, inventory and relation set (batch.rs:494-498,
   :700-707); (3) admissions per program and host schema, as each host-declaration set's `LoadedRules`
   (batch.rs:266-273); (4) interned host tables (sdk session/call_cache.rs:116-131); (5) the selection memo and the
   compiled glob filters (call_cache.rs:168; session/entry.rs:302-311); (6) one `ScreenRequirements` beside each loaded
   `Programs` (check_session.rs:63-65, :134-142; ledger L85). It keeps no `Screens` (build 139 clears its reader states
   every epoch, replay/batch.rs:554). It is keyed by the session number each `LintUseCaseImpl` takes at `new` from a
   process-wide counter (build 139's `NEXT_SESSION`, executor.rs:19-20) and released by `Drop for LintUseCaseImpl`
   through `on_owner` (build 139's `impl Drop for Linter`, entry.rs:82-88; session/entry.rs:7-9).

`RowsUseCase::rows` is `query run` whole (review B8). It takes `RunRequest { root, queries, limit }` and answers
`RunReport { columns, rows, unread, total, shown }`, the finished table both edges print. Inside: each query becomes a
rule with id "1", "2", .. over a walked corpus at `root` with the kept run the edge composed (`off()`: `query run` is
one call), as the tip SDK's `query::run` does (`entry.rs:20-106`); the load runs first, so a refused query refuses the
run before any file is listed or memory read, as build 139 checks every query before its walk (query/run/entry.rs:26-44);
a memory port failure is `Io { what: Port::Corpus, reason: "memory: <error>" }` (rows.rs:36, :44); the same run as
`lint` for that one request, every row counted (`total`) and the first `limit`
decoded (`shown`), held against the memory port `RowsPorts.memory` before any file is read and after (today
`rows.rs:29-67`; `TooLarge`, `MemoryBudgetExceeded`); then the table: `rule` first when there are several queries, every
rule's emitted columns each once in query order (from `Programs::emit`, not from a second lowering), then `line` and
`column` from the finding's place, a missing cell `Slot::Nothing`. It is the one place the memory port is crossed; the
port goes in at `RowsUseCaseImpl::new`, not into `LintPorts`, because only `query run` has a budget (decision 2; C1, was
"handed to the call, not to the constructor"). The headings today come from the older lowering (`schemas::headings`,
ryoql sheet.md:340), so their bytes tie to ryoql decision 1; the command line's 45 frozen answers are the gate that they
did not change.

### 5c. How it is built

`LintUseCaseImpl::new(LintPorts<E> { languages, load, population, scan, receive, cross_file, disk_corpus, given_corpus,
globs, kept_run, session_report, refusal, scheduler, spread, workers, instruments })` (5j). The three use cases of other
crates lint holds (scan, receive, cross-file), the spread and the kit are one environment `E: LintEnv`, static, because
the scan is crossed per file over the worker's store (form B; decision 7). Everything crossed once per call, request or
job is an `Arc<dyn ..>` field: lint's own `LoadPort`, `PathGlobsPort`, `KeptRunPort`, `SessionReportPort` and
`RefusalPort` (each built by its factory under `ryo_lint::outbound::<port>::factory`, the refusal by the edge),
project's `ProjectPopulationUseCase` (held directly), the language's `LanguagePort` and the scheduler's `SchedulerPort`
(form C). The two corpus parts are boxed factories returning the corpus's own port, `disk_corpus: Box<dyn Fn(&RootPath,
Vec<CorpusFile>) -> Box<dyn CorpusPort>>` and `given_corpus: Box<dyn Fn(Vec<CorpusFile>) -> Box<dyn CorpusPort>>`
(`inventory` once per root, `read` once per file): a corpus needs a root and given files, which exist only once a
request does, so lint calls one of them once per distinct (root, given files) of a call in step 1 and passes each
request's listing to `inventory` (corpus review C2). The edge's `disk_corpus` is `ryo_corpus::factory::ignore(root,
files, skipped)`, the skipped directories including the cache directory beneath the root (the SDK's `store_skip`);
`given_corpus` is `factory::memory(files, GivenProjectInventory::default())`. Lint's recording corpus fake is
`src/inbound/use_cases/lint/fixtures/corpus.rs`, run against the corpus's own contract
(`ryo_corpus::outbound::corpus::fixtures::contract::check`). No store and no store opener: the store factory goes into
the scan's and the cross-file's `new` (`Stores::new(..)`), and lint hands each job's active workers as the `WorkerShare`
of `scan.open` (row 54: `min(workers, shards)`, the tip's `PoolBudget::for_workers(shards.len())`, worker.rs:194). The
`Debug` impl is main's (`finish_non_exhaustive`), with no bound.

`RowsUseCaseImpl::new(RowsPorts<E> { lint: LintPorts<E>, memory: Arc<dyn MemoryPort> })` builds the inner
`LintUseCaseImpl<E>` from `lint` and keeps the memory port.

The edges build them: the SDK's `Linter::new(languages, pool, kept)` composes one `LintUseCaseImpl` inside one function
and keeps it as `Box<dyn LintUseCase>`; `Linter::lint` forwards to `lint` (the owner's surface unchanged, one indirect
call per call). The SDK's `query::run` and the command line's `query run` compose one `RowsUseCaseImpl` per command with
`memory: Arc::new(ryo_lint::outbound::memory::factory::sysinfo(budget))`, keep it as `Box<dyn RowsUseCase>` and call
`rows(request)`.

### 5d. The types

- **Request** (`LintRequest`, `Rule`, `Corpus`, `CaseSource`, `SourceText`, `RuleApplicability`, `SourceLanguage`,
  `HostRelation`, `HostRow`, `ObservationBinding`, `ObservationBindingName`, `ObservationColumn`, `ProducerSelection`,
  `ParameterValue` and its five data types, `FlagState`): the tip SDK's, field for field. Changed only where the same
  concept is already defined by another sheet: `RuleId` is plan's, `Glob` and `ExecutablePermission` corpus',
  `ParameterName` programs', `RyoQlQuery` (the rule's text; values' `QueryBundle` under the name users write) and
  `ObservationName` ryoql's, `HostedRelation` and the host names the relations', `ColumnName`, `CellKind` and `ByteSpan`
  the table's, `LanguageName`, `ProjectSearchScope` and `FilePath` (the SDK's `RelativePath`) the language contract's.
  Two names are taken: the SDK's `RowNumber` (a host row) becomes `HostRowNumber` (the table's word), its
  `ObservationProducer` becomes `ProducerSelection` (plan's word for the resolved producer). Decision 1.
- **Report** (`LintReport`, `Finding`, `FindingColumn`, `FindingKey`, `Slot`, `Cell`, `HostText`, `HostNumber`, `Place`,
  `Line`, `LineColumn`, `Unknown`, `Message`, `Skipped`, `SkipReason`, `Unread`, `Unreadable`, `ReadFailure`): the tip
  SDK's; its `Column` (a character of a line) is `LineColumn`, since relations defines `Column`. `LintReport` loses its
  hidden `rows_total`.
- **`query run`'s table** (`RunRequest`, `RunReport`, `Heading`, `Row`, `RowLimit` with `RowLimit::DEFAULT`): the tip
  SDK's `query` types, moved here with the shaping (review B8), kept under the names users write, so the SDK re-exports
  them as they are. Changed only where the concept has an owner: `queries` are ryoql's `RyoQlQuery` (the SDK's newtype,
  now ryoql's one type), `total` and `shown` the table's `RowCount` (the SDK's own `RowCount(pub u64)` goes),
  `RowLimit(pub usize)` (the SDK's was `u64`; the tip converted it with `usize::try_from(..).unwrap_or(usize::MAX)`,
  `query/run/entry.rs:70`). `RowLimit::DEFAULT` (20) is main core's `DEFAULT_LIMIT` and the SDK's `DEFAULT_LIMIT` as one
  constant.
- **Failures.** `LintError`: the tip SDK's 16 variants. `Rule` carries ryoql's `RefusedQuery` (what validate's
  `Refused` and `Uncompilable` carry) instead of the SDK's `ValidateError`, because inbound crates may not import each
  other; lint never builds it, the SDK edge does after asking validate about an `Unrunnable` rule. `Provider` carries
  the language contract's `LanguageName` and execute's `ProviderFault` (the SDK's `ProviderCode` has the same four
  variants). `Port`
  loses `Facts` and `Output`, which nothing constructs at the tip. `MemoryError`: main verbatim. `RunError` (7
  variants, `#[non_exhaustive]`), `RunError::from_lint(LintError, QueryPlurality)` and `QueryPlurality { One, Several }`
  are build 139's `query run` failures and their mapping (sdk query/run/errors.rs, schemas.rs:39-69), moved here whole
  so both edges print one mapping (ledger L54); `LintError` stays exhaustive (16 variants; the command line names every
  one, ledger L58).
- **Memory.** `MemoryPort` and `MemoryError` are main's verbatim. `MemoryBudget` and `MemoryBytes` are this crate's:
  today the SDK's `capacity::MemoryBudget` and values' `runs::{Budget, MemoryBytes}` are two types for one concept.
  `MemoryBudget` keeps build 139's `#[non_exhaustive]` and derives `Clone, Copy, Debug, PartialEq, Eq`
  (sdk domain/capacity/types.rs:32-34).
  `memory::sysinfo(budget)` is main's factory, called only by edges.
- **Measurement.** `SessionReportPort` with `RoundTally` and its adapters `off()`, `check_session_line()` and
  `node_counters_event()` (spec.md section 9): no `bench-hooks` feature, no `print_measurement`, no `MEASURED` static.

### 5e. What stays private (and is the crate's body)

The request-to-ordinal map and the per-file-version request lists; the decoding of the store's answer rows into findings
(subject and key columns from `Programs::emit`, Symbol cells through the answer words execute keeps beside the rows,
M1, M2); the
parameter conversion to programs' `PlanConstant` (today `entry.rs:206`); the host-relation checks; the unread naming;
the call-to-call state of decision 4; the tip executor's `ReportSelection` (one implementor, `Vec<usize>`), which
becomes plain code in the report split (review D, ledger row 215); the shaping of `query run`'s table from the decoded
findings.

### 5f. What stops being public, and the counts

| Side | Public items in the concept | In the draft |
|---|---|---|
| main core: lint 21, open 6, memory 3, row_sink 11 | 41 | `LintUseCase` and `MemoryPort` with its error and factory carried; the rest listed in api.txt `# NO LONGER PUBLIC` |
| main SDK lint module | 37 | its request and report types carried; `lint`, `lint_with`, `prepare` gone already at the tip |
| tip core: lint 20, memory 3, row_sink 11 | 34 | the dead family gone; `FindingCoordinates` to domain/tree (`ryo_tree::Locate`); row sink to the command line |
| tip SDK lint module | 38 | 26 types stay here or move to their concepts; 5 `pub mod`, `Linter`, the SDK's composition types stay in the SDK |
| drafted | 63 items + 55 variants | — |

### 5s. System review

- **Rule ids are a promise.** In `rows`, rules are numbered by their query place from 1 ("1", "2", .., as `query run`
  numbers them, query/run/entry.rs:33); a request's rules keep the caller's `RuleId`s; an `Unrunnable { id, .. }`
  carries that id, so an edge finds the refused text (cli review, sdk A3). The spanned
  refusal (`LintError::Rule { id, error }`) is made by the edge: it calls validate on the text of each `Unrunnable`
  rule (compose at the edge; validate decision 3); lint gains no `refuse` part.
- **`Corpus`** is `Given(Vec<CaseSource>) | Disk(ryo_corpus::CorpusListing)` (shared vocabulary B2); the SDK's re-export
  follows.
- **Bytes.** Step 2 never keeps a file's bytes; step 6 reads each file inside its job (corpus review 1). The cache's
  digest is the cache's (corpus decision 3; cache sheet 5e corrected): corpus hands only `Stamp`.
- **Send.** `S` is not `Send`; the scan use case opens it inside each scan job from its injected factory, and the
  cross-file use case inside each cross-file job (was "`St: Fn(WorkerCount) -> S + Sync` is called inside each scan job
  and handed to project's `run`"). What crosses back to the coordinator is plain data and `Handover`s of `S::Packed`
  tables (table S3). This settles L7 and store S4 once.
- **Hosts per request (L5).** `EnabledRule.request` and `ScanFile.hosted: &[&[S::Table]]` (execute): one scan per file
  serves every request listing it; step 5's "runs once per distinct host-row set" is that index.
- **Measurement (benchmarks A1).** The `check_session_line()` adapter writes the `CHECK_SESSION live` line with `calls
  requests failed_calls prep admission read_parse first second project assembly`; `read_parse`, `first`, `second` are
  the summed `ScanCounters.clocks` (filled in every build, as build 139 takes them: mechanisms.md M18). Core's
  `tests/allocation.rs` (`lint-allocation-test`) is restored as this crate's whole-path allocation test (benchmarks A6).
- **Linked languages (L6).** Lint builds `ryo_programs::LinkedLanguage` and `ryo_screen::ScreenLanguage` from each
  connection's existing `walk()` calls (`vocabulary`, `coverage`, `includes_expansions`, `named_declarations`,
  `source_words`); no new language call. no Option (reconcile): `absence_of` is `WalkEngine::coverage`; a
  relation is `Offered.absent` when it answers `Coverage::Absent(_)` and `available` unless it answers
  `Absent(NotYetRead)`; `source_words` answers `SourceWords` (`Undeclared` in place of `None`).
- **Row 18.** Answers leave each job as the store's packed answer rows (`S::Answers`, build 139's `Reported.rows`; M1)
  and are decoded after the jobs, as build 139's `deliver` does, into findings that hold words and positions only;
  hand-overs are the store's packed form (F2, was "decoded inside the job while the worker's dictionary
  layer is live"). Measured at the gate: the findings no larger than the tip's packed answer rows (58,324,039 bytes
  retained on the measured run, dagster).

### 5t. Tastemaker

Every line obeys the rules of tm-entries.md section 5.14 that reach this crate (`crate-lint`, `nu-hex-lint`, `pipeline`,
`idiomatic-rust`; tm-entries.md): rows V24 and V67 (lint's part) FIXED, V50 in part (decision 7), and the 11 error lines
the owner's rule adds.

- **Full path** (`import-directions`, V24): `ryo_lint::inbound::use_cases::lint::interface::LintUseCase` (an SDK-facing
  contract with `fixtures/contract.rs`, so `lint` and `rows` stay),
  `ryo_lint::inbound::use_cases::lint::use_case::LintUseCaseImpl` and its bundle `LintPorts` (was `LintParts`;
  `use-case-declares` admits the `<Name>Ports` bundle beside the struct).
- **Ports as `Arc<dyn ..Port>`** (`use-case-ports`, V50): what is crossed once per call, per load or per request is a
  `dyn` field: this crate's `LoadPort` (one adapter over programs' load, `ryo_lint::outbound::load::factory::programs`),
  `PathGlobsPort`, `KeptRunPort`, `SessionReportPort` and `RefusalPort`, project's population use case held directly,
  and the language and scheduler ports of their crates; the two corpus factories are boxed (`Box<dyn Fn(..) -> Box<dyn
  CorpusPort>>`: one corpus per distinct root and file set of a call, corpus review C2).
- **Kept against `use-case-ports`** (decision 7: one environment `LintUseCaseImpl<E: LintEnv>`, PATTERN.md rule 3): the
  scan, receive and cross-file use cases carry the store into per-file calls; none is object safe, and a `dyn` per cell
  read costs about +0.7% on dagster (the table spike) against perf row 39. Same decision as execute's 7.
- **No flat factory** (V67): `ryo_lint::outbound::memory::factory::sysinfo`.
- **Typed errors** (owner, no exception): reasons are `Message` or `ReadFailure`, byte sizes `MemoryBytes` or
  `ryo_corpus::FileSize`, widths `ryo_table::Count`, the language's name a `LanguageName`.

**Files.**

- `src/lib.rs`: `pub mod inbound; pub mod outbound; mod domain;` and the flat re-exports of the request,
  report and error types and the ports.
- `src/inbound/use_cases.rs` (`pub mod lint; pub mod rows;`), `src/inbound/use_cases/lint.rs`, `lint/interface.rs`
  (`LintUseCase`), `lint/use_case.rs` (`LintUseCaseImpl`, `LintPorts`, `LintEnv`), `lint/types.rs` (the request and
  report types above), `lint/errors.rs` (`LintError`), `lint/service.rs` (+ `service_test.rs`: the call's orchestration
  helpers that cross a port: the thread-local session reached on the owner thread (M19), the linked languages
  (`natives`), grouping a path across corpus values by `stat`, open's catalog check), `lint/use_case_test.rs`,
  `lint/fixtures/contract.rs` (the SDK-facing contract the SDK's tests run), `lint/acceptance.rs` (BDD).
- `src/inbound/use_cases/rows.rs`, `rows/interface.rs` (`RowsUseCase`), `rows/use_case.rs` (`RowsUseCaseImpl`,
  `RowsPorts`; the tip's `rows::answer`, open's budget check), `rows/types.rs` (`RunRequest`, `RunReport`, `Heading`,
  `Row`, `RowLimit` with `RowLimit::DEFAULT`), `rows/use_case_test.rs`.
- `src/domain.rs` (`mod admit; mod route; mod decode;`), and three private concepts, each `interface.rs` (one
  `pub(crate)` trait named for its directory) + `service.rs` (its `<Dir>Service`) + `service_test.rs`, no I/O:
  `domain/admit/` (`Admit`: a request's checks that need no file, the parameter conversion to programs' `PlanConstant`,
  the observation bindings, one `LoadRequest` per call from the deduplicated rules and the module catalogs),
  `domain/route/` (`Route`: the request-and-rule to `RuleOrdinal` map, the per-version request lists, sharding by size
  times requests), `domain/decode/` (`Decode`: answer rows into findings, the report split per request, naming unread
  files, `query run`'s table). Files: `src/domain/admit.rs`, `src/domain/admit/interface.rs`,
  `src/domain/admit/service.rs`, `src/domain/admit/service_test.rs`, `src/domain/route.rs`,
  `src/domain/route/interface.rs`, `src/domain/route/service.rs`, `src/domain/route/service_test.rs`,
  `src/domain/decode.rs`, `src/domain/decode/interface.rs`, `src/domain/decode/service.rs`,
  `src/domain/decode/service_test.rs`.
- `src/outbound/memory.rs`, `memory/interface.rs` (`MemoryPort`), `memory/types.rs` (`MemoryBudget`, `MemoryBytes`),
  `memory/errors.rs` (`MemoryError`), `memory/factory.rs` (`sysinfo`), `memory/adapters/sysinfo/adapter.rs` +
  `adapter_test.rs`, `memory/fixtures/fake.rs`, `memory/fixtures/contract.rs`.
- `src/outbound/load.rs`, `src/outbound/load/interface.rs`, `src/outbound/load/factory.rs`,
  `src/outbound/load/adapters.rs`, `src/outbound/load/adapters/programs.rs`,
  `src/outbound/load/adapters/programs/adapter.rs`, `src/outbound/load/adapters/programs/adapter_test.rs`,
  `src/outbound/load/fixtures.rs`, `src/outbound/load/fixtures/fake.rs`, `src/outbound/load/fixtures/contract.rs`.
- `src/outbound/session_report.rs`, `src/outbound/session_report/interface.rs` (`SessionReportPort`),
  `src/outbound/session_report/types.rs` (`RoundTally`), `src/outbound/session_report/factory.rs`,
  `src/outbound/session_report/adapters.rs`, `src/outbound/session_report/adapters/off.rs`,
  `src/outbound/session_report/adapters/off/adapter.rs`, `src/outbound/session_report/adapters/check_session_line.rs`,
  `src/outbound/session_report/adapters/check_session_line/adapter.rs`,
  `src/outbound/session_report/adapters/node_counters_event.rs`,
  `src/outbound/session_report/adapters/node_counters_event/adapter.rs`, `src/outbound/session_report/fixtures.rs`,
  `src/outbound/session_report/fixtures/fake.rs` (`RecordingSessionReport`); `src/outbound/kept_run.rs`,
  `src/outbound/kept_run/interface.rs` (`KeptRunPort`), `src/outbound/kept_run/types.rs` (`ScopeInputs`, `KeptRound`),
  `src/outbound/kept_run/factory.rs`, `src/outbound/kept_run/adapters.rs`, `src/outbound/kept_run/adapters/off.rs`,
  `src/outbound/kept_run/adapters/off/adapter.rs`, `src/outbound/kept_run/adapters/cached.rs`,
  `src/outbound/kept_run/adapters/cached/adapter.rs`; `src/outbound/budget.rs`, `src/outbound/budget/factory.rs`,
  `src/outbound/budget/adapters.rs`, `src/outbound/budget/adapters/resident_memory.rs`,
  `src/outbound/budget/adapters/resident_memory/adapter.rs`.
- `src/outbound/path_globs.rs`, `src/outbound/path_globs/interface.rs` (`PathGlobsPort`),
  `src/outbound/path_globs/types.rs` (`Glob`, `GlobSchema`, `GlobRefusal`, `PathGlobs`, `ListedNumber`),
  `src/outbound/path_globs/errors.rs` (`PathGlobsError`), `src/outbound/path_globs/schemas.rs` + `schemas_test.rs`
  (`TryFrom<GlobSchema> for Glob`), `path_globs/factory.rs` (`globset`), `path_globs/adapters.rs`,
  `path_globs/adapters/globset/adapter.rs` + `adapter_test.rs`, `path_globs/fixtures/fake.rs` (`PathGlobsFake`),
  `path_globs/fixtures/contract.rs` (`check`).

### 5j. Injection

Owner: dependency injection "makes testing so much easier"; the store must be swappable without contract changes.
PATTERN.md rule 3: long-lived collaborators go in at `new` as generic parameters (A), one environment trait once a
service holds another crate's service or more than three (B), `dyn` only at a boundary crossed once per call or file
(C); per-worker state (the worker's store, its dictionary layer) is made from an injected factory into the worker's
scratch; a method takes only the entity; only edges name concrete types. Every changed api.txt line is tagged `` with
its old text.

```text
/// The environment the edge names: lint's scan, receive, cross-file and spread use cases and the kit.
pub trait LintEnv: Send + Sync {
    /// Execute's scan, crossed per file over the worker's store.
    type Scan: ScanUseCase;
    /// Project's receive, packing each file's hand-over in the scan's store.
    type Receive: ReceiveUseCase<<Self::Scan as ScanWorkers>::Store>;
    /// Project's cross-file run over the same store.
    type CrossFile: CrossFileUseCase<Store = <Self::Scan as ScanWorkers>::Store>;
}
/// What lint is built with; no store field, since the store factory goes to the scan and cross-file.
pub struct LintPorts<E: LintEnv> { .., scan: E::Scan, receive: E::Receive, cross_file: E::CrossFile, .., workers }   // no `stores`
impl<E: LintEnv> LintUseCase for LintUseCaseImpl<E>
```

- **Form B.** Lint holds three other crates' services; they are one environment, `LintUseCaseImpl<E: LintEnv>`, beside
  the struct in `use_case.rs`. Every other collaborator stays `Arc<dyn ..Port>` (form C: crossed per call, request or
  job).
- **No store, no opener.** `St` and the `stores` field go: the factory is injected into the scan use case
  (`ScanEnv::Stores`) and the cross-file use case (`CrossFileUseCaseImpl<F>`). Once per call lint calls
  `scan.share(inputs)`; per job and worker, `scan.open(&shared, WorkerShare(active), JobRules(..))`, which makes the
  request's host tables, then per file `scan.scan(..)` and `receive.receive(handover.file(), &scratch)`; after the last
  file `cross_file.cross_file(run, handovers)`.
- **Rows.** `RowsUseCaseImpl<E: LintEnv>` holds the `LintUseCaseImpl<E>` its `new` builds and the
  memory port, `Arc<dyn MemoryPort>` (form C: crossed twice per call); it names no other environment.
- **Decision 7 settled: generic ports, per PATTERN.md.** The three stay static (`use-case-ports`' generic form); a `dyn`
  per cell read costs about +0.7% on dagster (the table spike) against perf row 39.

**Surface.** Owner: "the ONLY contracts that we should see are the use cases". api.txt has three sections: USE CASES
(the two use cases and their request, report, error and point types), PORTS (the ports lint alone uses: `MemoryPort`,
`SessionReportPort`, `KeptRunPort`, `RefusalPort`, `LoadPort`, `PathGlobsPort`, each with what an implementer must
build) and FACTORIES (the bundles, the environment, the constructors and the adapter factories). Lint holds the
corpus's own port directly, with no wrapper; the cache's port is held only inside lint's `kept_run::factory::cached(C)`
adapter, behind `KeptRunPort` (ledger L45). `LanguagePort` and `SchedulerPort` stay with their crates: several
unrelated crates use them.

### 5L. Leaks

Owner: "we also need to prove that language concepts and benchmark rules have no leaked into any of the ryo crates"; "we
dont want an engine built around rules we're benchmarking on". `checks/leaks.py` prints nothing over this crate's
listing, pages and every line its moves.tsv carries, read as the builder writes it (a row's `L<n> «old» -> «new»` and
`L<n> drop`).

- The fake language's extension and paths are made up (rows 10, 13, 49); the example is named for what it holds (row
  48); the corpus fixture's comments name no language (row 59).

### 5df. Data flow

Owner: "we need to prove the data flow before we commit." `checks/dataflow.py` (the interface DAG) and the composition
probe (`idiomatic-sh-ryo-probe`, cold `cargo check -D warnings`) found what this section changes; each api.txt line is
tagged ``. Build 139's mechanisms are moved, not redesigned.

- **The path globs move here whole from corpus** (dataflow.md D19; the Tastemaker finding `plugin-schemas` on corpus'
  `path_globs/schemas.rs`). moved `PathGlobsPort` here, its one user, and left the rest in corpus behind a use case; so
  corpus' `schemas.rs` stood at no port of corpus, and `plugin-schemas` flagged it. Only the schema could not move:
  `TryFrom<GlobSchema> for Glob` must sit with `Glob` (its field is private: only its crate makes one), and `Glob` with
  the calls that compile it, which corpus cannot keep without naming lint (lint imports corpus: a cycle). So `Glob`,
  `GlobSchema`, `GlobRefusal`, `PathGlobs`, `ListedNumber` and `PathGlobsError` are lint's
  (`src/outbound/path_globs/{types,errors}.rs`), the conversion is in `src/outbound/path_globs/schemas.rs` beside the
  port's `interface.rs`, and the port's one adapter is the globset one (`adapters/globset/adapter.rs`, build 139's
  `PathFilter` and `select`, sdk call_cache.rs:13-114, 161-215, perf row 55), built by `factory::globset() -> impl
  PathGlobsPort`; the wrapper `factory::path_globs(G: PathGlobsUseCase)` goes. The fake and the contract cases are
  lint's private fixtures, as for its other ports. `globset` becomes this crate's dependency. Lint's entry lists
  `path_globs` in `plugins` (tm-entries.md): a glob is text a host wrote, the data whose shape is not ours. The SDK
  re-exports `ryo::linter::{Glob, GlobSchema, PathGlobsError}` from here (path c's `Glob::try_from(GlobSchema)` is
  unchanged for Tastemaker).
- **`CALLS` `Profile`** (dataflow.md D18; dataflow.py: `Profile` unreached): build 139's session flushes the operator
  ledger once per round (sdk lint/session/entry.rs:407, moved to lint's use case); the listing's `# DATAFLOW` comment
  names it.

## 6. Proof it brings

| Proof | Source | Fate |
|---|---|---|
| `fixtures/contract.rs::check` (3 rows: no rule no unread, blank id, duplicate id) | main core | **restated**: the contract test every `LintUseCase` runs, over fakes of the handed-in parts |
| 19 use-case tests, 97 rows | main core `use_case_test*` | **restated** by group: `rules` 19, `refusals` 4, `runs` 16, `use_case_test` 10 test this crate (rules, refusals, cold/warm/edit runs through a fake `CachePort`); `lifecycle` 23 split: the store-damage rows (`a_store_cut_short_...`, `..._byte_flipped_...`) to the cache sheet, the plan-reuse rows (`compiles_each_rule_once_per_session`, `interleaved_runs_naming_different_rules_compile_each_rule_once`) here, against decision 4; `project_budget` 6 to the project sheet's budget guard; `guards` 10 and `inapplicable_identity` 6 not read row by row (section 11) tests-coverage.tsv: 27 tests with 123 case rows of main core's `use_case_test*` restated here, 4 tests with 27 rows in inbound/validate. |
| 2 scenario outlines, 4 examples | main core `acceptance.feature` | **restated** as lint scenarios (two violations and an unread file; text only; refused rule; corpus down) |
| 3 tests, 2 examples | main core `open` | **restated** under decision 5 (catalog answers; budget larger than the machine refused) |
| 42 tests | tip `sdk/tests/lint*.rs` | **carried** as they are: they go through the SDK's `Linter`, whose surface does not change; they are the end-to-end proof of `lint` |
| `the_linked_executor_answers_lists_and_a_dropped_linter_closes_its_session` | tip `sdk/src/resources/linter/lint/entry_test.rs:59` | **restated**: N requests give N results in order (row 17); the linked-executor half goes with the link point |
| `walk_test.rs` 1, `session/entry.rs` 1 | tip SDK | the walk test to corpus; the version-environment test restated here |
| SDK unit tests, 6 over 47 rows | main `entry_test`, `schemas_test`, `composition_test` | `schemas_test` (rule id and glob parsing) to plan and corpus; the rest restated here where they test a call |
| memory: 2 adapter tests, 3 fake tests | main core; the fake deleted at the tip | adapter tests carried; **fake and its tests restored from main**; the tip's port contract `memory/fixtures/contract.rs` is what the adapter's `succeeds`/`refuses` and the fake's `succeeds`/`refuses`/`fails` rows run (carried) |
| `rows` rows (`rows_of_the_rules_own_columns_are_written_up_to_the_limit`, `fails_when_memory_port_fails`, open's `fails_when_memory_cannot_be_read`, the new `rows_reads_memory_before_the_first_scan`) | main core; new | restated in `rows/use_case_test.rs` over a fake `MemoryPort` handed to `RowsUseCaseImpl::new` |
| row sink 4, coordinates 1 | both | move with their code (command line; execute) |
| **missing** | — | seam tests that one call loads once for N requests sharing rules (row 6: count `load` calls); that screens are prepared once per language per job (row 19; M14, was "per call"); that a full cache hit calls neither `load` nor `scan` (row 14); that `rows` reads memory before the first `scan` |
| **missing (review B5)** | the tip's nested rayon jobs (the reason `on_owner` was added, 753bddbb90) | a seam test, not an open note (still needed with M19: build 139 added `on_owner` for this case): `lint` called from inside a job of the edge's own scheduler (`SchedulerPort::run` with one job that calls `lint`) at 1, 2 and 10 workers answers every request once and does not deadlock, over the real `rayon_over` adapter; it pairs with the scheduler contract rows d2502dca4 wrote (`run` from inside a job), which the scheduler sheet keeps |
| **missing (adversarial review)** | — | a compile-time assertion that `Box<dyn LintUseCase>` and `Box<dyn RowsUseCase>` are `Send + Sync` (object safety); a file listed by two requests with different rows for one host relation answers each request with its own rows, and one listed by two requests with none is scanned once (count `scan` calls); a call with 2 files on 10 workers opens 2 stores, each with the share of 2 (row 54); a warm call with one edited file reads every file once and the edited one is not read twice; a cold call over a keeping cache reads each file once |
| `query run`'s 45 frozen answers | tip `cli/src/resources/query/run/command_test/frozen/` | **carried** at the command line; they now prove `RowsUseCase::rows`'s table byte for byte (headings, `rule`, `line`, `column`, `total`, `shown`) |

Planted bugs the restated tests must catch: answers out of request order (row 17 test); a second `load` per request
(row 6 test); `keep` after return (`lint_cache.rs:109`); a refused rule answered as empty (`refusals`); a walked corpus
not walked (`lint_refusals.rs: a_walked_corpus_walks_the_repository`).

## 7. Perf gains it carries

Rows of `perf-gains.tsv` whose crate column names lint (6, 10, 17), then the rows lint must keep working though another
crate owns them.

| Row | Gain (measured) | State | What in the draft keeps it |
|---|---|---|---|
| 6 | three drivers joined (LOSS: fastapi 0.941 -> 1.702 CPU-s, start-up 73.6 -> 295.5 ms) | live, regression open | Lint makes ONE `LoadRequest` per distinct host-declaration set of the call (one when the requests declare alike, decision 10) and calls `load` once per set; execute takes ordinals into that one set and admits nothing. The double admission (SDK `admit`, entry.rs:477, then `Batch::admit` through `register_query`) has no place to live: lint has no admission of its own and no `Batch` |
| 10 | per-request blake3 hashing and a whole-call cache (+600 M instructions; 205 whole calls reused cold) | live, unjustified | The scope key is made only inside the `cached` adapter (`off()` makes none and reads nothing); a file's content key and its record are made on the one path whatever adapter is held (owner D4), their cost under `off()` a lever measured after the move (levers.md); with the cache's one `KeyWriter`: one field per distinct rule text per call (not per request), a file's key from the scope key, path, executable bit and a content key made once per file version per call, never per scope or per request (cache sheet row 10); no per-request rehash of the rule text (`call_cache.rs:216` today). The whole-call memo (`completed_calls`, entry.rs:103, 529, 549) is not carried (decision 3). **Done when** (review C): the Tastemaker check is measured on build 139 and on the draft in one quiet window, CPU and wall, one and ten workers, and no cell is worse than build 139 beyond its noise floor (gate-outcome.md; the check measures the old SDK while Tastemaker stays pinned); if one is, the memo comes back inside lint (private) before the owner agrees the sheet |
| 17 | the Tastemaker check submits its calls in rounds (Ryo part 29.013 -> 25.541 CPU-s) | live | `lint(Vec<LintRequest>) -> Vec<Result<..>>`, one result per request in order; one load, one screen preparation and one spread over workers per call |
| 14 | warm store: a full hit answered before preparation (rerun Django 62.0 -> 32.1 ms) | live, **at risk (review B6)** | Step 2 of 5b reads the cache's snapshot once and looks each request's scope up before `load`; only for a kept scope are its files read (spread over workers) and hashed, the misses' bytes kept for their scan, so a hit costs one read and no load and a cold run reads nothing early; a request whose files all hit and whose rules are replayable calls neither `load` nor `scan`. For a request with cross-file rules this holds only with cache decision 3 (replay cross-file answers on a full scope hit), which review B6 makes part of the draft, not optional: on a full scope hit lint does not enter the cross-file phase. Unmeasured: K's findings-only store gives 87 ms against the bar's 32 ms (cache sheet.md:441). **Done when**: the warm and one-edit cells are measured on ba657e79b plus cache decision 3, each at build 139 or better, before the owner agrees this sheet (decision 6) |
| 19 | pair screen across the whole session (22.34 -> 17.04 CPU-s) | live | execute's `open` prepares the screens once per language per job over the call's one `Programs`, shared by every request of the call (M14); across calls the thread-local session keeps each loaded `Programs` with its `ScreenRequirements` and no `Screens` (decision 4, M19, ledger L85). |
| 13 | one frozen prepared set for every worker (ten cores fastapi 3.62 -> 1.38) | parked | Not built in this rebuild: mechanisms.md M8 makes it the first later perf iteration. Lint hands every job the same `&Programs` through `ScanWorkers::open`, which binds the worker's programs once per worker as build 139's visit does (M8); `gate-outcome.md` still names this crate for the ten-worker cells, so the gate reports them OWED (the contract review, Needs other crates). |
| 50, 51 | file versions shared by inode and content; absence known from the read | live | One corpus value per (root, given files) per call, shared by its requests, so the observation memo is the tip's per root; a listed inventory makes no syscall; lint reads each distinct file version once per call through `CorpusPort::read` inside the worker job (the tip reads inside each shard's visit) and passes the `FileVersion` (or its `CorpusError`) to `scan`; one path under two corpus values is grouped by identity with one `stat` per member, as the tip |
| 55 | literal include lists probe the sorted listing (52,833 probes replace 9,416,109 inventory visits; rule checks and path selection 1.879 -> 0.976 CPU-s), prefix ranges where cheaper by count (2,917,414 matcher visits avoided on Ryo) | live, in the SDK | `PathGlobsPort::select` over a sorted `&[FilePath]` in the globset adapter (build 139's `PathFilter`, sdk call_cache.rs:13-114, 161-215), `PathGlobs` concrete; corpus sheet 7 has the figures' sources |
| 52 | teardown skipped; store 291 MB -> 2.48 MB | live | `keep` before `lint` returns; nothing needs a destructor walk |
| 54 | `PoolBudget::for_workers` | live | `scan.open(&shared, WorkerShare(active), JobRules(..))` inside each job, `active` = `min(workers, shards)` as the tip's `shards.len()`, so a call with fewer files than workers keeps the larger share (store review S3); the scan use case makes the store from its injected `Stores` and `close` drops it inside the job |
| 2, 53 | the kept store's size (defect open) | live, parked | Behind `CachePort`; lint hands the cache findings per file, never plans or frontier columns |

**Aim 3, perf changes from the history that would have landed inside lint alone under this draft:** row 17's engine side
(take a batch, answer in order), row 10's whole-call memo (and its removal), row 14's ordering (ask the cache before
loading), the admission half of row 6 (stop re-shaping each request; build one load), and the move of `query run`
onto the executor (7360de99c4, 2bde413a94, no figure of its own), which crossed the command line and the SDK and would
land in the rows use case alone (review B8). **Still crossing:** row 10's
keys (cache and corpus), row 6's one load (programs), row 53 (cache, and the plan's proof of file-local rules), row 2
(cache and the edges), row 17's Tastemaker half (its caller).

## 8. Benchmarks that cover it

| Benchmark | Where | What it calls in lint's concept today | After the draft |
|---|---|---|---|
| Ruff, Oxlint and Clippy linter benchmarks and their case suites | the benchmark crate's local engine adapter: `let built = linter::Linter::new(  @2a207464c:crates/ryo/crates/benchmark/src/outbound/engine/adapters/local/adapter.rs:63` and `let report = engine.lint(vec![LintRequest {  @2a207464c:crates/ryo/crates/benchmark/src/outbound/engine/adapters/local/adapter.rs:206` | the SDK's `Linter::new` and `Linter::lint`; the tracing event read at `if row.target != "ryo::node_counters" {  @2a207464c:crates/ryo/crates/benchmark/src/application/profile_evidence.rs:325` and `const NODE_COUNTERS_TARGET: &str = "ryo::node_counters";  @2a207464c:crates/ryo/crates/benchmark/src/outbound/engine/adapters/local/writer.rs:24` | unchanged calls (the SDK surface is the owner's and stays); lint emits the same event with the same `runs`, `nodes` fields |
| the lint images `vec`, `vec_ts`, `vec_rust` (the bar table) | `let engine = sdk::Linter::new(  @2a207464c:crates/ryo/crates/executor/benches/lint_image/main.rs:144`, `.lint(vec![request])  @2a207464c:crates/ryo/crates/executor/benches/lint_image/main.rs:154`, `sdk::print_measurement();  @2a207464c:crates/ryo/crates/executor/benches/lint_image/main.rs:157` | `Linter`, and `print_measurement` under `bench-hooks` | the same three calls; `print_measurement` prints lint's own lines. The `CHECK_SESSION` line's executor-internal fields (`bound_proofs`, `literal_positions`, `distinct_pairs`, `requirement_programs`, `requirement_bindings`, `visit_projects`) are not reachable from lint; no gate script reads them (`short-check.sh`, `window-nine.sh`, `price.py` grep clean), only older experiment scripts under `build/redo-lowering/` |
| the Tastemaker check (`tm` image) | `Ok(ryo::linter::Linter::new(  @2a207464c:crates/tastemaker/crates/core/src/outbound/analysis/adapters/ryo/adapter.rs:73`, `let mut linted = linter.lint(sent).into_iter();  @2a207464c:crates/tastemaker/crates/core/src/outbound/analysis/adapters/ryo/adapter.rs:150`, `ryo_sdk::linter::print_measurement();  @2a207464c:crates/tastemaker/benchmarks/project/live/tm_main.rs:72` | `Linter` in rounds (row 17) | unchanged |
| the Tastemaker benchmark project's capture | `use ryo_executor::check_session::replay;  @2a207464c:crates/tastemaker/benchmarks/project/live/capture.rs:4` | the executor directly, not lint | breaks with the executor; it must call the SDK's `Linter` (programs sheet says the same) |
| `query run` cases | `let report = sdk::lint::rows::answer(&linter, lint, usize::try_from(request.limit.0).unwrap_or(usize::MAX), memory)  @2a207464c:crates/ryo/crates/sdk/src/resources/query/run/entry.rs:70` | `rows::answer`, then the SDK's shaping | `RowsUseCase::rows`, which answers the finished `RunReport`; the bytes the command line prints are unchanged (the 45 frozen answers) |
| the twelve workloads and the bar table | evidence `build/ports/short-check.sh`, `build/tm-int/scripts/window-nine.sh` | the built binaries | unchanged |
| a bench of lint alone | — | none on either side | none proposed: lint's own cost is per call (admission, decoding); the images measure it |

## 9. Checks

IMPORTS: table,tree,symbols,relations,operators,ryoql,plan,programs,screen,execute,project,language,corpus,cache,scheduler,measure

CROSSED: per call

- **Directions.** `inbound` may import `application`, `domain` and `outbound`: screen, execute, project are application;
  table, symbols, relations, operators, ryoql, plan, programs are domain; language, corpus, cache, scheduler are
  outbound. No inbound crate: lint answers a refused rule `Unrunnable` and the SDK edge asks validate for its spanned
  wording (today the session calls the SDK's `validate` itself, entry.rs:200, which in the tree would be an import
  between inbound crates; validate sheet decision 3). No
  `store`: the store is the scan's and the cross-file's (their injected factory, ); lint reads it only through
  `ryo_table`'s traits over `S::Answers`. Outside crates: `globset` (the path globs, ), `sysinfo` (the
  memory adapter), `thiserror`, `tracing` (the event); `rayon`, `blake3` and `ignore` leave lint (scheduler, cache,
  corpus). `ryoql` is imported for data only (`RyoQlQuery`, `RefusedQuery`, `ObservationName`).
- **No layout word.** No `Table`, `cols`, `Batch`, `World`, `Live`, slot or `Rc` in a signature; answer tables stay
  inside the crate (`S::Table` only in private code).
- **How often.** `lint` and `rows` once per call (one indirect call: the edges hold `Box<dyn LintUseCase>` or `Box<dyn
  RowsUseCase>`); inside, lint calls `on_owner` once per call (M19) and once when it drops, a corpus factory once per
  distinct (root, given files), `inventory` and `root` once per request, `lookup` once per request and `keep` once per
  call, crosses `load` once per host-declaration set, `prepare_screens` once per language per job
  (M14), `open` and `close` once per job, `scan`, `CorpusPort::read`, the file cache lookup, `Handover::file` and
  `receive` once per file (`scan` once more per distinct host-row set only for a file whose rules read a host relation),
  `run` once per call. Nothing per row crosses a contract and nothing is built per cell: decoding
  takes one reader per answer table and one cursor per column, then `at` per cell, all generic over `S` (the table
  spike's lesson, F8). The three use cases lint holds are generics (form B); the `dyn` left is the ports crossed per
  call, request or job, `SchedulerPort::run`'s job closures (once per job), the memory port in `rows` (twice per call)
  and the edge's `Box<dyn ..UseCase>` (once per call).
- **Isolation.** Replacing lint's implementation touches only this crate; a perf change to admission, decoding, the
  cache's ordering or the request-to-file map lands here alone (section 7). Adding a language touches nothing here.
- **nu-hex inside.** `src/inbound/use_cases/{lint, rows}` (traits, impls, parts), `src/outbound/{memory, load,
  path_globs, session_report, kept_run, budget}` (ports, their adapters, fakes and contracts under `fixtures`),
  `src/domain/{admit, route, decode}` (private concepts, no I/O; 5t Files).
- **Tastemaker.** New entries `crate-lint`, `nu-hex-lint`; the stale `pipeline` spec (tip line 113) re-pointed to
  `crates/inbound/idiomatic-sh-ryo-lint/src/inbound/use_cases/lint`; the stale allocation entry (tip line 88) re-pointed
  to a lint allocation test or removed with a reason; the command line's dependency on the SDK at the tip
  (`ryo_sdk = { package = "idiomatic-sh-ryo-sdk", path = "../crates/sdk" }  @2a207464c:crates/ryo/cli/Cargo.toml:22`)
  contradicts `edges-apart` and goes once both edges call lint.

## 10. Decisions for the owner              (each: the example from the code; why; what we get; my recommendation)

1. **The request vocabulary: one definition per concept.** Example: the SDK's `linter` module re-exports 36 lines of its
   own `domain` types beside the lint types (`sdk/src/resources/linter.rs`); several repeat a concept another
   crate defines: the SDK's `RuleId` beside plan's `RuleId`, `ParameterName` beside programs', `ObservationKind` (six
   variants) beside `CellKind`, `ProviderCode` beside the executor's `ProviderFault`, `LintError::Rule` carrying
   validate's error where ryoql's `RefusedQuery` is what validate itself carries, the SDK's `RelativePath` beside the
   language contract's `FilePath`, its `ExecutablePermission` beside corpus', `RowNumber` meaning a host row while the
   table uses it for any row. Why: one definition per concept, and inbound crates cannot share types with each other, so
   what lint and validate both use must sit in domain. What we get: lint owns only lint's words (request, rule, report,
   finding, place, unread, its error); the SDK re-exports them and the domain ones. Cost: the SDK's surface changes
   names it re-exports (the owner allowed breaking changes); plan's `RuleId` must gain the SDK's non-blank check
   (`RuleId::try_from`, a private field). **Recommend: yes, as drafted.** Accepted (owner: accept all picks for now):
   one definition per request word, in its owner; lint keeps only lint's own words.
2. **`query run`'s rows answer, and where its table is shaped.** Example: `rows::answer(linter, request, limit, memory)`
   (rows.rs:29) is crate-private to the SDK by an earlier decision ("no hidden Linter method, no hidden LintReport
   field", `2bde413a94`), the SDK's `query::run` then shapes the table (entry.rs:20-106, about 85 lines), and the
   command line's `query run` needs the same answer while an edge cannot import the other. Why: without a lint call for
   it the command line keeps a second path or keeps depending on the SDK; with the shaping left at the SDK, the command
   line (which composes `query run` itself, cli decision 1) would write those 85 lines a second time (review B8). What
   we get: `LintUseCase::rows(RunRequest, &memory) -> RunReport`, the finished table; the SDK re-exports `RunRequest`,
   `RunReport`, `Heading`, `Row`, `RowLimit` under the names users write today and the command line prints; the SDK's
   `Linter` does not expose `rows`, so the owner's `new` + `lint` surface stands. Alternatives: main's `answer:
   AnswerShape` field on `LintRequest` (visible to every SDK user), or `query run` as its own inbound crate (a fourth
   inbound crate the tree does not have). **Recommend: the `rows` method answering the finished table, memory handed to
   the call (review B8).** Accepted (owner: accept all picks for now): a second call, `rows`, returns the finished
   table, with the memory budget passed to that call only.

3. **The whole-call memo.** Example: `completed_calls` keeps up to 128 small reports per pool and answers an identical
   later call from memory (entry.rs:103, 529-556); row 10 measured +600 M instructions of hashing for 205 reused calls
   out of 46,831. Why: it is a second cache beside the kept store, keyed by its own `CallKey`. What we get by dropping it:
   one cache (`CachePort`), keys computed once per rule text. Risk: the Tastemaker check or the case suites may have
   leaned on it; the check's bar (5 s) is the measure. **Recommend: drop it.** Made (owner: make it now): dropped.
   Measured at the gate: the Tastemaker check on build 139 and on the draft in one quiet window (CPU and wall, one and
   ten workers), no cell worse than build 139 beyond its noise floor (gate-outcome.md); a miss is a perf bead, not a
   memo the builder restores (review C; section 7 row 10).
4. **What one call leaves for the next (owner D4).** Example: the tip keeps a `Live` session per linter in a
   thread-local map (entry.rs:4), keyed by `NEXT_SESSION` and released when the linter drops, and runs the whole call on
   the pool's owner thread to reach it; between calls it reuses answered (file version, binding) pairs, built project
   populations, admissions per program and host schema, interned host tables, the selection memo and glob filters, and
   each program's screen requirements. Owner decision D4: "4. you should do what is best for ryo's perf profile and tm
   will figure it out after" / "why no cache" / "cache was one of our crates and concepts" / "wgy wouldw e have a
   switch" / "we've worked hard to avoid ... many paths and just hve a single one". **Outcome (Accepted, owner decision
   D4; parts (1) to (4) are the PM's application, part (2) the code's way):** (1) a cache is always handed in and there
   is ONE path: lint calls `KeptRunPort::lookup` and `keep` on every call and never branches on the adapter (`off()` for
   a one-call process, `cached(memory)` for a linter called again, `cached(file)` for reuse on disk); (2) no reuse
   between calls is dropped: the six kept things of 5b step 9 move as build 139 holds them, answered pairs behind the
   cache's record, the rest in the thread-local session on the owner thread (M19), nothing of it public; (3) whether
   releasing any of them is better for Ryo's own cells is decided by a measurement after the move (levers.md); (4) no
   gate line waives a Tastemaker cell. A nested call from inside a scheduler job does not deadlock (a seam test at 1, 2
   and 10 workers, section 6).

5. **Fates of main's contracts lint no longer calls.** Examples: `OpenUseCase` (main open/interface.rs:7; deleted at
   `35b6eaf0cf` on "nothing calls it"), `RowSinkPort` (main row_sink/interface.rs:10; at the tip implemented and called
   only by the command line), core's second type family (read only by the command line's `remedy.rs:71` and test
   fixtures), `FindingCoordinates` (read by the executor), `DEFAULT_LIMIT` (read by the command line's `--limit`). Why:
   a designed contract is not dropped for lack of a caller; each needs a home. What we get: `OpenUseCase` folded into
   lint (its catalog check where languages are linked, its budget check in `rows`), its 3 tests and 2 examples restated
   there; `RowSinkPort` to the command line, the one edge that writes rows; `DEFAULT_LIMIT` here as `RowLimit::DEFAULT`,
   with the table it limits (review B8); `FindingCoordinates` to domain/tree as `ryo_tree::Locate`; core's second family
   deleted with `core`. **Recommend: as listed; `OpenUseCase` needs your yes because it is a designed use case being
   folded, not moved.** Accepted (owner: accept all picks for now): as listed: `OpenUseCase` folds into lint, the row
   writer goes to the command line, the line/column helper to `execute`.
6. **The warm-rerun cell (review B6; the owner decides on the measurement).** Example: build 139 answers a Django warm
   rerun in 32 ms because the whole session is kept (row 14); the cache draft drops that store, and K's findings-only
   store gives 87 ms (cache sheet.md:429, 441). Lint's step 2 answers a full hit before `load`, but for a request with
   cross-file rules only if the cache replays their answers on a full scope hit (cache decision 3). Why: aim 1, every
   cell at build 139 or better. What we get: the review makes cache decision 3 part of the draft, and lint is written to
   it (on a full scope hit, the cross-file phase is not entered; section 7 row 14). **Review's recommendation, which
   this draft follows: if a cell is worse than build 139, the sheets change, not the bar.** Measured at the gate: Django
   warm rerun and one edit no worse than build 139's own figures (85.8 ms wall, 85.6 ms CPU, and 2,313.2 ms wall,
   2,280.3 ms CPU, gate-outcome.md:309-310) beyond their noise floor (6.67% and 6.05% wall), with cache decision 3.
7. The lint use case keeps its scan, receive and cross-file use cases generic against Tastemaker's `use-case-ports`;
   every other collaborator is an `Arc<dyn ..Port>`. Settled (DI): **generic ports, per PATTERN.md** (rule 3, form B:
   one environment `LintUseCaseImpl<E: LintEnv>`; the store opener `St` goes, since the factory is injected into scan
   and cross-file). A `dyn` per cell read costs about +0.7% on dagster by the table spike (the table spike); perf row 39
   (django 16.29 -> 13.93 CPU-s) rests on static reads; `use-case-ports`' generic form admits it.
8. **Main's four report fields with no successor.** Example: main's `LintReport { dependencies,
   features, work, handovers }` (core/src/inbound/use_cases/lint/types.rs at f4ae3bd802:154-156); at the tip nothing
   fills them, and the drafted `LintReport` has none. Why: `work` and `features` are the per-step observer's output,
   which application/execute decision 7 dropped; `handovers` counts a cross-file implementation detail; `dependencies`
   no host reads at the tip. What we get: one report, findings and their places. **Recommend: drop all four.** Accepted
   (owner: sure.): drop `work`, `features`, `handovers` and `dependencies`; core's lint types, execution_domain's
   features and values' `Session` are left behind with these words (inbound/lint moves.tsv rows 75 and 240,
   domain/operators moves.tsv rows 856-858).
9. **Report words that read like layout.** Example: `RunReport { columns: Vec<Heading>, rows: Vec<Row>, .. }`,
   `Finding.columns: Vec<FindingColumn>`, `HostRelation.rows: Vec<HostRow>` and `Slot::{Is, Nothing}` (api.txt USE
   CASES), the tip SDK's names, which the SDK re-exports and Tastemaker and the command line read. B5 names "rows,
   columns, slots" as layout words. Why: here they name the table `query run` prints, the cells a host hands in and a
   value that may be missing (the `Option` replacement), not how the engine lays out memory (PATTERN.md section 5, test
   5: `cols`, `cells`, `Vec<Vec<u64>>`); renaming them changes the SDK names users write. What we get by keeping them:
   the SDK's surface stays as the owner fixed it. **Recommend: keep the names; read B5 as the storage-layout rule.**
   Open: only the owner can say which reading B5 means. Accepted (owner: "sure whatever those look fine"): the report
   keeps `rows`, `columns` and `Slot`: they are lint's report words for what users see, not a memory layout; checklist
   B5 is about storage.
10. **How many loads a call makes when its requests declare host relations differently.** One load per distinct
   host-declaration set (each relation's name and its columns' names and kinds), one in the usual case; each set's
   `LoadedRules` kept in the session. Made, a reading of the code: build 139 admits per program and host schema
   (replay/batch.rs:265-273); programs decision 6.
11. **How the owner-thread session is keyed and released.** By a session number each `LintUseCaseImpl` takes at `new`
   from a process-wide counter; released by `Drop for LintUseCaseImpl` through `SchedulerPort::on_owner`;
   `LintUseCaseImpl<E: LintEnv>` and `RowsUseCaseImpl<E: LintEnv>` carry the bound so the `Drop` can be written. Made, a
   reading of the code: build 139's `NEXT_SESSION` (executor.rs:19-20) and `impl Drop for Linter` (entry.rs:82-88); the
   bound is the compiler's (fit.rs `closes`).
12. **What a store failure does to a call.** `KeptRunPort::lookup` answers `Result<KeptLookup, CacheError>`: a store
   that cannot be read refuses the request with `Execution` and the store's text; `keep` is infallible: the `cached`
   adapter writes a failed keep to standard error and the answers stand. Made, a reading of the code: build 139 refuses
   every request when its store cannot be opened (session/entry.rs:51-53, :297) and only prints a failed publish (:58,
   :113-115); ledger L79, requests/lint.md R-LINT-1.
13. **Which bytes outlive a worker job.** A job returns the `FileVersion` of each file listed by a request with
   cross-file rules; lint holds those until the cross-file run and drops them after; every other file's bytes are
   dropped inside the job. Made, a reading of the code: check_session.rs:841-847, replay/batch.rs:553-554 (ledger L44).
14. **Where `query run`'s failures and their wording live.** `RunError` (7 variants, `#[non_exhaustive]`) with
   `from_lint` and `QueryPlurality` move here from the SDK, so both edges print one mapping. Made, structure: build
   139's `error`/`among` (sdk query/run/schemas.rs:39-69) moved whole (ledger L54).
15. **What a lint load checks (owner D3).** A lint load only lowers each rule; the full typed checks run only for a rule
   lowering already refused, to word its message through `RefusalPort`; a rule with a typed fault that lowers still
   runs. Made, the code's way: build 139's `rule_error` -> `validate` (session/entry.rs:173-203); owner decision D3:
   "3. not following".

## 11. Not checked

- **Open after the adversarial review**, each in the adversarial review under "Needs other sheets": one `scan` serving
  requests with different host rows (execute), the language data a load and a screen need (language), cross-file
  hand-overs and answers over a store that is not `Send` (project, store, table decision 4 (d)), the composition of
  `Box<dyn LintUseCase>` (sdk, cli). Not measured: the double read of a missed file on a warm call is avoided by keeping
  its bytes; the cost of grouping a path across corpus values by `stat` is the tip's
 . each item now has its answer on another sheet: (1) one `scan` over requests with different host rows is the host-rows
 question, measured in S4 (one host-schema set per call, else lint loads once per set); (2) the language data a load and
 a screen need are asked at `open`, once per worker (mechanisms.md M10, M14); (3) what crosses between threads is packed
 blocks, `Tables::Packed: Send + Sync` (table api.txt:62; M3, M4), never a worker's store; (4) the SDK's `Linter`
 composes lint's use case (sdk api.txt:41), and the stub workspace of all 29 crates type-checks cold with `-D warnings`.

- **Quotes.** All 82 `@rev:path:line` quotes in this sheet were re-checked by a script running `git show "REV:PATH" |
  sed -n 'LINEp'` and comparing the trimmed line; 82 match, 0 differ. Inline `path:line` references without `@` were
  read by hand when the code was read (entry.rs:206, 529-556, rows.rs:29-67, errors.rs:14-130, tastemaker.toml lines)
  and are not script-checked. `api.txt` carries tags, not quotes.
- **Sheets written while this one was drafted.** The outbound sheets (language, corpus, cache, scheduler, store) and
  inbound/validate landed during this run; the draft was aligned to their names (`Languages`, `LanguageName`,
  `FilePath`, `ProjectSearchScope`, `PathGlobsUseCase`, `Glob`, `ExecutablePermission`, `CachePort` with `Kept` and
  `KeyWriter`, `Stores::worker`, `WorkerCount`, validate's decision 3) and `check-types.py` reports no type of this
  listing defined twice; `check-graph.py` passes. Their bodies were read only where they name lint. After this revision
  `check-types.py`'s "defined nowhere" pass finds every type this listing names (the relations and ryoql sheets added
  the host names and `ObservationName` in the same round, review B1; ryoql renamed `QueryBundle` to `RyoQlQuery`).
- **Byte identity of refusals.** `LintError::Rule` carrying ryoql's `RefusedQuery` in place of the SDK's
  `ValidateError`, and `Provider` carrying execute's `ProviderFault` in place of `ProviderCode`: whether their `Display`
  texts are identical was not compared. The tip reports a memory failure on the rows path as `Io { what: Port::Corpus,
  reason: "memory: .." }` (rows.rs:36, 44); whether to keep that text or use `Port::Memory` is not decided. compared
  with build 139's texts: `Provider`'s four codes map one to one onto execute's `ProviderFault` (`SpanOutsideFile` "a
  span is not within its file", `NodeOutsideTable` "a node is not in its file's table", `NodeOfAnotherFile` "a node is
  of another file", `FileNotVisited` "a cell names a file that is not the one visited",
  `@2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/errors.rs:141-156`), so its Display keeps those texts and
  "language `{provider}` wrote output its file cannot hold: {code}" (:67); `Rule`'s refusal text is validate's shape,
  not byte-identical, which validate decisions 5 and 6 accepted (owner; mechanisms.md, behaviour changes), inside build
  139's "rule `{id}`: {error}" (:37). The memory failure keeps build 139's text, `Io { what: Port::Corpus, reason:
  "memory: .." }` (`@2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/rows.rs:36`, :44): the rebuild moves
  behaviour, it does not reword it.
- **The edge's wording of a refused rule**: that validate's `Refused`/`Uncompilable` cover every case the tip's
  `rule_error` turns into `Rule` (entry.rs:173-204) was not traced; a validate `UnknownKind` has no `RefusedQuery` and
  would stay `Unrunnable`. traced
  (`@2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:173-204`): build 139 answers
  `MissingParameter` for a missing parameter and `Unrunnable` for the executor's `UnknownKind` before asking validate;
  then validate's `Ok` or `Catalog` refusal leaves `Unrunnable { reason }` and every other validate refusal becomes
  `Rule` (:200-203). Build 139's validate never refuses what only the plan refuses, so the edge maps validate's
  `Refused` to `Rule` and keeps `Uncompilable` and `UnknownKind` as `Unrunnable { reason }`, as build 139 answers them;
  lint api.txt's `Rule` line says so now.
- **The middle of `admit`** (entry.rs:477-724: version keys, environments, hosted keys, the retained-store proof) was
  read in outline; how much of it is corpus' and cache's rather than lint's is assigned here by reading, not by tracing
  every call. traced by call: the work order moves `entry.rs:477-725` to lint's `service.rs` as one row
  (checks/coverage.py: one owner); inside it the `Authority`/environment set-up (:479-484) and `admit_version` (:670)
  are corpus' project memo, called from lint (mechanisms.md M35); the whole-call memo key (`memoize`, :529-556) is the
  memo M27 drops; the retained-store keys (`replay::stored::key`, :563-660) are the whole-session store M26 replaces
  with findings only; the rest (root text, the linked language once, host relations and their keys, globs, parameters,
  `LiveAdmission` :696) is lint's.
- **Main's `guards` (10 rows) and `inapplicable_identity` (6 rows)** were counted by name only; their fates are not set.
  Main's `service.rs` (400 lines) was not read. their files are restored, so checks/tests-coverage.py proves them: 5
  tests with 22 case rows, all restated in tests.tsv (tests-coverage.tsv); the core `use_case_test*` files: 27 tests,
  123 rows, restated here, 4 tests and 27 rows in inbound/validate.
- **The cost of decoding answers inside the worker job** (execute decision 5) against the tip's delivery, which renders
  after the epoch in parallel chunks of 128 or more (entry.rs:733-755): not measured.
- **Hosted schemas per request.** Settled by decision 10: one load per distinct host-declaration set, as build 139
  admits per program and host schema (replay/batch.rs:265-273); `hosted_union_by_name` tests it.
- **`on_owner`.** Settled by review B5: the scheduler drops it and the nested-jobs case is a seam test (section 6), not
  an open note. The test itself is not written or run here. mechanisms.md M19 reverted it: the scheduler keeps
  `on_owner` and lint reaches its thread-local session on the owner thread, as build 139 does; the three on_owner tests
  (d2502dca4 `run_from_inside_on_owner_runs_every_job_once_over_{one,two,ten}_workers`) are restated in
  outbound/scheduler/tests.tsv:14-16 as on_owner rows.
- **`query run`'s headings from `Programs::emit`.** That the emitted column names of a loaded rule equal what the tip's
  `schemas::headings` derives from the older lowering, for all 45 frozen answers, was not traced (ryoql decision 1).
- **Needs edges/sdk and edges/cli** (both in this revision): the SDK re-exports `RunRequest`, `RunReport`, `Heading`,
  `Row`, `RowLimit` and passes a corpus factory; the command line prints `RunReport` and reads `RowLimit::DEFAULT`.
- **No `tm check`** was run on a skeleton of the draft: `Vec`, `String` and `usize` in public fields and the tuple-free
  but long generic list of `LintParts` may fail the nominal-type rules.
- **Line counts** are by `wc -l` per file, tests excluded by file name; public-item counts are by the regex in section 2
  and count methods inside impls.

## Reconciled with the other crates

Applied to this crate from the other crates' "Needs other crates" lists; the lines above agree with it.

- `ScreensPort`, its adapter and `factory::screen` go (execute prepares the screens per worker, M14: build 139 keeps
  `Retained` in each shard's `ReaderState` and calls `state.screens.merged(..)` per visit, check_session.rs:843-847,
  :904); lint builds each language's `ScreenLanguage` for `ScanLanguage.screen`, and its M19 session keeps each loaded
  `Programs` with its `ScreenRequirements`, no `Screens` (screen's item 2, lint's item 4; ledger L85).
- `LintPorts` gains `refusal: Arc<dyn RefusalPort>` (`RefusalPort::refusal(RyoQlQuery, &[HostedRelation]) -> Refusal
  { Spanned(RefusedQuery), Unspanned }`, the SDK's item 1): lint asks it for a rule it refuses past `MissingParameter`
  and the kind check (build 139's `rule_error` order) and answers `LintError::Rule { id, error }` for `Spanned`,
  `Unrunnable` for `Unspanned`; section 5s's "the edge calls validate on the text of each `Unrunnable` rule" (and lines
  246, 408, 438-439, 633) is superseded. `spread: E::Spread` (scheduler's item 1) and `profile: E::Profile` (operators'
  item 4) too.
- Lint implements execute's `HostTables` privately (`RequestHosts`, over each request's `HostRelation`s; `bind_tables`,
  hosted.rs:56-134, claimed in moves.tsv) and hands it as `ScanInputs.hosted` and `CrossFileRequest.hosted`; it no
  longer makes or packs host tables in a worker's store (execute's item 1). It decodes answers through
  the `AnswerWords` execute hands beside each `RuleAnswer::Rows` (store decision 9; execute decision 20). `RunReport`'s
  columns come from a worker's `BoundPrograms::emit` node shape (`PreparedProgram::shape`) or plan's
  `JudgedQuery.headings`; `Programs::emit(rule)` answers plan's `PlanEmit` (programs' item 4).
- tests.tsv gains `compact_slots_preserve_report_order_and_duplicates` (from application/project). The edges compose
  `RowsUseCaseImpl::new(RowsPorts { lint, memory })` per `query run` (items 1-3). DECIDED 17.9 (the rows/columns names
  in the report types).

## Fixes applied to this crate

- **Row 13's seam (levers.md L7; execute's listing).** Step 6 calls `scan.share(inputs)` once per call, before
  `LintEnv::Spread`, and each job calls `scan.open(&shared, share, JobRules(..))`. Behaviour is build 139's: each worker
  still binds its programs, prepares its screens and makes its host tables at `open`.
- **The corpus port.** Lint holds the corpus's own `ryo_corpus::outbound::corpus::interface::CorpusPort` behind
  `disk_corpus` and `given_corpus` (5c), as it holds the cache's port behind `kept_run`; there is no lint corpus port,
  adapter or factory.
- **The cross-file request.** Step 7 builds `CrossFileRequest { inputs, rules, files, hosted }` with
  `ProjectInputs { root, repository, root_check, inventory, observe }`; the run is lent no population (ledger L83).

## Profiling (spec.md section 9; PATTERN.md section 9)

Takes the kit: `LintUseCaseImpl::new`, `RowsUseCaseImpl::new` (api.txt). Points: one `<Crate>Point` enum on the listing
with `From<..> for PointName`:

- `lint.lint` (`Lint`)
- `lint.rows` (`Rows`)
- `lint.rows.memory` (`Memory`)
- `lint.lint.admit` (`Admit`)
- `lint.lint.admit_chunk` (`AdmitChunk`)
- `lint.lint.register` (`Register`): exactly the closed route of `register_query` (replay/batch.rs:313-365), its share
  of build 139's `clocks.project` (ledger L86); `lint.lint.load` carries `clocks.prepare`, `lint.lint.decode`
  `clocks.assemble`, `lint.lint.decode_chunk` `delivery_workers_cpu`, `lint.lint.admit_chunk` `admission_workers_cpu`
- `lint.lint.globs` (`Globs`)
- `lint.lint.kept` (`Kept`)
- `lint.lint.load` (`Load`)
- `lint.lint.route` (`Route`)
- `lint.lint.job` (`Job`)
- `lint.lint.read` (`Read`)
- `lint.lint.host_tables` (`HostTables`)
- `lint.lint.cross_file` (`CrossFile`)
- `lint.lint.keep` (`Keep`)
- `lint.lint.decode` (`Decode`)
- `lint.lint.decode_chunk` (`DecodeChunk`)

No point here (one line per place: per cell, per row, per element or per token; measured out of process by crate):

- one path tested against a compiled glob set: none: per-element
- one record's lookup inside step 2: none: per-element
- one host row, and one host cell, written: none: per-row
- one answer row decoded: none: per-row

Swappable parts injected through `new`: path selection (`PathGlobsPort::select`); the cache port; the load port; the
scan, receive and cross-file use cases; a refused rule's validate call; the thread-local session on the owner thread
(M19).

Landing-gate lines (per-step points):

- `lint.lint.read` (per file, the finest of lint's points): +0.2% instructions or less against build 139 on fastapi and
  dagster, with InstrumentsOff.

O8 (decided by the coordinator): build 139's printed run counters this crate keeps (see the work order's OWNS) read
their clock through the kit's RunCounters slot (`run_counters().thread_cpu()`); the product and gate images compose
`InstrumentsOff`, so these clock keys print 0 there and carry readings only in the measuring images (profiling.md 1.7);
this crate names no clock crate (`no-local-timing`).
