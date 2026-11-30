# domain/programs

Evidence sheet for the programs crate: what the code does today on main, on the perf branch (build 139) and on build 133,
and what the drafted interface (api.txt) keeps. spec.md states the crate; this sheet is the evidence behind it.

The current design is section 5r: two concepts, `load/` (once per call, `Load` implemented by `LoadService<E: LoadEnv>`) and
`bind/` (once per worker and language, at execute's `open`, `Bind` implemented by `BindService<E: BindEnv>`, answering
`BoundPrograms`). `Programs` keeps only what build 139 makes at load (each rule's own lowered plan, its cut, its emit).
Rule identity, observations and load-time refusals use plan's types; operators' `PreparedProgram::refused` and
`rule_demands` give the per-rule faults and demands; `ParameterName` is operators' one definition. The calls load needs
from plan and operators are in `adversarial-review.md`.

Revisions: MAIN = f4ae3bd802, TIP = 2a207464c, B133 = f0219b3b3. "X" below is `crates/ryo/crates/executor/src` at TIP.
Every quote is one line, two spaces, `@rev:path:line`; section 11 gives how many were re-checked and how.
Types borrowed from other sheets: `table` (`Shape`, `ColumnNumber`), `symbols` (`FrozenDictionary`), `relations`
(`Relation`, `RelationName`, `HostedRelation`), `operators` (`Prepare`, `PreparedProgram`, `RuleOrdinal`, `PlanNodeId`,
`Demand`, `PlanConstant`, `OperatorFault`), `ryoql` (`Parse`, `QueryModuleCatalog`, `RuleText`, `ObservationName`).
From `plan`: `Lower`, `RuleCut`, and `RuleId`, `RuleRole`, `ContextObservation`, `PlanError`. Lines naming
`ryo_table` types are UNPROVEN: the table spike failed. One language's kind vocabulary is
`ryo_relations::KindVocabulary`, beside `KindVocabularies` (plan sheet 5d: plan, above relations, cannot define the
element of a relations type; review B1 listed it under plan).

## 1. Owns

A request's rules made ready to run, from their text to each worker's bound plan.
(One thing. Parsing is ryoql's, lowering and the file/cross-file cut are plan's, binding steps to kernels is operators',
the dictionary is symbols'. Programs calls each of them once per load and owns the result. Which rules run on a file is
screen's; running them is execute's.)

## 2. On main (f4ae3bd802)

**Where.** Two calls in `execution`, and the prepared program they make in `execution_runtime`:

```text
/// main's `CompileRulesUseCase` trait (interface.rs): main's rule compilation and preparation, quoted as the seam this crate's load replaces
pub trait CompileRulesUseCase {  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/compile_rules/interface.rs:10
/// main's `compile_rules` fn (interface.rs): main's rule compilation and preparation, quoted as the seam this crate's load replaces
fn compile_rules(  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/compile_rules/interface.rs:17
/// main's `CompileRequest` struct (types.rs): main's rule compilation and preparation, quoted as the seam this crate's load replaces
pub struct CompileRequest<'a> {  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/compile_rules/types.rs:5
/// main's `PrepareUseCase` trait (interface.rs): main's rule compilation and preparation, quoted as the seam this crate's load replaces
pub trait PrepareUseCase {  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/prepare/interface.rs:10
/// main's `prepare` fn (interface.rs): main's rule compilation and preparation, quoted as the seam this crate's load replaces
fn prepare(&self, request: PrepareRequest) -> Result<PreparedExecutionProgram, OperatingError>;  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/prepare/interface.rs:16
/// main's `PlanSource` enum (types.rs): main's rule compilation and preparation, quoted as the seam this crate's load replaces
pub enum PlanSource {  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/prepare/types.rs:8
/// main's `PrepareRequest` struct (types.rs): main's rule compilation and preparation, quoted as the seam this crate's load replaces
pub struct PrepareRequest {  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/prepare/types.rs:22
/// main's `PreparedExecutionProgram` struct (types.rs): main's rule compilation and preparation, quoted as the seam this crate's load replaces
pub struct PreparedExecutionProgram {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/prepared_execution/types.rs:23
/// main's `ProgramPreparedExecutionPort` trait (interface.rs): main's rule compilation and preparation, quoted as the seam this crate's load replaces
pub trait ProgramPreparedExecutionPort {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/prepared_execution/interface.rs:22
/// main's `PreparedReporting` trait (interface.rs): main's rule compilation and preparation, quoted as the seam this crate's load replaces
pub trait PreparedReporting {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/prepared_execution/interface.rs:99
```

`compile_rules` compiles each rule through the port it is handed, one plan per rule, and keeps the plans across requests
in a bounded cache keyed by rule id ("a program that lints many projects with the same rules compiles each rule once"):

```text
/// main's `QueryLanguagePort` trait (interface.rs): main's query-language port and plan cache, quoted because they are not carried
pub trait QueryLanguagePort: Send + Sync {  @f4ae3bd802:crates/ryo/crates/execution/src/outbound/query_language/interface.rs:11
/// main's `compile` fn (interface.rs): main's query-language port and plan cache, quoted because they are not carried
fn compile(  @f4ae3bd802:crates/ryo/crates/execution/src/outbound/query_language/interface.rs:30
/// main's `CompiledPlans` struct (service.rs): main's query-language port and plan cache, quoted because they are not carried
pub struct CompiledPlans(pub(super) Arc<Mutex<PlanCache>>);  @f4ae3bd802:crates/ryo/crates/execution/src/application/rule_compilation/service.rs:23
/// main's `CompiledRules` struct (service.rs): main's query-language port and plan cache, quoted because they are not carried
pub struct CompiledRules {  @f4ae3bd802:crates/ryo/crates/execution/src/application/rule_compilation/service.rs:28
```

`prepare` then plans the whole request ONCE through `OperatorsPort::plan` and freezes it behind `Arc`s: one
`PassProgram` per request, shared by every file, with only per-file scratch pooled under a lock:

```text
/// main's `prepare` fn (service.rs): main's prepared program, quoted because operators' `PreparedProgram` and `bind` replace it
pub fn prepare(  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/service.rs:37
/// main's `PassProgram` struct (types.rs): main's prepared program, quoted because operators' `PreparedProgram` and `bind` replace it
pub(crate) struct PassProgram {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/file_pass/types.rs:43
pub(crate) scratch: std::sync::Mutex<Vec<PassScratch>>,  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/file_pass/types.rs:53
/// main's `plan` fn (interface.rs): main's prepared program, quoted because operators' `PreparedProgram` and `bind` replace it
fn plan(&self, program: &LogicalProgram<'_>) -> Result<PhysicalPlan, PortableOperatorFault>;  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/operators/interface.rs:25
/// main's `PreparedProgram` struct (types.rs): main's prepared program, quoted because operators' `PreparedProgram` and `bind` replace it
pub(crate) struct PreparedProgram {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/preparation/types.rs:67
```

The opaque program is held by a `compile_fail` doctest (`/// ```compile_fail,E0603` at `preparation/types.rs:64`).

- **Public items: 49** (compile_rules 12: trait, method, `CompileRequest`, `CompileRulesUseCaseImpl` with `new` and
  `compiling_into`, `RuleCompilationError`, `CompiledPlans`, `CompiledRules` with `plans`, `bindings`, `identify`;
  prepare 7: trait, method, `PrepareRequest`, `PlanSource`, the re-exported `ObservationIdentity`, `PrepareUseCaseImpl`
  with `new`; the prepared program 30: `PreparedExecutionProgram`, `ProgramPreparedExecutionPort` with 14 methods,
  `PreparedReporting` with 2, ten read types, `RuleTotal`), plus the 4 of `QueryLanguagePort` it is handed.
- **Lines without tests:** 2,236 (compile_rules, prepare and rule_compilation 996; runtime `program/preparation` 702;
  `prepared_execution` 474; execution_domain `prepared_request` 64), counted with `git show | wc -l` over the non-test
  files of those directories.
- **Implementors:** `CompileRulesUseCaseImpl`, `PrepareUseCaseImpl` (execution); core wraps both
  (`core/src/application/engine/service.rs:47`, `:87`). `QueryLanguagePort` has one production adapter
  (`execution/src/outbound/query_language/adapters/use_case/adapter.rs:41`) and test fakes.
- **Callers:** the lint use case, once per request:

```text
let compiled = self.compilation.compile_rules(CompileRequest {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/lint/use_case.rs:183
.prepare(PrepareRequest {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/lint/use_case.rs:253
let services = execution.begin(&program, &listing.files, observer.clone());  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/lint/use_case.rs:263
```

  Production files naming the items, by crate (`git grep -l`, tests and fixtures excluded): core 14, execution 8,
  execution_runtime 5, sdk 2 (`lint/composition.rs:333`, `lint/entry.rs:8`).

- **Proof:** 13 `#[test]` (compile_rules 2 over 4 case rows; prepare 2; rule_compilation 2 over 10 case rows plus
  `observing` 1; core engine 1 over 1 row; runtime preparation 2; `tests/boundary_contract/compiled_rules` 3) and two
  acceptance features of two scenarios each (`compile_rules`: "Distinct rules compile", "A repeated rule id is
  refused"; `prepare`: "An empty request is prepared", "A binding without its rule is refused").
- **Tastemaker:** `idiomatic.arch/entry-traits-witnessed` names both interfaces and the prepared-program ports
  (`crates/ryo/tastemaker.toml:76` on main); `idiomatic.arch/library-surface` keeps the engine crates private (`:16-17`).

## 3. On the perf branch (2a207464c)

**There is no crate and no contract.** The concept is spread over five places in the proof of concept and the SDK,
each a pub item of `ryo_executor` (whose `lib.rs` makes every module `pub`).

1. **The lowering, called from the executor** (`X/lower.rs`, 249 lines): parse with the factory (ryoql's sheet), then
   lower the batch once with plan's `lowered`, then cut it again into one renumbered `FinishPlan` per query:

```text
/// build 139's `query_batch` fn (lower.rs): build 139's catalog lowering, quoted because load groups packs the same way (M9)
pub fn query_batch(  @2a207464c:crates/ryo/crates/executor/src/lower.rs:120
let mut plan = lowered(&programs, PlanningStage::Expanded);  @2a207464c:crates/ryo/crates/executor/src/lower.rs:141
let mut shared = SharedSteps::default();  @2a207464c:crates/ryo/crates/executor/src/lower.rs:194
let typed = Arc::new(FinishPlan { steps: shared.finish(), rules: vec![planned], unplanned: Vec::new() });  @2a207464c:crates/ryo/crates/executor/src/lower.rs:202
Ok((super::finish::from_typed(typed.clone()), typed))  @2a207464c:crates/ryo/crates/executor/src/lower.rs:203
/// build 139's `SharedPlanData` struct (lower.rs): build 139's catalog lowering, quoted because load groups packs the same way (M9)
pub struct SharedPlanData {  @2a207464c:crates/ryo/crates/executor/src/lower.rs:76
/// build 139's `finish_plan` fn (lower.rs): build 139's catalog lowering, quoted because load groups packs the same way (M9)
pub fn finish_plan(pack: &ReadPack, keep_for_first: bool, separator: Option<&str>, emit: Option<&str>, literals: Option<&mut SharedPlanData>) -> Result<super::finish::Plan, Refusal> {  @2a207464c:crates/ryo/crates/executor/src/lower.rs:207
```

   A rule that observes others is lowered alone, re-parsing every producer's text into its own pack:

```text
/// build 139's `query_parts` fn (lower.rs): build 139's per-rule lowering with observations, quoted because load keeps it (M11)
pub fn query_parts(rule: &str, text: &str, mut context: RuleContext, keep: bool, separator: Option<&str>, modules: ParsedModules, observations: &[Observation], literals: &mut SharedPlanData) -> Result<(super::finish::Plan, ReadPack), Refusal> {  @2a207464c:crates/ryo/crates/executor/src/lower.rs:90
texts.rules.push((alias.clone(), Some(source.text.to_string())));  @2a207464c:crates/ryo/crates/executor/src/lower.rs:101
/// build 139's `Producer` struct (lower.rs): build 139's per-rule lowering with observations, quoted because load keeps it (M11)
pub struct Producer {  @2a207464c:crates/ryo/crates/executor/src/lower.rs:62
/// build 139's `Observation` struct (lower.rs): build 139's per-rule lowering with observations, quoted because load keeps it (M11)
pub struct Observation {  @2a207464c:crates/ryo/crates/executor/src/lower.rs:69
```

2. **Binding from the typed plan** (`X/finish/plan_load.rs`): `from_typed` builds the executor's own plan, whose
   per-node data is filled lazily under `OnceLock`s:

```text
/// build 139's `from_typed` fn (plan_load.rs): build 139's plan load, replaced by plan's `logical` and operators' `prepare` inside `bind`
pub fn from_typed(plan: Arc<FinishPlan>) -> Plan {  @2a207464c:crates/ryo/crates/executor/src/finish/plan_load.rs:51
pub args: std::sync::OnceLock<Args>,  @2a207464c:crates/ryo/crates/executor/src/finish.rs:486
pub frames: std::sync::OnceLock<Vec<frame::Frame>>,  @2a207464c:crates/ryo/crates/executor/src/finish.rs:491
pub emits: Vec<(String, usize, String, Vec<String>)>,  @2a207464c:crates/ryo/crates/executor/src/finish.rs:494
```

3. **The prepared program and the session's schedule** (`X/check_session.rs`): one `Program` per (query, parameters),
   cached for the session, with two caches filled on first use behind a lock:

```text
/// build 139's `Program` struct (check_session.rs): build 139's per-rule program, quoted because its work moves into load
pub struct Program {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:56
pub requirements: std::sync::Mutex<Vec<(Option<usize>, std::sync::Arc<Requirements>)>>,  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:65
pub unknown_kind: std::sync::OnceLock<Option<refusal::Refusal>>,  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:67
/// build 139's `prepare` fn (check_session.rs): build 139's per-rule program, quoted because its work moves into load
pub fn prepare(  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:88
/// build 139's `assemble` fn (check_session.rs): build 139's per-rule program, quoted because its work moves into load
pub fn assemble(  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:102
/// build 139's `refuse_unknown_kind` fn (check_session.rs): build 139's per-rule program, quoted because its work moves into load
pub fn refuse_unknown_kind(&self, languages: impl FnOnce() -> Vec<(String, Vec<String>)>) -> Option<refusal::Refusal> {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:130
pub programs: Vec<crate::check_session::refusal::Planned>,  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:256
pub prepared: HashMap<(Query, Parameters), usize>,  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:257
/// build 139's `prepare_many` fn (check_session.rs): build 139's per-rule program, quoted because its work moves into load
pub fn prepare_many(&mut self, items: Vec<(Query, Parameters)>) {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:313
if !query.observations.is_empty() || self.prepared.contains_key(&(query.clone(), parameters.clone())) {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:317
if group.len() < 2 { continue; }  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:327
/// build 139's `Planned` type (refusal.rs): build 139's per-rule program, quoted because its work moves into load
pub type Planned = Result<crate::check_session::Program, Refusal>;  @2a207464c:crates/ryo/crates/executor/src/check_session/refusal.rs:73
```

   and, per worker and per reader visit, every needed program is bound again against the reader and the worker's own
   dictionary, then all of them are re-merged into one plan for the visit:

```text
/// build 139's `bind` fn (check_session.rs): build 139's per-worker binding, quoted because it moves into `bind` (M8)
pub fn bind<'p, L: FileSource>(  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:601
/// build 139's `Bound` struct (check_session.rs): build 139's per-worker binding, quoted because it moves into `bind` (M8)
pub struct Bound<'p> {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:579
let schema = parser.and_then(|p| p.declarations().iter().find(|s| s.name == name))  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:620
if parser.is_some_and(|p| !p.expands(rel)) {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:647
(node,alts.iter().map(|(col,w)|(*col,u64::from(run.sym(w)))).collect())  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:668
let mut merged = shared::ReaderPlan::default();  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:951
let mut b = bind(&mut registry, program, parser, &mut run, tables,  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:979
let (plan, supplied) = merged.finish();  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:989
/// build 139's `ReaderPlan` struct (shared.rs): build 139's per-worker binding, quoted because it moves into `bind` (M8)
pub struct ReaderPlan {  @2a207464c:crates/ryo/crates/executor/src/check_session/shared.rs:10
```

   `visit` is called once per file worker, each with the shared `programs` slice:

```text
let (results, children) = jobs::run(&shards, |shard| {  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:193
```

4. **Admission** (`X/check_session/replay/batch.rs`): per (program, host schema), the first time it is admitted, a
   throwaway run types the program and computes the file/cross-file cut:

```text
/// build 139's `Admission` struct (batch.rs): build 139's admission, quoted because load moves it as it is (M48)
pub struct Admission {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:88
/// build 139's `prepare` fn (batch.rs): build 139's admission, quoted because load moves it as it is (M48)
pub fn prepare(id: usize, program: &Program, hosted: &[Hosted], catalog: &session::named::Catalog, patterns: &finish::Patterns) -> Result<Self, crate::check_session::refusal::Refusal> {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:149
let local = finish::partition::file_steps(&mut exec, &mut run, |name| {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:173
Some(Arc::new(finish::partition::partition(&mut exec, &mut run, local)?))  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:203
/// build 139's `prepare_rules` fn (batch.rs): build 139's admission, quoted because load moves it as it is (M48)
pub fn prepare_rules(&mut self, items: Vec<(Query, Parameters)>) {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:220
/// build 139's `register_query` fn (batch.rs): build 139's admission, quoted because load moves it as it is (M48)
pub fn register_query<L: session::source::Source>(  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:239
```

5. **The SDK's admission** (`sdk/src/resources/linter/lint/session/entry.rs`), which reshapes each request and then
   asks the executor to prepare, per rule, again (bead ryo-fmx3.1.13.19):

```text
/// build 139's `admit` fn (entry.rs): the SDK's admission, quoted because lint calls load once per call
fn admit(&mut self, req: sdk::LintRequest, linked: &sdk::Languages, unbounded: bool) -> Result<RoundRequest, sdk::LintError> {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:477
self.batch.prepare_rules(items);  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:605
let program = self.batch.prepared_rule(query.clone(), &parameters);  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:677
```

- **Public items: 42** by this list (my boundary; see 5g): lower.rs 8, plan_load.rs 3 (`IndexedSteps`, `StepInputs`,
  `from_typed`; the rest of the file is operators'), `Program` and its 4 methods, `Requirements`, `Parameters`,
  `Schedule::{prepare_many, prepare, finish_preparation}`, `Bound`, `bind`, `Bindings`, `FactMask`,
  `requested_facts`, query.rs 4, shared.rs 6, `kinds::unknown`, `Planned`, `Admission` and its `prepare`,
  `Batch::{prepare_rules, prepared_rule}`. Plus their public fields (13 in lower.rs, 8 in query.rs, 8 in `Program`).
- **Lines without tests:** about 1,020 in the ranges named above (lower.rs 249; `check_session.rs` 56-143, 247-358,
  549-705; `batch.rs` 81-238; query.rs 98; shared.rs 84; kinds.rs 32; `plan_load.rs` 51-94). By range, not by file.
- **Callers:** 23 production files of the executor and 2 of the SDK (`lint/session.rs`, `lint/session/entry.rs`) name
  these items (`git grep -l`); the Tastemaker benchmark capture reaches them through
  `ryo_executor::check_session::replay` (section 8).
- **Proof:** 5 `#[test]` touch it: `check_session/kinds_test.rs` (`a_parameter_nothing_is_bound_to_is_refused_by_name`,
  `a_word_for_a_kind_no_language_has_is_refused_with_the_languages_looked_in`, `a_word_that_names_a_kind_is_not_refused`,
  `a_pattern_is_checked_against_the_kinds_and_not_as_a_kind`, `a_query_that_writes_no_kind_asks_no_language`), all
  through `query_batch`. No test of `Program`, `bind`, `Admission::prepare`, `ReaderPlan` or `from_typed`. No feature.
- **Tastemaker:** none names the concept; the executor has `crate-executor` (`crates/ryo/tastemaker.toml:105`) and a
  sibling allowlist (`:31`).

## 4. What changed between them

- **Removed:** main's `CompileRulesUseCase`, `PrepareUseCase`, `QueryLanguagePort` and the whole prepared program, at
  `861c7de10e` ("the old executor goes: the execution use case, prepare, file_dag, ...") and `fd6122c42a`
  ("... the compile use case, compile_rules, rule_compilation and the query-language port are deleted").
  The 13 tests and 4 scenarios went with them. Build 133's `LoadUseCase` went with the engine crate at `04f8f4ec1b`
  ("the engine crate, plan_codec and the vec lower/stage tool are deleted").
- **Added on the tip:** the executor's own preparation, in steps: `24665d03e4` ("Bind executor steps directly
  from the shared typed plan": perf row 25), `28017029a9` ("Lower the queries of a request that share a module
  catalog together, once, and give each its step subset": row 8), `786a8a6ca2` ("the admission comes from the
  executor's own lowering: typed refusals, one compile per query"), `04f8f4ec1b` (the lowering moved
  into query_language: row 1).
- **Changed in kind:** main froze ONE program per request and shared it with every file (`Arc<PreparedProgram>`,
  `Arc<PassProgram>`, planned once through `OperatorsPort::plan`). The tip shares the `Program` list across worker
  threads but re-does the expensive half per worker and per reader: `bind` against the worker's `Run` (interning into a
  per-worker, `Rc`-based dictionary), `Exec::new`, and the `ReaderPlan` re-merge (section 3, item 3). That is the
  measured cost of ten workers: preparation 1.637 s against 0.351 s (perf row 13; `review-performance.md` B5).
- **Changed in kind, start-up:** Python start-up 296 ms, all inside the SDK's admit (`trial-1/summary.txt`, quiet
  run): lowering the 412 rules in one batch 95-98 ms; one rule (RUF100) lowered alone 64 ms because it observes the 410
  others and `query_parts` re-parses their texts; per-rule typing in `Admission::prepare`/`file_steps` 103 ms;
  partition 21 ms (fixed to 0.6 ms by `ceb2047110`, row 1); empty epoch 19 ms.
- **Lost that should not have been:** (1) main's frozen per-request program shared by every file, which the tip has
  only for the lowered `FinishPlan`, not for the bound plan; (2) main's 13 tests and 4 scenarios and build 133's load
  feature (12 scenarios, among them "a sub-plan two rules share is lowered once" and "load accepts the rules it can
  lower and names each one it refuses"); (3) one contract for the concept: the tip's is five places and 42 pub items.

## 5. The drafted public interface        (explains every line of api.txt that is changed or new)

`api.txt` beside this sheet: **33 public items** (1 trait, 1 method, 10 inherent functions, 18 structs, 3 enums) plus 10
variants and 5 impl lines. Appendix A 3.7's claim, checked:

- `LoadUseCase::load(rules: SelectedRules<'_>, given: LoadGiven<'_>, kinds: &KindVocabulary) -> Result<..>` assumed
  rules arrive as compiled plans (`SelectedRule { plan: &Plan, .. }` at B133). Wrong for the tip: nothing compiles
  before load any more; load must take texts and call parse and lower itself. Corrected: `LoadRequest` of texts.
- `kinds: &KindVocabulary` is ONE language at B133 (quoted below). The tip binds per reader, i.e. per language.
  Corrected: every linked language in the request (`LinkedLanguage`), decision 2.

```text
/// build 133's `LoadUseCase` trait (interface.rs): build 133's load trait, restored as `Load`
pub trait LoadUseCase: Send + Sync {  @f0219b3b3:crates/ryo/crates/engine/src/inbound/use_cases/load/interface.rs:23
kinds: &KindVocabulary,  @f0219b3b3:crates/ryo/crates/engine/src/inbound/use_cases/load/interface.rs:33
```

- `Programs::reads(&self) -> &FactDemand` (plan-wide) would duplicate operators' `PreparedProgram::demands()` and cannot
  say what ONE file needs. Corrected: `reads(rule, language)`, per rule, so execute ORs the reads of the rules screen
  lets through (the tip's per-file `fact_mask` OR).
- `columns(&self) -> &[RuleColumns]` would duplicate operators' `PreparedProgram::shape(node)`. Corrected: `emit(rule)`
  gives the node; its shape is operators'.
- `file_local(rule) -> bool`: kept as plan's `RuleCut` (`Whole` or `Split(Cut)`) behind `cut(rule)`, since the cut is
  plan's (Appendix A 3.6).

### 5a. The call

The interface is section 5r's: `Load` (`LoadService<E: LoadEnv>`) and `Bind` (`BindService<E: BindEnv>`).

B133's trait and its answer, quoted:

```text
/// build 133's `load` fn (interface.rs): build 133's load answer, restored in part
fn load(  @f0219b3b3:crates/ryo/crates/engine/src/inbound/use_cases/load/interface.rs:30
/// build 133's `LoadSource` enum (types.rs): build 133's load answer, restored in part
pub enum LoadSource<'a> {  @f0219b3b3:crates/ryo/crates/engine/src/inbound/use_cases/load/types.rs:24
Pack(PackBytes<'a>, PackDigest),  @f0219b3b3:crates/ryo/crates/engine/src/inbound/use_cases/load/types.rs:29
/// build 133's `LoadedRules` struct (types.rs): build 133's load answer, restored in part
pub struct LoadedRules {  @f0219b3b3:crates/ryo/crates/engine/src/inbound/use_cases/load/types.rs:47
/// build 133's `RefusedRule` struct (types.rs): build 133's load answer, restored in part
pub struct RefusedRule {  @f0219b3b3:crates/ryo/crates/engine/src/domain/lowering/types.rs:150
/// build 133's `LoadRefusal` enum (types.rs): build 133's load answer, restored in part
pub enum LoadRefusal {  @f0219b3b3:crates/ryo/crates/engine/src/domain/lowering/types.rs:168
/// build 133's `LoadError` enum (errors.rs): build 133's load answer, restored in part
pub enum LoadError {  @f0219b3b3:crates/ryo/crates/engine/src/inbound/use_cases/load/errors.rs:30
/// build 133's `Programs` struct (types.rs): build 133's load answer, restored in part
pub struct Programs(pub(crate) ProgramsEngine);  @f0219b3b3:crates/ryo/crates/engine/src/domain/programs/types.rs:27
pub(crate) words: BaseWords,  @f0219b3b3:crates/ryo/crates/engine/src/domain/programs/types.rs:41
```

What load and bind do, in order, is section 5r's.

- **Infallible.** Every failure is one rule's (`refused`) or one rule's on one language (`reads` answers `Err`). B133's
  whole-load errors were the pack's three (the pack is gone: "we aren't shipping rule packs, w'er enot precompliing")
  and `Vocabulary` (a language's fixed names), which the tip checks where the language is linked (`CheckedNames` in
  the language's `base_words`; symbols sheet section 3), so it is not load's.
- **Generic, not `dyn`.** Load is crossed once per call, so `dyn` would cost nothing measurable; generics are used
  anyway so the three handed interfaces are the edge's choice fixed at compile time, as the owner's rule asks.

### 5b. What a caller hands in
`LoadRequest { packs, hosted, languages }`.
- `PackSource { modules, rules }`: one module catalog and its rules. The tip groups by `Query.modules` and lowers a
  group together only if it has two or more rules and no observations (`check_session.rs:317`, `:327`); load forms
  packs the same way (M9). Rule ordinals (`ryo_operators::RuleOrdinal`) run across packs in order.
- `RuleSource { rule, role, text, parameters, observes }`. The tip's `Query` (quoted below) also carries `digest` (the cache's
  key, perf row 10: computed once per rule text, by the cache), `accepted_only` (applicability) and `every_row` (rows
  mode): both decide how execute treats a rule's rows on a file, neither changes the program, so they go to execute's
  request and do not split one program into two.
- `Parameter { name, value }`: an entry of the tip's `Parameters` (quoted below), the value operators' `PlanConstant`.
```text
/// build 139's `Query` struct (query.rs): one rule as a request names it, which becomes `RuleSource`
pub struct Query {  @2a207464c:crates/ryo/crates/executor/src/check_session/query.rs:40
/// build 139's `Parameters` type (check_session.rs): a rule's parameter values, which become `Parameter` entries
pub type Parameters =  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:43
```
- `observes: &[ryo_plan::ContextObservation]`: the producer is a rule of the same load; its text is carried and
  parsed again with the observing rule (M11), as the SDK does today: it copies the producer's text in
  (`text: Arc::from(source.query.as_ref()),  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/sdk_request.rs:44`,
  having required the producer to be a rule of the same request: `.get(id)  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/sdk_request.rs:26`),
  and `query_parts` parses and lowers it again (64 ms of start-up, decision 4).
- `hosted: &[HostedRelation]`: declarations only; `HostedNumber` n is `hosted[n]`. A host relation's rows reach a kernel per file through operators'
  `PlanInputs::hosted(HostedNumber)`, so one load serves requests with different rows (the tip keys `Admission` by host
  schema, `batch.rs:265-273`, and aliases every host table into the reader plan per visit, `shared.rs:17-33`).
- `LinkedLanguage { vocabulary, supplies, declares }`: what the tip's `bind` asks the reader on every visit
  (`declarations`, `expands`, `available`, `numbered_projections`, `kinds`), stated once. `Supply` has four answers
  (`Filled`, `Embedded`, `Tree`, `Unavailable`), the last kept because an optional relation a language does not
  advertise is an unknown, never an absence (`check_session.rs:662-663`).

### 5c. What a load answers
`LoadedRules { programs, refused }` is B133's minus `matched` (statistics: no caller at main or the tip).
`RuleRefusal` is the load-time half of the tip's refusal, with its sentences kept byte for byte:
```text
/// build 139's `Refusal` enum (refusal.rs): its load-time half becomes `RuleRefusal`, sentences byte for byte
pub enum Refusal {  @2a207464c:crates/ryo/crates/executor/src/check_session/refusal.rs:7
Self::MissingParameter { name } => write!(f, "unplanned query no caller gives {name}"),  @2a207464c:crates/ryo/crates/executor/src/check_session/refusal.rs:41
Self::UnknownKind { word, languages } => write!(f, "kind `{word}` names no kind of {languages}"),  @2a207464c:crates/ryo/crates/executor/src/check_session/refusal.rs:42
Self::UnknownRelation { name } => write!(f, "no reader declares file relation {name}"),  @2a207464c:crates/ryo/crates/executor/src/check_session/refusal.rs:43
None => format!("unplanned query {reason}").into(),  @2a207464c:crates/ryo/crates/executor/src/lower.rs:179
return Err(Refusal::Other(if unwritten.contains(alias.as_str()) { "missing query emit".into() } else { "unplanned query".to_owned() }));  @2a207464c:crates/ryo/crates/executor/src/lower.rs:183
```
`RuleRefusal` is `Plan(ryo_plan::PlanError)`, `Operator(OperatorFault)`, `UnknownRelation { name }`,
`ProjectFacts { name }`, `NoEngineSchema` and `Module(UnreadFragment)`. The first
draft's `MissingParameter`, `NoEmit`, `UnknownKind`, `Unplanned` and `Unread` restated plan's `PlanError` (`Unplanned(
PlanLoweringError::NotGiven)`, `MissingEmit`, `UnknownKind`, `Unplanned`, `Unplanned(PlanLoweringError::Unread)`) with
`Box<str>` fields: two definitions of one refusal, and two places holding the byte-identical sentences. `Display` for
`Plan` writes plan's text. A syntax error (`RuleProgram::Unread`) surfaces as `unplanned query <reason>` through plan's
`Unread`; its sentence must stay that (section 11). `Operator(OperatorFault)` is B133's `Unlowerable` as operators'
fault. `Provider` stays with execute (a per-file fault); `Other(String)` goes (every load-time sentence is typed).

### 5d. The prepared set

`Programs` and `BoundPrograms` are section 5r's. Each read is an index into a flat array, borrowed, no allocation.

```text
/// build 133's `EnginePort` trait (interface.rs): build 133's engine port, quoted because its reads become `Programs` and `BoundPrograms` reads
pub trait EnginePort: Send + Sync + std::fmt::Debug {  @f0219b3b3:crates/ryo/crates/execution_runtime/src/outbound/engine/interface.rs:33
/// build 133's `accepted` fn (interface.rs): build 133's engine port, quoted because its reads become `Programs` and `BoundPrograms` reads
fn accepted(&self, programs: &Programs) -> Vec<SelectedRuleOrdinal>;  @f0219b3b3:crates/ryo/crates/execution_runtime/src/outbound/engine/interface.rs:47
/// build 133's `columns` fn (interface.rs): build 133's engine port, quoted because its reads become `Programs` and `BoundPrograms` reads
fn columns(&self, programs: &Programs) -> Vec<RuleColumns>;  @f0219b3b3:crates/ryo/crates/execution_runtime/src/outbound/engine/interface.rs:50
```

- `accepted` is B133's `EnginePort::accepted` (above), as a borrowed read on the set. (This `EnginePort` is build
  133's execution_runtime port; the benchmark crate's `EnginePort`, ledger rows 27 and 187, is a different trait and
  belongs to the benchmarks sheet: review sections C and D.)
- `emit` replaces `EnginePort::columns` (above) and one entry of the tip's `emits` tuple (`finish.rs:494`, above), whose subject and keys are column NAMES as text, looked up per emit.
- `plan`: ONE `PreparedProgram` for the load. The tip lowers the batch as one plan, splits it into per-query subsets
  (`lower.rs:194-203`) and re-merges the bound subsets per visit (`check_session.rs:951-989`). The draft never splits:
  equal steps are one node for every rule (rows 8, 20), and execute's pull-based `run` makes only what the file's
  enabled emits read, so a rule screen skips costs nothing.
- `reads`: the per-rule, per-language half of the tip's `Bound` (`facts`, `fact_mask`, `named`, `projects_words`,
  `reads_fields`), made at load. The file-and-request half (host tables, layout, slots, worker-bound filter words)
  stays with execute. `RuleReads { filled: [FilledRead { relation, demand }], declared, tree: [TreeNeed], hosted }`:
  "what is needed is passed down (which columns, which keys, or only is there a row), decided when rules are loaded".
  `hosted` (added in the review round) lists the host relations the rule reads, its producers' folded in: a rule with
  none is request-invariant. That is the one question main's `ProducerPartitions` (ledger row 72, review D) answered
  that `reads` could not: parameters are fixed by the load, relations are the file's, observations come from
  producers of the same load, so only host rows vary between requests of one load.
- `reads` covers a file no language claims: the tip binds every program with `parser: Option<&L>` and a file no
  language claims still runs the rules over filesystem relations. The two cases are two calls: `reads(rule, language)` for a claimed file, and
  `reads_unclaimed(rule)` for the tip's `parser: None`, where a declared relation refuses the rule (`UnknownRelation`,
  `:620`), nothing is expanded (`:647`, `:659`) and filesystem and host relations are still read. Execute's
  `FileLanguage { Claimed(n), Unclaimed }` picks the call; both answers are made at load.

```text
parser: Option<&L>,  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:604
executable: program.base_steps.iter().any(|(_, rel)| *rel == Some(l::Relation::FilesystemExecutable)),  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:683
let renders = typed.steps.iter().any(|step| matches!(step, FinishStep::RenderSyntax(_) | FinishStep::FitsRendered(_)));  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:114
demand.native |= !b.named.is_empty() || programs[program_of[binding]].as_ref().is_ok_and(|p| p.renders);  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1036
```

  What execute ORs per file today and the first draft left without a home: `executable` and `lines` are
  `filled` entries (`FilesystemExecutable`, `FilesystemLineCount` are relations); `renders` is `TreeNeed::Render`.
  Execute folds `filled` into a scratch indexed by relation number, memoised per enabled-rule set as the tip memoises
  its `[u64; 2]` mask (`check_session.rs:1048`), so the per-file cost stays one pass over the enabled rules.

- `crossings(rule)`: the program half of the tip's per-worker `bind` that the first draft sent to execute,
  and execute's sheet sends back here (`visit`'s set-up "goes to domain/programs"): the cut's filter words interned
  per worker (`run.sym(w)`, `check_session.rs:668`), the projections bound over a fresh `Exec` and `Registry::identify`
  per worker per visit. `BoundCrossing { output, keys }`: `keys` are `CrossingKey`s with the text interned into the
  load's dictionary (`BoundKey { column, word: TextId }`), `output` the `CrossingOutput` equal crossings share. Left
  per worker, they are row 13's measured cost under another crate's name.

```text
let outputs = registry.identify(&projections, cut);  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:676
```

- `emit` answers `BoundEmit` (review B3: plan's `RuleEmit` is the plan's written-or-not emit; this is the bound node
  and its subject and key columns, a different concept, so a different name).
- `symbols`: the frozen dictionary of the load (symbols sheet decision 2, option B). Constants in `plan()` are
  `TextId`s below its count (the run's text number, review B2), valid in every worker's layer.

### 5e. What leaves the concept, and where to

`accepted_only`/`every_row` and `Bindings`/the file half of `Bound` to execute; `Program.requirements` and
`reader_declaration` to screen (screen prepares once per language from `Programs`: row 49); the rule digest and
`CompiledRules::identify` and `PreparedReporting::replay_closure` to cache; `PreparedReporting::metadata` to lint; main's
`CompiledPlans` cross-request cache: not carried (decision 1). All listed by item in api.txt `# NO LONGER PUBLIC`.

### 5g. Counts

| Side | Public items in the concept | After the draft |
|---|---|---|
| main | 49 (+4 in `QueryLanguagePort`) | none carried as it is; 2 calls become 1 |
| tip | 42 (my boundary, listed in 3 and in api.txt) | all stop being public |
| B133 | `LoadUseCase` and 9 types used here (quoted in 5a, 5d) | trait and `LoadedRules`, `RefusedRule`, `Programs` carried, changed |
| review | **46** (+19 variants, +7 impl lines): the bind concept (`Bind`, `bind`, `BindRequest`, `BindLanguage`, `BoundPrograms` and its 5 reads, `BindService`, `new`, `BindEnv` and 2 types), `LoadEnv` and its 3 types, 2 refusal variants; six `Programs` reads and `LanguageNumber` gone (section 5r) | |
| draft | **33** (+10 variants, +5 impl lines) | |

### 5h. Domain pattern

`PATTERN.md` and `domain-interfaces.md` section 8 applied; tm-violations rows V20, V45, V81 resolved. No type is added or
dropped and no signature changes shape; every change is a name or a place:

- **`LoadUseCase` -> `Load`** (`load/interface.rs`, V20). A domain crate names no `*UseCase` (import-directions); a concept's
  interface is the UpperCamelCase of its directory with no kind suffix (kind-suffix 0.2.0, kind `concept`). `load` keeps
  its signature. Why this shape: crossed once per lint call (callers: inbound/lint, the SDK); a fixture is the real
  `LoadService` over one rule's text (pure, milliseconds) or a three-line wrapper refusing a named rule; a second backend
  is a load that hands back the previous call's `Programs` when the texts and linked languages are unchanged (warm
  re-lint); no `Option` (a refusal is a `RefusedRule`, a missing source `InputSource::Absent`).
- **`LoadUseCaseImpl` -> `LoadService<E: LoadEnv>`** (`load/service.rs`, V45), `new(E::Parse, E::Lower,
  E::Instruments)`; `BindService<E: BindEnv>` (`bind/service.rs`), `new(E::Lower, E::Prepare, E::Instruments)`. The
  collaborators are other crates' domain interfaces (ryoql's `Parse`, plan's `Lower`, operators' `Prepare`), held through
  one environment each (form B; concept 0.2.0 `service-shape`). `Prepare` is `Sync` only, so `BindEnv::Prepare` is
  bound `Send` as well (adversarial-review.md N1). No `dyn` (`static-domain-interfaces`).
- **`Programs` is a value** (`load/programs/value.rs`, V81): one struct with private fields and its three reads as
  inherent methods (`cut`, `emit`, `symbols`), `Clone` (shares) and `Debug`. It is an aggregate: built only by
  `LoadService::load` through a `pub(crate)` construction in the same file, never by a caller (the `compile_fail` doctest
  of section 6). Not an interface: a second implementation would be a cached or shipped prepared set, which the owner
  rejected ("we aren't precompiling"); every caller's test gets the real one from `Load`. `BoundPrograms`
  (`bind/bound_programs/value.rs`) is the same kind of value, built only by `BindService::bind`.
- **Every other type in `load/types.rs`**: the request (`LoadRequest`, `PackSource`, `RuleSource`, `Parameter`,
  `LinkedLanguage`, `RelationSupply`, `Supply`, `DeclaredRelation`) and the answer (`LoadedRules`, `RefusedRule`,
  `RuleRefusal` with its `Display` and `Error` impls); in `bind/types.rs` `RuleReads`, `FilledRead`, `TreeNeed`,
  `InputSource`, `BoundEmit`, `BoundCrossing`, `BoundKey`, `CrossingOutput`: plain data, public fields, no inherent impl. `RuleRefusal`
  stays in `types.rs`, not `errors.rs`: it is a rule's refusal carried in the answer, not the concept's failure (`load`
  has none, so the concept has no `errors.rs`).
- **The root** (`src/lib.rs`) is `mod load; mod bind;` and the flat `pub use` of api.txt's root block, so every
  caller's `ryo_programs::Programs`, `ryo_programs::LoadRequest` and the rest keep resolving.
- **Enforced by** the `domain-programs` entry (spec `idiomatic.arch/domain@0.1.0`, `contracts = []`, `item-trait = []`),
  which replaces the planned nu-hex entry; no collection, no contract concept, no constant (no `const fn` caller).

### 5s. System review

- `Programs::input(RelationInput, LanguageNumber) -> InputSource` with `Filled(Relation)`, `Named(RelationName)`,
  `Project(RelationName)`, `Hosted(HostedNumber)`, `Absent`: resolved at load, per linked language, from plan's
  `Plan.relations[n]` (plan now promises the numbering). Execute's private `PlanInputs` answers `facts`/`fill` from
  it (execute B5).
- Faults per rule and demands per rule (V4, V5) read operators' new `PreparedProgram::refused` and `rule_demands`.
- `ParameterName` is `ryo_operators::ParameterName` (one definition); `Parameter.name` names it.

### 5t. Tastemaker

No bare primitive, `Option` or `Arc` is left in a public line.

- `LinkedLanguage.supplies: Vec<RelationSupply>` with `RelationSupply { relation, supply }` in place of `Vec<(Relation, Supply)>` (V6).
- Rows V20 (root re-export of `LoadUseCase`), V45 (`LoadUseCaseImpl<P, L, O>`) and V81 (`Programs`' inherent calls) of tm-violations.md: resolved by the domain pattern (5h): `Load`, `LoadService<P, L, O>`, `Programs` a value.

**Files.** The concept tree (`PATTERN.md`; files named only by primitive; spec `idiomatic.arch/domain@0.1.0`):

```text
crates/domain/idiomatic-sh-ryo-programs/src/
├── lib.rs                        # mod load; mod bind; the flat pub use of the 27 listed items
├── load.rs                       pub mod interface; pub mod service; pub mod types; pub mod programs; #[cfg(test)] mod service_test;
├── load/                         # the `load` folder
│   ├── interface.rs              # pub trait Load: Send + Sync { fn load(&self, LoadRequest<'_>) -> LoadedRules; }
│   ├── service.rs                # pub struct LoadService<E>; pub trait LoadEnv { Parse, Lower, Instruments }; new; impl Load for it
│   ├── service_test.rs           # the restated and missing load rows of section 6, the restated scenarios among them
│   ├── types.rs                  # LoadRequest, PackSource, RuleSource, Parameter, LinkedLanguage, RelationSupply, Supply,
│   │                             DeclaredRelation, LoadedRules, RefusedRule, RuleRefusal
│   ├── programs.rs               pub mod value; #[cfg(test)] mod value_test;
│   └── programs/                 # the `programs` folder
│       ├── value.rs              # pub struct Programs (private fields): accepted, cut, emit, symbols; Clone (shares), Debug;
│       │                         pub(crate) construction for load
│       └── value_test.rs         # Send + Sync assertion; Clone shares; nothing changes after load
├── bind.rs                       pub mod interface; pub mod service; pub mod types; pub mod bound_programs; #[cfg(test)] mod service_test;
└── bind/                         # the `bind` folder
    ├── interface.rs              # pub trait Bind: Send + Sync { fn bind(&self, &Programs, BindRequest<'_>, &mut impl Intern) -> BoundPrograms; }
    ├── service.rs                # pub struct BindService<E>; pub trait BindEnv { Lower, Prepare, Instruments }; new; impl Bind for it; the
    │                             private binding of one rule and the reader-plan merge (the tip's bind, ReaderPlan)
    ├── service_test.rs           # the binding rows of section 6
    ├── types.rs                  # BindRequest, BindLanguage, RuleReads, FilledRead, TreeNeed, InputSource, BoundEmit,
    │                             BoundCrossing, BoundKey, CrossingOutput
    ├── bound_programs.rs         pub mod value; #[cfg(test)] mod value_test;
    └── bound_programs/           # the `bound_programs` folder
        ├── value.rs              # pub struct BoundPrograms (private fields): plan, emit, reads, input, crossings; Debug;
        │                         pub(crate) construction for bind
        └── value_test.rs         # two binds of one Programs give equal reads; nothing in Programs changes
```

No `errors.rs` (load and bind are infallible), no `constants.rs`, no `collections/`, no `fixtures/` (no contract concept; callers
take the real `LoadService` and `BindService`). Nothing in `inbound/`, `outbound/`, `application/` or `domain/` folders (`no-hex-folders`).

**Surface.** Owner: "the ONLY contracts that we should see are the use cases". api.txt now has three sections. Public lines: 79 before, 82 after (72 USE CASES, 2 PORTS, 8 FACTORIES). 1 lines are listed private, each with its reason. USE CASES: `Load`, its request and answer, and the `Programs` reads other crates make (`crossings`, `cut`, `emit`, `input`, `input_unclaimed`, `plan`, `reads`, `reads_unclaimed`, `symbols`). Form B (PATTERN.md section 7): `LoadService` holds ryoql's parse, plan's lowering and operators' preparation, so it is `LoadService<E: LoadEnv>`, `new(E::Parse, E::Lower, E::Prepare)`; `LoadEnv` is under FACTORIES. Private: `Programs::accepted`.

### 5L. Leaks

Owner: "we also need to prove that language concepts and benchmark rules have no leaked into any of the ryo crates"; "we dont want an engine built around rules we're benchmarking on". `checks/leaks.py` prints nothing over this crate's listing, pages and every line its moves.tsv carries, read as the builder writes it (a row's `L<n> «old» -> «new»` and `L<n> drop`).

- The kind tests use a fake language `alpha` (row 40).

### 5df. Data flow

`checks/dataflow.py` (the interface DAG) and the composition probe (`idiomatic-sh-ryo-probe`, cold `cargo check -D warnings`)
pass over this crate's listing. Build 139's load recorded each rule's text in the operators' step ledger (`query`,
executor check_session/replay/batch.rs:236); that ledger was dormant and is dropped, so the load records no rule text and
calls no `Profile`. The measuring kit's points (section "Profiling") take its place.

### 5r. Review

Owner: "take what we already learned and just put it into a sensible architecture". mechanisms.md M8-M11 keep
build 139's mechanisms. This section is the design the listing states; review.md gives each check.

**Two concepts.** `load/` makes, once per call, what build 139 makes when rules are admitted; `bind/` makes, once per worker
and language, what build 139's visit makes before its first file. Both are domain: no store, no file, no I/O. M8: "programs
owns the binding code, execute calls it once per worker".

```text
/// `Load` trait: the current design, stated in this section
pub trait Load: Send + Sync { fn load(&self, request: LoadRequest<'_>) -> LoadedRules; }            // load/interface.rs
/// `Bind` trait: the current design, stated in this section
pub trait Bind: Send + Sync {                                                                         // bind/interface.rs
    /// `bind` fn: the current design, stated in this section
    fn bind(&self, programs: &Programs, request: BindRequest<'_>, words: &mut impl Intern) -> BoundPrograms;
}
/// `BindRequest` struct: the current design, stated in this section
pub struct BindRequest<'a> { pub language: BindLanguage<'a>, pub rules: &'a [RuleOrdinal] }
/// `BindLanguage` enum: the current design, stated in this section
pub enum BindLanguage<'a> { Claimed(&'a LinkedLanguage), Unclaimed }
impl Programs {                       // load/programs/value.rs: made at load, read by every worker, Clone shares
    /// `cut` fn: the current design, stated in this section
    pub fn cut(&self, rule: RuleOrdinal) -> &RuleCut;        // plan's, at load (the tip's admission)
    /// `emit` fn: the current design, stated in this section
    pub fn emit(&self, rule: RuleOrdinal) -> &PlanEmit;      // the rule's own plan's emit (the tip's per-query `emits`)
    /// `symbols` fn: the current design, stated in this section
    pub fn symbols(&self) -> &FrozenDictionary;              // M12: the words each worker's dictionary is seeded with
}
impl BoundPrograms {                  // bind/bound_programs/value.rs: one worker, one language
    /// `plan` fn: the current design, stated in this section
    pub fn plan(&self) -> &PreparedProgram;                  // the merged reader plan, prepared over the worker's words
    /// `emit` fn: the current design, stated in this section
    pub fn emit(&self, rule: RuleOrdinal) -> &BoundEmit;     // its node in that plan
    /// `reads` fn: the current design, stated in this section
    pub fn reads(&self, rule: RuleOrdinal) -> Result<&RuleReads, &RuleRefusal>;
    /// `input` fn: the current design, stated in this section
    pub fn input(&self, input: RelationInput) -> InputSource;
    /// `crossings` fn: the current design, stated in this section
    pub fn crossings(&self, rule: RuleOrdinal) -> &[BoundCrossing];
}
/// `LoadService` struct: the current design, stated in this section
pub struct LoadService<E: LoadEnv>;   // LoadEnv { Parse, Lower, Instruments }; new(E::Parse, E::Lower, E::Instruments)
/// `BindService` struct: the current design, stated in this section
pub struct BindService<E: BindEnv>;   // BindEnv { Lower, Prepare, Instruments }; new(E::Lower, E::Prepare, E::Instruments)
//
```

**What `load` does, in order (build 139's admission, moved).**

1. Per pack (one module catalog): the catalog parsed once (`Parse::modules`, the tip's `module_catalogs` cache).
2. Load forms plan's packs as `prepare_many` groups queries: one pack for a catalog's rules with no observation when two or
   more share it, and one pack for every other rule; it then calls `Lower::lower` once over all of them, and plan lowers each
   pack alone (plan api.txt `lower`, ):

```text
if group.len() < 2 { continue; }  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:327
```

   A rule in a pack of its own is the tip's `Schedule::prepare`. An observing rule's pack also holds each producer, its text
   parsed again as an `Observed` rule (M11); load takes the text from the producer's own `RuleSource` in the same request:

```text
texts.rules.push((alias.clone(), Some(source.text.to_string())));  @2a207464c:crates/ryo/crates/executor/src/lower.rs:101
```

3. Each emitting rule gets its own renumbered plan, the steps its emit reaches (M9, `lower.rs:186-203`): plan's
   `PlannedRule.steps` (plan's review, same round). `Programs` keeps the one `Plan` and reads a rule's part by ordinal.
4. Per rule, what `Program::assemble` keeps (`bases`, `base_steps`, `renders`, the emit) and plan's cut; a refusal is the
   rule's (`Plan(PlanError)`).
5. Build 139 recorded each rule's text in the step ledger at this point; the ledger is dropped, so nothing is recorded:

```text
crate::finish::operators::query(rule, &query.text);  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:236
```

Nothing is prepared and no binding is made at load.

**What `bind` does, in order (build 139's visit set-up, moved).** For each rule of `BindRequest.rules`, in order: the rule's
load refusal if it has one, else the tip's `bind` against the language (each base: a hosted relation skipped; a declared
relation `Named`, or `UnknownRelation` when the language declares none; a host-supplied relation declared; a project-scope
relation `ProjectFacts`; a relation the language does not expand read over the file's own tree; a numbered loan; any other
filled, an unadvertised optional one unavailable), its crossing words interned into `words` and its outputs identified over
this worker's bindings. Last, plan's `Lower::logical(&plan, rules, ..)` merges the bound rules' plans into one program (the
tip's `ReaderPlan::append` through `SharedSteps`) and hands back the rule-step to node map (`StepNodes`, the tip's
`Bound.slots`), and operators' `Prepare::prepare` prepares that program with `words`; a rule `prepare` refuses answers
`Operator` from `reads`.

```text
let mut b = bind(&mut registry, program, parser, &mut run, tables,  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:979
merged.add(&mut b, &mut run);  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:981
let (plan, supplied) = merged.finish();  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:989
let mut exec = Exec::new(&plan);  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:990
return Err(format!("{name} needs closed project facts").into());  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:643
let (_, names, tys) = run.catalog(name).ok_or("no engine schema")?;  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:633
```

The two `Other` sentences become `RuleRefusal::ProjectFacts { name }` and `RuleRefusal::NoEngineSchema`, byte for byte.
The screen's requirements (`check_session.rs:959-974`) stay screen's; the host tables per request reach a run through
operators' `PlanInputs::hosted`, as already drafted.

**Why this shape (the five tests of PATTERN.md section 5).** Callers: execute's `ScanWorkers::open`, once per worker and per
language its files are in, plus once for unclaimed files (execute api.txt:49 already says it "binds the worker's programs and
merges its reader plan"). Crossing: once per worker and language, never per file. Fixture: the real `BindService` over a
one-rule `Programs` and operators' real `PrepareService` (pure, milliseconds), or a fake `Prepare` counting calls. Second
backend: a binding that hands every worker the same `BoundPrograms` made once (perf row 13's frozen set, the first later perf
iteration) replaces this one without a caller change. Words: no `Option` (`BindLanguage`), no bare primitive, no layout word.
The dictionary goes in as `&mut impl Intern`, as operators' `Prepare::prepare` takes it, because a domain crate cannot name
execute's scratch (decision 10, owner).

**What moved.** `Programs::{plan, reads, reads_unclaimed, input, input_unclaimed, crossings}` are `BoundPrograms::{plan, reads,
input, crossings}` (the `_unclaimed` twins become `BindLanguage::Unclaimed`); `Programs::emit` answers plan's `PlanEmit`, and the
merged node is `BoundPrograms::emit`; `RuleReads`, `FilledRead`, `TreeNeed`, `InputSource`, `BoundEmit`, `BoundCrossing`,
`BoundKey` and `CrossingOutput` sit in `bind/types.rs`; `LanguageNumber` leaves the crate (no signature names it once a binding
is per language); `Prepare` moves from `LoadEnv` to `BindEnv`; both environments carry `Instruments`. The root re-exports keep every
caller's `ryo_programs::<Item>` path.

## 6. Proof it brings

| Proof | Source | Fate |
|---|---|---|
| compile_rules rows `compiles_each_pattern_once`, `each_module_is_parsed_once_per_session`, `a_word_for_a_kind_no_linked_language_has_is_refused_before_any_file`, `an_index_past_the_rules_is_refused_with_the_count` | main `execution/.../compile_rules/use_case_test.rs:99-135` | **restated** against `load`: a pattern two rules use is compiled once; a fragment set is parsed once per load; `UnknownKind` before any file; a producer `RuleId` that is no rule of the load is refused, naming the id (lint already refuses it, `sdk_request.rs:26`; load keeps the test) |
| rule_compilation rows (10) | main `execution/src/application/rule_compilation/service_test.rs:40-174` | the 8 about `CompiledPlans` (bounded FIFO, eviction, lock) go with it (decision 1); `a_blank_rule_never_reaches_the_compiler` and `blank_rule_is_refused_before_any_compile` **restated** (`RuleText::Missing` -> `Unread`, no parse) |
| features: "Distinct rules compile", "A repeated rule id is refused", "An empty request is prepared", "A binding without its rule is refused" | main `compile_rules/acceptance.feature`, `prepare/acceptance.feature` | 3 **restated** as load scenarios; "a repeated rule id" moves to lint (load takes ordinals) |
| B133 load feature, 12 scenarios | `engine/src/inbound/use_cases/load/acceptance.feature` at f0219b3b3 | **restated**: "accepts the rules it can lower and names each one it refuses", "a sub-plan two rules share is lowered once", "two rules whose plans differ only in a bound value do not share a definition", "a step of 65,536 columns is refused, naming what was counted"; not carried: the pack (2), statistics (2), the fixed-name vocabulary (language's) |
| tip `kinds_test.rs`, 5 tests | `X/check_session/kinds_test.rs:28-57` | **carried**, driven through `load` instead of `query_batch` |
| main `tests/boundary_contract/compiled_rules`, 3 tests | main `execution/tests/...` | `independent_compilation_preserves_unused_steps_and_original_frontier_order` contradicts one merged plan (unused steps are not kept); the other two **restated**; not read in full Checked: read: the test asserts the compiled plan equals the authored one, unused steps and frontier order kept (`@f4ae3bd802:crates/ryo/crates/execution/tests/boundary_contract/compiled_rules/test.rs:265` onward). Build 139, whose per-query split mechanisms.md M9 keeps, keeps only the steps reached from the emit (`reached` from `emit.step`, `@2a207464c:crates/ryo/crates/executor/src/lower.rs:186` to :196), so unused steps go there too; execute/tests.tsv:21 restates it without them. |
| `Programs: Send + Sync`, `Clone` shares | none | **MISSING**: a compile-time assertion |
| a rule observing others is lowered with the load, producers not re-parsed | none | **MISSING**: a test that counts parses (one per text) |
| binding a load twice gives the same `reads` for every rule and language; nothing in `Programs` changes after `load` | none | **MISSING** (it is what makes sharing safe) |
| a `compile_fail` doctest that `Programs` cannot be built outside load | precedent: B133 `programs/types.rs:14`, main `preparation/types.rs:64` | **MISSING** at the tip; restated |
| one bad rule refuses only itself: a rule whose node operators' `plan` faults on, and a rule with an unknown kind, are in `refused`; every other rule is accepted | none | **MISSING**; needs the per-rule fault and kind check (needs other sheets) |
| `crossings` equal to the tip's per-worker `filters`/`identify` for every cut rule of the Ruff pack; nothing interned after `freeze` | none | **MISSING** |
| the binding's refusals: a project-scope relation and a declared relation no language declares refuse only their rule, with today's sentences ("{name} needs closed project facts", "no reader declares file relation {name}"); one worker's bound plan shares the equal steps of every rule it binds, across catalogs (the tip's `SharedSteps` merge) | none | **MISSING**: `bind/service_test.rs` (tests.tsv) |

## 7. Perf gains it carries

From `perf-gains.tsv`, every row whose crate column names programs:

| Row | Gain (measured) | State | What in the draft keeps it |
|---|---|---|---|
| 1 | whole pack lowered in one call; partition indexes closed readers once (start-up 341.3 -> 317.9 ms) | live | `load` takes every pack of the call and calls plan's `lower` once; the cut is computed once inside it and read through `cut(rule)`, never per source or per file |
| 8 | pack lowered once per request (lowering and parsing 888 -> 586 M instructions) | live | one lowering per load; each rule is an emit node of the one plan, not its own lowered plan; no group-of-two threshold, no observation exclusion (`check_session.rs:317, 327`). At risk as drafted: plan's `lower` takes ONE `PackPrograms` (plan api.txt `lower`), so a call with two module catalogs gets two lowerings and two plans that `Programs::plan()` cannot hold; needs plan's `lower` over every pack (the tip already merges across catalogs, per visit, `check_session.rs:951-989`) |
| 13 | many workers: plan, constants, patterns, symbol tables frozen once (ten cores fastapi 3.619 -> 1.380 CPU-s, 838 -> 387 MiB) | parked:89d13a19e | `Programs` is `Send + Sync` with no `Rc`, lock or lazy cell; it holds operators' `PreparedProgram` (prepared kernels, bound tests, patterns) and `FrozenDictionary`; per-language `reads` made at load, so a worker binds nothing (today `check_session.rs:979`, per worker per visit). The first draft left the cut's filter words, projections and `identify` to execute, which sends them back here: per worker they are the same bind under another name; now `crossings`, bound at load. Risk not in this crate: one plan over every language's rules means a worker's `FileBuffers` spans all of them; its per-file reset must cost the nodes a file touched, not the plan's node count (needs operators) |
| 25 | executor bound from the typed plan, no JSON plan (start-up django 166.1 -> 77.6 ms) | live | load calls operators' `plan` on the lowered plan in process; no text, JSON or encoded plan between lowering and run; no `LoadSource::Pack` |
| 32 | filters compiled at plan load (cold-list 2.144 -> 0.137 s) | live | done by operators' `prepare` inside `Bind::bind`, once per node of the worker's merged plan |
| 41 | per-node data flat at plan load (django 26.49 -> 18.14) | live | the same: `PreparedProgram` is built complete in `Bind::bind` (the tip fills `args` and `frames` lazily, `finish.rs:486, 491`) |
| 46 | build 133's engine: table form, needs, rule preparation (prep 2.29 -> 1.59) | lost | its `LoadUseCase`, `LoadedRules`, `RefusedRule`, opaque `Programs` are restored (changed) |
| 48 | fused engine: compiled program cached (compile was 62% of a one-file run) | lost | not carried as a cache (decision 1); its point, compile not repeated per file, is kept by one load per call |
| 49 | requirement cache per prepared program and reader (requirement programs 5,110 -> 552) | live | `Programs` is fixed and the linked languages are known at load, so screen computes requirements once per (load, language) into its frozen screens; nothing is cached lazily per reader |

Related rows that depend on this interface though their crate column names another: 6 (one admission: lint calls
`load` once per call, the SDK's second admission goes), 14 (a full cache hit prepares nothing: `load` is separate from
keying and can be skipped), 20 (equal steps shared: one plan), 53 (only file-local programs replayed: `cut(rule)`).
Room it makes, not yet a gain: the 64 ms RUF100 re-lowering (producers by ordinal) and the 103 ms per-rule typing
(operators' `plan` types each merged node once, not each program in a throwaway run, `batch.rs:149-203`).

**Aim 3: which recorded changes would land inside this crate alone under the draft.** Few, by nature: programs
composes ryoql, plan, operators and symbols once per load and owns the result. Alone: row 48's point (compile not
repeated per file: one load per call), row 41's "built complete, nothing lazy" (the `Programs` it freezes), and the
start-up order of load's steps. Still crossing: row 13 (programs, symbols, operators, screen, store, scheduler); row 8
(ryoql's parse, plan's lowering, this load); row 25 (operators' `plan`, the store's lent columns); row 49 (screen
computes, this set holds); row 6 (lint calls `load` once); row 14 (cache keying skips `load`); the RUF100 room
(ryoql, plan, here). What the draft buys for these: each crosses through one call per load (`load`, `plan`, `lower`,
`parse`, `freeze`), never per file.

## 8. Benchmarks that cover it

- **Start-up** (Python 74 ms bar, 296 ms today) is measured by the lint images (`vec`, `vec_ts`, `vec_rust`,
  `executor/benches/lint_image`) with a zero-file request (`trial-1/summary.txt`), through the SDK only: no programs
  name is reached, so the draft cannot break them. Every millisecond of it is load (section 4).
- **Ten-worker wall** and **one edit** (start-up is inside the 301 ms findings-only edit) are measured the same way.
- **The Tastemaker benchmark project** reaches the tip's preparation by name:

```text
use ryo_executor::check_session::replay;  @2a207464c:crates/tastemaker/benchmarks/project/live/capture.rs:4
let mut work = batch.register_query(query.into(), req, |root| self.inventory(root, closed), None, layouts.map(|readers| (readers, None)))?;  @2a207464c:crates/ryo/crates/executor/src/check_session/replay.rs:88
```

  After the draft it calls the SDK (or lint), which calls `load`; what it measures is unchanged.

- The bench-hooks clock `clocks.prepare` (`batch.rs:223`, `check_session.rs:914, 991`) is the only by-concept number
  today; after the draft it is one clock around `load`.
- Nothing benchmarks load alone on any side. A bench over the Ruff pack (413 rules, no files) needs no image build and
  would give start-up its own number (`review-performance.md` (d)); proposed, not written.

## 9. Checks

IMPORTS: table, symbols, relations, operators, ryoql, plan, measure

CROSSED: per request (load); per worker and language (bind)

- Imports: all domain and all before programs in the order (`table`, `symbols` < `relations` < `operators` < `ryoql` <
  `plan` < `programs`). No outbound crate: the languages enter as data (`LinkedLanguage`), which each language crate
  fills (outbound imports domain). Outside crates: none needed by the interface.
- Layout words: none in a signature (no `Rc`, `Vec<Vec<u64>>`, row, column store). `Vec` appears in request data
  fields (`supplies`, `declares`, `refused`; `producers` went with `ObservedInput`) as in the ryoql and symbols listings; the nominal-type rule
  may object (section 11).
- Crossing: `load` once per lint call. The `Programs` reads are inherent methods on one concrete type, read per file
  and rule by screen and execute; no trait, no `dyn`, inlined.
- Cycle trap (PLAN 10.5): programs is last in the domain order and nothing below names it; the kind check moves to plan
  (ryoql decision 2), so programs reads plan's refusal and not ryoql's.

## 10. Decisions for the owner              (each: the example from the code; why; what we get; my recommendation)

1. **One load per lint call, or per request, or cached across calls.** Example: the SDK prepares per request round
   (`entry.rs:599-605`) and dedups in the session's `prepared: HashMap<(Query, Parameters), usize>`
   (`check_session.rs:257`); main kept compiled plans across requests in a bounded `CompiledPlans` cache
   (`rule_compilation/service.rs:18-23`). Why: the Tastemaker check submits three rounds (row 17) and row 19 shares
   screens across every request of a run. What we get: one frozen set per `Linter::lint` call over the union of its
   rules (deduplicated by lint), one admission (row 6). **Recommend: one load per call; `Programs` is `Clone`, so lint
   may keep it for an equal next call; no plan cache inside programs.**
   Accepted (owner: accept all picks for now): prepare once per lint call; lint may keep the set for an equal next call; no plan cache inside programs.
2. **Bind per language at load, or per worker per visit.** Example: `check_session.rs:951-989` binds every needed
   program again in every worker's visit, against the reader and the worker's own dictionary. Why: that is the measured
   ten-worker cost (1.637 s against 0.351 s) and the reason the prepared set cannot be shared. What we get: `reads(rule,
   language)` made once; a worker binds nothing.
   Settled (mechanisms.md M8; owner: "take what we already learned and just put it into a sensible architecture"): reads and bindings are
   worked out per worker at execute's `open`, as build 139's visit does (`check_session.rs:951-991`); this crate owns the
   binding code (`bind`, the reader plan merge) and `Programs` holds the request's lowered programs. Binding once at load
   (row 13's parked prototype: 1.637 against 0.351 s) is a later perf iteration.

3. **One merged plan for the load, or a plan per rule.** Example: `lower.rs:194-203` splits the one lowered plan into
   renumbered per-query plans; `shared.rs:42-54` merges them back per visit. Why: split-then-merge costs start-up and
   per-visit preparation and keeps two plan shapes. What we get: one `PreparedProgram`, every rule an emit node, equal
   steps one node (rows 8, 20). Risk: a merged node shared by a file-local rule and a cross-file rule must be cut per
   rule (plan sheet: `Cut` is per planned rule, its `steps` index the one plan).
   Settled (mechanisms.md M9; owner: "take what we already learned and just put it into a sensible architecture"): plans split per query
   at load (`lower.rs:194-203`) and merged per worker at `open` (`shared.rs:42-54`), as build 139 does; one merged plan is a
   later perf iteration.

4. **Observations name producers of the same load, without text.** Example: `lower.rs:101` pushes each producer's text
   into the observing rule's own pack, so RUF100 re-parses and re-lowers 410 rules (64 ms of Python start-up). The SDK
   already refuses a producer outside the request (`sdk_request.rs:25-27`). What we get: one parse and one lowering per
   text.
   Settled (mechanisms.md M11; owner: "take what we already learned and just put it into a sensible architecture"): an observing rule
   carries its producers' text, parsed again, as build 139 does (`lower.rs:101`); naming them by id is a later perf
   iteration (64 ms of start-up).

5. **Who owns `LinkedLanguage`.** Example: the tip asks the reader per visit (`declarations`, `expands`, `available`,
   `numbered_projections`, `kinds`, `check_session.rs:620-652`); B133 took one `KindVocabulary`
   (`values::descriptions`). Why: programs is domain and may not import the language contract; the data must be domain
   and filled by each language. The review (section C) objects that this puts `LinkedLanguage` beside language's
   `LanguageConnection`: two descriptions of a language. They are not the same thing (the connection is the engines a
   language runs; `LinkedLanguage` is the four facts a load needs, as data), but they must not be stated twice.
   **Recommend: programs owns `LinkedLanguage` and `Supply` as the load's data; `vocabulary` is relations'
   `KindVocabulary` (one definition, the kind check reads it); `LanguageConnection` does not restate these facts but
   answers them once, at link, as this value (`LanguageConnection::linked() -> &ryo_programs::LinkedLanguage`, a call
   the language sheet adds; outbound imports domain, so the direction holds). The other way, the connection stays
   the only description and load asks it per rule, is the per-visit asking this sheet removes (decision 2).**
   Accepted (owner: accept all picks for now): programs owns a language's load facts as data (`LinkedLanguage`, `Supply`); the language crate answers them once, when linked.
   Settled (mechanisms.md M10; owner: "take what we already learned and just put it into a sensible architecture"): the language's load
   facts are asked at execute's `open`, once per worker, with the binding (M8), as the visit asks them today;
   `LinkedLanguage` stays the value that carries the answer; at load only its kinds and declarations are read.

6. **Host declarations when one call's requests differ.** Example: the tip keys `Admission` by host schema
   (`batch.rs:265-273`); lint makes one `LoadRequest` from every request of a call (lint sheet step 3), but
   `LoadRequest.hosted` is one list. Why: `HostedNumber` must mean one declaration for every rule of the load. What we
   get: one load per call in the common case. **Recommend: `hosted` is the union of the call's declarations by name;
   two requests declaring one name with different columns are loaded separately (lint loads once per distinct
   declaration set).** Made (owner: make it now): both paths are built as written (union by name; a separate load
   per distinct declaration set); nothing waits on counting how often the Tastemaker check splits.
7. **One plan across module catalogs.** Example: plan's `lower(&PackPrograms, ..)` takes one catalog; the tip
   lowers per catalog (`Schedule::prepare_many`) and re-merges every needed program per visit
   (`check_session.rs:951-989`). Why: one `PreparedProgram` per load is what lets every worker share one frozen set
   (row 13) and execute run one plan.
   Settled (mechanisms.md M9; owner: "take what we already learned and just put it into a sensible architecture"): lowered per module
   catalog, as build 139 does (`Schedule::prepare_many`); equal steps across catalogs as one node is a later perf
   iteration.

8. **Main's execution seam words and `PublicationUseCase` (UNKNOWNS.md U-OWN-03).** Example: main's seam re-exported
   `RuleIntentError`, `FileRuleIntent`, `RuleDemand` and rule spellings (@f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/execution/interface.rs)
   and a `PublicationUseCase` that made a producer's local names portable; the tip deleted the seam. Why: this crate's
   `LoadUseCase` loads a request's rules, and domain/symbols' run-wide `TextId`s leave nothing to make portable.
   **Recommend: superseded, not carried; tastemaker.toml lines 16-17 at the tip go with the seam.**
   Accepted (owner: sure.): superseded: `LoadUseCase` and the run dictionary do their jobs; moves.tsv rows 46-56 left behind with these words; ledger.tsv's `PublicationUseCase` row says superseded; edges/cli's tastemaker.toml row drops lines 16-17.
9. **Tests left behind on no-caller evidence (UNKNOWNS.md U11-04).** Example: three `execution_domain` tests (rules and
   spelling) and outbound/language's `language/domain/answers` test were left behind because nothing calls their code. Why:
   a test is never dropped on dead-code evidence. **Recommend: restate them, over this crate's load and over the fill
   contract; the builder reports any row whose behaviour no longer exists.**
   Accepted (owner: sure.): restated (domain/programs tests.tsv, the three execution_domain rows; outbound/language tests.tsv, the answers row); a row whose behaviour no longer exists is reported by the builder, not deleted.

10. **The worker's dictionary as `bind`'s argument.** Example: build 139's `bind(registry, program, parser,
   run, ..)` interns each crossing word into the worker's run (`run.sym(w)`, `check_session.rs:668`), and operators' drafted
   `Prepare::prepare(&LogicalProgram, &mut impl Intern)` takes the worker's dictionary the same way. Why: PATTERN.md section 7
   says a method never takes a dictionary layer as an argument of its own, but `bind` is domain and cannot name execute's
   `ScanScratch`, which owns the dictionary and lends it at `open`. What we get: one binding call, the dictionary still the
   worker's, nothing interned anywhere else. **Recommend: `Bind::bind(&self, &Programs, BindRequest<'_>, &mut impl Intern)`,
   the exception operators' `prepare` already has, written into PATTERN.md section 7 as "a domain call that interns takes
   `&mut impl Intern`".** The other way, execute interning the words itself, splits the binding code over two crates, which M8
   rules out ("programs owns the binding code").
   Accepted (owner: "sure whatever those look fine"): `bind` takes the worker's dictionary as an argument (`&mut impl Intern`), lent within the one call and never kept; PATTERN.md section 7 says so (pick 1).

## 11. Not checked

- The split per rule (`PlannedRule.steps`) and the per-worker merge (`Lower::logical` with `StepNodes`) are
  plan's, drafted by plan's review in the same round; this sheet relies on both as plan's api.txt now lists them. Build 139 binds per (shard, reader) at the start of each
  visit, so a worker binds only the languages whose files it gets; execute's `open` must call `bind` the same way, once per
  worker for each language among its files (and once for unclaimed files when it has any), which execute's sheet states.
- Quotes: all 99 `@rev:path:line` quotes in this sheet were re-checked by script against `git show "REV:PATH"`
  (exact line text after trimming): 99 match, 0 differ (checked by check-quotes.py). The first pass found 8 that failed: 7 inline quotes wrapped
  over two lines (now one line each, in blocks) and 1 wrong path (`RefusedRule` is in B133's `domain/lowering/types.rs`,
  not `load/types.rs`, as the discovery notes had it); all fixed before the final pass. Inline `path:line` references
  in prose (no `@`) point at lines quoted in a block or were checked by hand one at a time (`check_session.rs:43, 662-663, 914, 991`,
  `batch.rs:223, 265-273`, `shared.rs:17-33`, `tastemaker.toml:16-17, 31, 76, 105`, `preparation/types.rs:64`,
  `programs/types.rs:14`, `core/src/application/engine/service.rs:47, 87`). `api.txt` carries tags, not quotes.
- Whether plan can lower several packs into one plan with shared steps across packs, and cut a node shared by a
  file-local and a cross-file rule per rule, is not checked (plan's `lower` takes one `PackPrograms`).
- Observations are per rule here (`RuleSource.observes`) but pack-wide in plan's `RuleContext.observations`;
  two rules observing different producers under one name would collide when load merges them. Not traced at the tip
  (each observing rule had its own pack there, `lower.rs:90`); listed for the plan sheet. Checked: no collision under build 139's mechanism, which mechanisms.md M9 and M11 keep: `prepare_many` skips every query with observations (`@2a207464c:crates/ryo/crates/executor/src/check_session.rs:317`), so an observing rule is lowered alone by `prepare`, its producers pushed as rules of its own pack (`@2a207464c:crates/ryo/crates/executor/src/lower.rs:95-110`); two rules observing different producers under one name are two packs.
- Review round, changes other sheets need: needs domain/relations: `RelationName`, `HostedRelation`,
  `KindVocabulary` (beside `KindVocabularies`) on its listing (review B1); needs outbound/language:
  `LanguageConnection::linked() -> &ryo_programs::LinkedLanguage` (decision 5). `ObservationName` is now on ryoql's
  listing; screen already names `ryo_operators::RuleOrdinal` (review section B).
- `RuleReads.hosted` is drafted from main's `ProducerPartitions` methods (`hosted`, `parameter`, `relation`,
  `observation`); whether the cache (row 10, row 53) needs more than "reads no host relation" to call a rule
  request-invariant is not checked. Checked: the findings-only kept cache (row 53, mechanisms.md M26) asks nothing of a rule: its scope key hashes the whole request, `hosted` rows, each rule's text, observations, parameters and globs included (`@ba657e79b:crates/ryo/crates/sdk/src/resources/linter/lint/kept.rs:328` to :374), so a changed host row is a new scope; row 10's whole-call memo is dropped (M27). So "reads no host relation" is all `RuleReads.hosted` must say.
- Whether operators' `plan` can take the whole load's `LogicalProgram` (thousands of nodes for 413 rules) within the
  start-up bar is not measured; nor whether one merged `FileBuffers` sized to the whole plan costs memory per worker. Moot: mechanisms.md M8 and M9 reverted the one merged plan: plans are lowered per catalog and split per query at load and merged per worker at `open`, as build 139 does.
- Hosted relations: one load assumes one set of host declarations per call. Whether the Tastemaker check's requests in
  one call declare different host schemas for the same rule (the tip keys `Admission` by schema) is not checked; if they
  do, lint loads once per distinct schema set.
- `Supply`'s four answers are drafted from the reader trait's methods; whether they cover every case of `bind`
  (`host_columns::supplies`, `RowScope::Project` refusals, `FilesystemExecutable`, line counts) is not traced. Checked: traced (`@2a207464c:crates/ryo/crates/executor/src/check_session.rs:626-665`): `bind` decides per relation, in order, (1) a sliced project relation is skipped, (2) the four host-supplied relations (`FilesystemFile`, `FilesystemExecutable`, `FilesystemReadFailure`, `FilesystemLineCount`, `@2a207464c:crates/ryo/crates/executor/src/host_columns.rs:8-11`) are declared as the host's, (3) a `RowScope::Project` relation is refused ("needs closed project facts"), then the language's part: (4) not `expands` is read over the file's own tree, (5) `available` and numbered is the numbered loan, (6) any other non-tree relation is filled, an unadvertised optional one answering unavailable. `Supply`'s four answers are (4)-(6) and unavailable; (1)-(3) are not the language's: the host set and the scope are the catalog's (relations), and `FilesystemExecutable`'s fill reads the disk (`host_columns.rs:18-30`).
- The `Unread` sentence: whether every syntax error reaches the user today as exactly `unplanned query <reason>` was not
  traced through `lowered`'s `unplanned` list. Checked: it does, with the reason `query not read: <error>`: a syntax error is `RuleProgram::Unread(error text)` (`@2a207464c:crates/ryo/crates/executor/src/lower.rs:44-47`), expansion turns it into `PlanLoweringError::Unread`, whose text is `query not read: {0}` (`@2a207464c:crates/ryo/crates/query_language/src/domain/plan_lowering/errors.rs:19-20`, recorded as the unplanned reason, `expansion/service.rs:77`, :98), and the query path answers `unplanned query {reason}` (`@2a207464c:crates/ryo/crates/executor/src/lower.rs:179`).
- Lines without tests on the tip are by range (my ranges), not by file; the tip's 42 items depend on where the line is
  drawn in `check_session.rs` and `batch.rs`.
- The 426 `Rc` count in the plan is for the whole executor (`git grep -c` summed: 426), not for the prepared set.
- Main's 3 `boundary_contract/compiled_rules` tests and the B133 load feature's step definitions were read by name only. Checked: `compiled_rules/test.rs` has 3 tests at f4ae3bd802: 2 restated in domain/programs/tests.tsv:12-13, 1 (`independent_compilation_preserves_unused_steps_and_original_frontier_order`) in application/execute/tests.tsv:21; build 133's load feature has 12 scenarios: 4 restated here, 8 stay at f0219b3b3 (tests-coverage.tsv "not restored"); its use_case_test.rs's 2 tests are restated here.
- No `tm check` on a skeleton of the draft: tuples and `Vec` in public fields of `LinkedLanguage` may fail the
  nominal-type rule; `reads` returning `Result<&_, &_>` may too.

## Reconciled with other crates (reconcile.md)

Applied to this crate from the other crates' "Needs other crates" lists. Where a line above says otherwise, this section holds.

- `Bind` is called by execute's `open` (`ScanEnv::Bind`), once per worker and language, as build 139's visit binds (execute's item 3); `Bind::bind` calls `Lower::logical(plan, rules, then)` with the worker's rules and keeps `StepNodes` per worker (plan's item 1). Packs are grouped as `prepare_many` groups them (M11). `ReaderPlan`'s host aliasing and `plan`/`finish` (shared.rs 1-41, 64-84) move here (moves.tsv; was plan's row 110).
- `RuleRefusal::Module(ryo_ryoql::UnreadFragment)`: a module catalog that does not read refuses each rule of the catalog with `module {id}: {error}` (ryoql's item 1). `Programs::symbols()` is the declared words interned and reserved into `FrozenDictionary::default().layer()` then `freeze`; a worker copies them with `Dictionary::seeded` (symbols' item 8). It reads `PreparedProgram::rule_demands` (operators' item 3).
- The edges compose `BindService::new(LowerService, PrepareService, instruments)` into execute's `ScanUseCaseImpl::new` and `LoadService::new(parse, lower, instruments)` (programs' item 5, applied on the edges). tm-entries.md: `crate-programs`/`domain-programs` restated, `env-beside-struct` lists `BindEnv`. The intern lend into `bind` (`&mut impl Intern`) and its PATTERN.md wording: DECIDED programs 8.10.
- Callers: execute's `ScanEnv` gains `Bind`; `open` calls `bind` and keeps each `BoundPrograms`; per-file reads come from
  `BoundPrograms`, and execute numbers its own languages. Screen's `prepare_screens` reads a worker's `BoundPrograms`
  (`ScreenLanguage.number` goes). Project reads `Programs::cut` and `Programs::symbols`. Lint takes headings from
  `Programs::emit` (`PlanEmit`) or the worker's `BoundPrograms`. The SDK (`Ld` type) and the command line compose
  `LoadService` and `BindService`.

## Profiling (profiling-beads/8-programs.md; PATTERN.md section 9)

Takes the kit: `LoadService::new`, `BindService::new` (api.txt). Points: one `<Crate>Point` enum on the listing with `From<..> for PointName`:

- `programs.load` (`Load`)
- `programs.load.parse` (`LoadParse`)
- `programs.load.lower` (`LoadLower`)
- `programs.load.assemble` (`LoadAssemble`)
- `programs.bind` (`Bind`)
- `programs.bind.rule` (`BindRule`)

No point here (one line per place: per cell, per row, per element or per token; measured out of process by crate):

- Each rule's text recorded in the step ledger: none: dropped with the ledger (dormant since d93a15aab4). No point replaces it, because no point is per rule text in this crate
- A literal alternative interned while binding: none: per-token

Swappable parts injected through `new`: The parser and the lowering, swappable; The lowering and the prepare, swappable at bind.
