# domain/programs

Load prepares the rules of one compatible group, including each rule's own plan, admission and coverage.
Before workers start, execute binds the actual inputs of each load and language and shares the merged plan.
File workers borrow it; the closed runner reads the rule's own plan and the matching coverage description.

X denotes crates/ryo/crates/executor/src at 2a207464c. The listing names every public path.

## 1. Owns

A request’s prepared rules, from source text through the shared bound plan.

## 2. On main (f4ae3bd802)

**Where.** Two calls in `execution`, and the prepared program they make in `execution_runtime`:

```text
/// Main's rule compilation use case, called per rule through a port; Load prepares a compatible group.
pub trait CompileRulesUseCase {  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/compile_rules/interface.rs:10
/// Main's compile call; `Load::load` replaces it.
fn compile_rules(  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/compile_rules/interface.rs:17
/// Main's compile request; `LoadRequest` replaces it.
pub struct CompileRequest<'a> {  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/compile_rules/types.rs:5
/// Main's preparation use case; load and bind split its work.
pub trait PrepareUseCase {  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/prepare/interface.rs:10
/// Main's prepare call, plan in, prepared program out; operators' `prepare` inside `bind` does it now.
fn prepare(&self, request: PrepareRequest) -> Result<PreparedExecutionProgram, OperatingError>;  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/prepare/interface.rs:16
/// Main's choice of plan source; gone, the plan comes from plan's `lower`.
pub enum PlanSource {  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/prepare/types.rs:8
/// Main's prepare request; folded into `BindRequest`.
pub struct PrepareRequest {  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/prepare/types.rs:22
/// Main's prepared program; operators' `PreparedProgram` replaces it.
pub struct PreparedExecutionProgram {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/prepared_execution/types.rs:23
/// Main's port to prepared execution; gone, execute calls `bind` during owner preparation before spread.
pub trait ProgramPreparedExecutionPort {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/prepared_execution/interface.rs:22
/// Main's reporting of prepared programs; not carried.
pub trait PreparedReporting {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/prepared_execution/interface.rs:99
```

`compile_rules` compiles each rule through the port it is handed, one plan per rule, and keeps the plans across requests
in a bounded cache keyed by rule id ("a program that lints many projects with the same rules compiles each rule once"):

```text
/// Main's port to the planner; gone, load calls plan's `Lower` directly.
pub trait QueryLanguagePort: Send + Sync {  @f4ae3bd802:crates/ryo/crates/execution/src/outbound/query_language/interface.rs:11
/// Main's compile call through the port; replaced by `Lower::lower`.
fn compile(  @f4ae3bd802:crates/ryo/crates/execution/src/outbound/query_language/interface.rs:30
/// Main's plan cache across requests behind a lock; not carried (decision 1, no plan cache).
pub struct CompiledPlans(pub(super) Arc<Mutex<PlanCache>>);  @f4ae3bd802:crates/ryo/crates/execution/src/application/rule_compilation/service.rs:23
/// Main's compiled rules; `Programs` replaces them.
pub struct CompiledRules {  @f4ae3bd802:crates/ryo/crates/execution/src/application/rule_compilation/service.rs:28
```

`prepare` then plans the whole request ONCE through `OperatorsPort::plan` and freezes it behind `Arc`s: one
`PassProgram` per request, shared by every file, with only per-file scratch pooled under a lock:

```text
/// Main's per-file preparation; replaced by `bind` once per compatible load and language.
pub fn prepare(  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/service.rs:37
/// Main's pass program; not carried.
pub(crate) struct PassProgram {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/file_pass/types.rs:43
pub(crate) scratch: std::sync::Mutex<Vec<PassScratch>>,  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/file_pass/types.rs:53
/// Main's planning call into operators; operators' `prepare` keeps the role.
fn plan(&self, program: &LogicalProgram<'_>) -> Result<PhysicalPlan, PortableOperatorFault>;  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/operators/interface.rs:25
/// Main's prepared program; operators' `PreparedProgram` replaces it.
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
  (`crates/ryo/tastemaker.toml:76` on main); `idiomatic.arch/library-surface` keeps the engine crates private
  (`:16-17`).

## 3. On the perf branch (2a207464c)

**There is no crate and no contract.** The concept is spread over five places in the proof of concept and the SDK,
each a pub item of `ryo_executor` (whose `lib.rs` makes every module `pub`).

1. **The lowering, called from the executor** (`X/lower.rs`, 249 lines): parse with the factory (ryoql's sheet), then
   lower the batch once with plan's `lowered`, then cut it again into one renumbered `FinishPlan` per query:

```text
/// Lowers a catalog's independent queries together; the compatible load also includes its observers (§2).
pub fn query_batch(  @2a207464c:crates/ryo/crates/executor/src/lower.rs:120
let mut plan = lowered(&programs, PlanningStage::Expanded);  @2a207464c:crates/ryo/crates/executor/src/lower.rs:141
let mut shared = SharedSteps::default();  @2a207464c:crates/ryo/crates/executor/src/lower.rs:194
let typed = Arc::new(FinishPlan { steps: shared.finish(), rules: vec![planned], unplanned: Vec::new() });  @2a207464c:crates/ryo/crates/executor/src/lower.rs:202
Ok((super::finish::from_typed(typed.clone()), typed))  @2a207464c:crates/ryo/crates/executor/src/lower.rs:203
/// Literal sharing across one load's steps; inside plan's `lower`.
pub struct SharedPlanData {  @2a207464c:crates/ryo/crates/executor/src/lower.rs:76
/// Keeps a one-rule pack's whole plan; plan's `lower` does it now.
pub fn finish_plan(pack: &ReadPack, keep_for_first: bool, separator: Option<&str>, emit: Option<&str>, literals: Option<&mut SharedPlanData>) -> Result<super::finish::Plan, Refusal> {  @2a207464c:crates/ryo/crates/executor/src/lower.rs:207
```

   A rule that observes others is lowered alone, re-parsing every producer's text into its own pack:

```text
/// Lowers an observing rule with its producers' text parsed again (M11); section 2 reads outputs from the same lowering.
pub fn query_parts(rule: &str, text: &str, mut context: RuleContext, keep: bool, separator: Option<&str>, modules: ParsedModules, observations: &[Observation], literals: &mut SharedPlanData) -> Result<(super::finish::Plan, ReadPack), Refusal> {  @2a207464c:crates/ryo/crates/executor/src/lower.rs:90
texts.rules.push((alias.clone(), Some(source.text.to_string())));  @2a207464c:crates/ryo/crates/executor/src/lower.rs:101
/// A producer of an observation, with its text; becomes plan's `ObservationProducer`.
pub struct Producer {  @2a207464c:crates/ryo/crates/executor/src/lower.rs:62
/// An observation a rule reads; becomes plan's `ContextObservation` in `RuleSource.observes`.
pub struct Observation {  @2a207464c:crates/ryo/crates/executor/src/lower.rs:69
```

2. **Binding from the typed plan** (`X/finish/plan_load.rs`): `from_typed` builds the executor's own plan, whose
   per-node data is filled lazily under `OnceLock`s:

```text
/// Builds the executor's plan from the typed plan; replaced by `Lower::logical` and `Prepare::prepare` in `bind`.
pub fn from_typed(plan: Arc<FinishPlan>) -> Plan {  @2a207464c:crates/ryo/crates/executor/src/finish/plan_load.rs:51
pub args: std::sync::OnceLock<Args>,  @2a207464c:crates/ryo/crates/executor/src/finish.rs:486
pub frames: std::sync::OnceLock<Vec<frame::Frame>>,  @2a207464c:crates/ryo/crates/executor/src/finish.rs:491
pub emits: Vec<(String, usize, String, Vec<String>)>,  @2a207464c:crates/ryo/crates/executor/src/finish.rs:494
```

3. **The prepared program and the session's schedule** (`X/check_session.rs`): one `Program` per (query, parameters),
   cached for the session, with two caches filled on first use behind a lock:

```text
/// Build 139's per-rule program; its work becomes `load` and `Programs`.
pub struct Program {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:56
pub requirements: std::sync::Mutex<Vec<(Option<usize>, std::sync::Arc<Requirements>)>>,  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:65
pub unknown_kind: std::sync::OnceLock<Option<refusal::Refusal>>,  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:67
/// Prepares one rule's program; done once per missing compatible group.
pub fn prepare(  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:88
/// Assembles a program's bases, renders and emit; done in `load` (`programs.load.assemble`).
pub fn assemble(  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:102
/// Refuses a program for an unknown kind; plan's kind check inside `lower` does it.
pub fn refuse_unknown_kind(&self, languages: impl FnOnce() -> Vec<(String, Vec<String>)>) -> Option<refusal::Refusal> {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:130
pub programs: Vec<crate::check_session::refusal::Planned>,  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:256
pub prepared: HashMap<(Query, Parameters), usize>,  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:257
/// Lowers the session's queries grouped by catalog (M9); `load` groups packs the same way.
pub fn prepare_many(&mut self, items: Vec<(Query, Parameters)>) {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:313
if !query.observations.is_empty() || self.prepared.contains_key(&(query.clone(), parameters.clone())) {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:317
if group.len() < 2 { continue; }  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:327
/// The per-rule result, program or refusal; becomes `LoadedRules` with `refused`.
pub type Planned = Result<crate::check_session::Program, Refusal>;  @2a207464c:crates/ryo/crates/executor/src/check_session/refusal.rs:73
```

   and each worker binds the needed programs against the reader and its own
   dictionary, then all of them are re-merged into one plan for the visit:

```text
/// Binds one program against a worker's reader and dictionary; becomes `Bind::bind`, per compatible load and language (M8).
pub fn bind<'p, L: FileSource>(  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:601
/// A bound program's reads, crossings and file half; its rule and language half becomes `RuleReads`.
pub struct Bound<'p> {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:579
let schema = parser.and_then(|p| p.declarations().iter().find(|s| s.name == name))  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:620
if parser.is_some_and(|p| !p.expands(rel)) {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:647
(node,alts.iter().map(|(col,w)|(*col,u64::from(run.sym(w)))).collect())  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:668
let mut merged = shared::ReaderPlan::default();  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:951
let mut b = bind(&mut registry, program, parser, &mut run, tables,  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:979
let (plan, supplied) = merged.finish();  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:989
/// The per-worker merge of bound programs; plan's `logical` does the merge, bind keeps the host aliasing.
pub struct ReaderPlan {  @2a207464c:crates/ryo/crates/executor/src/check_session/shared.rs:10
```

   `visit` is called once per file worker, each with the shared `programs` slice:

```text
let (results, children) = jobs::run(&shards, |shard| {  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:193
```

4. **Admission** (`X/check_session/replay/batch.rs`): per (program, host schema), the first time it is admitted, a
   throwaway run types the program and computes the file/cross-file cut:

```text
/// Admission's flags and coverage use plan shapes in load (upgrades.md section 3).
pub struct Admission {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:88
/// Admits one program, its typing and cut in a throwaway run; plan's `lower` does the typing and cut now.
pub fn prepare(id: usize, program: &Program, hosted: &[Hosted], catalog: &session::named::Catalog, patterns: &finish::Patterns) -> Result<Self, crate::check_session::refusal::Refusal> {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:149
let local = finish::partition::file_steps(&mut exec, &mut run, |name| {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:173
Some(Arc::new(finish::partition::partition(&mut exec, &mut run, local)?))  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:203
/// Prepares a round's rules; Load receives one compatible group.
pub fn prepare_rules(&mut self, items: Vec<(Query, Parameters)>) {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:220
/// Registers one query for a round; lint calls domain Load per missing group.
pub fn register_query<L: session::source::Source>(  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:239
```

5. **The SDK's admission** (`sdk/src/resources/linter/lint/session/entry.rs`), which reshapes each request and then
   asks the executor to prepare, per rule, again (bead ryo-fmx3.1.13.19):

```text
/// The source admission whose group enters Load once under upgrade 3.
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
  `a_word_for_a_kind_no_language_has_is_refused_with_the_languages_looked_in`,
  `a_word_that_names_a_kind_is_not_refused`,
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

The two concepts expose Load and Bind. The environments and factories are public for downstream composition.

### 5a. The call

Lint sends one envelope of missing admissions in first-occurrence order. Domain Load receives one compatible group
per invocation. Its rules and referenced host declarations identify the group. Reuse admissions only for matching
rules and referenced schemas. Lint retains Programs, admissions and the associated screen requirements across calls.
Parse each catalog and rule text once. Group two or more independent rules of a catalog even when it has observers.
Merge LinkedLanguage.declares by name, checking shape compatibility, and lend the resulting
ryo_plan::DeclaredShape values to LowerRequest.declared. Retain each original ordinal through parse and regrouping.
Keep each observer's context separate and refer to producer outputs by original ordinal within the same lowering.
Lint diagnoses missing producer names before ordinal translation. Pass the full pack slice as LowerRequest.packs in one
Lower::lower call. Lowering may accept a rule with a typed fault. Only explain an existing refusal with full validation.
Preserve the origin of a SyntaxError. Keep the full PlanError::Admission in RuleRefusal::Plan, including origin, span,
step and fault.
Prepare the split graph of each accepted rule in the load dictionary. Use an ordinary WorkerRule with no given bases
and BindingNumber(Count::from(0usize)). Both Err and Ok with a refused node refuse that rule at load, including a
project-only rule. Keep the remaining plans, their PlanEmit, cuts, hosted declaration indices and refusals.
During single-rule preparation, scan PlannedRule.steps in order. For each OperatorCall::Base look up its name in
Plan.relations and map its step through StepNodes::node for the own-plan binding. Retain every occurrence, including
repeated names. Programs::bases(rule) lends these ProgramBase records so project can select relations by name and
seed every matching node in Programs::plan(rule). A rule with no base steps lends an empty slice.

### 5b. What a caller hands in

LoadRequest carries packs, one compatible hosted schema and linked language data assembled by the link composer.
BindRequest carries the actual WorkerRules selected by execute.

### 5c. What a load answers

Use planned.scopes[step] for ordinary host locality and reverse coverage, including ProjectOnly with no slice.
For an eligible layout use FileSlice.steps. Put the original ordinal in PackRule.ordinal.
Pass each consumer’s tables, parameters and observations in its own PackRule.context.
Use Plan.indices to find successful rules after grouping. Keep parse/module refusals in original request order.
Check referenced host declarations before row binding. Use the file steps typed by lowering, without building
an evaluator for each rule. file_cells is Keyed iff a referenced host has a File column. sliced_host is Sliced iff
at least one such host is numbered and no occurrence of a File-bearing host base is nonlocal. A mix of local and
nonlocal occurrences is Unsliced. Record filesystem.file inventory need and layout eligibility separately from the
actual layout choice. From the emit walk reachable inputs in reverse, propagating negative dependence from each
absence-sensitive operand by file/project scope. Keep the emit scope, frontier steps, reached relations and both
negative relation sets for the ordinary cut and eligible file slice. Programs::coverage lends these to both runners.

Load interns ordinary empty, link words and the declared terms supplied by Terms::declared_terms. Its only reservation
is the empty-spelling absent sentinel. Load retains its TextId and freezes the dictionary after single-rule preparation.
Execute reserves each selected language reason with the spelling `unknown: {reason}` and interns ordinary kind names.
Both runners use Programs::absent_word() in their seeded dictionaries.

### 5d. The prepared set

Execute's share calls Bind once per compatible load and language before spreading jobs. BindRequest.bindings contains
one WorkerRule per actual binding in call order, including its load ordinal, binding number, given aliases and active
BindingSlice. Execute assigns one alias to each actual host table or layout part and keeps the address-to-table array.
Supplier index and provider-local table number distinguish actual host tables with equal declarations. A supplied base
uses PlanInput::Supplied(address).
BoundPrograms::input describes ordinary unaliased inputs. Bind scans only the selected file steps and skips hosted
overrides before testing named declarations or project availability. An unlaid project base in the closed half succeeds.
Consult the injected Catalog::scope_of, fact_form and tree_reading for ordinary bases, including Unclaimed.
Refuse a reached unlaid project base. Apply the selected language supply to ordinary file inputs.
Record RenderSyntax or FitsRendered at assembly and include TreeNeed::Render even without a native base or clause.
Call prepare_screens(programs, requirements, bound, admitted, target, symbols). For each admitted
ordinal it visits bound.bindings(ordinal) in call order, excluding refused bindings. Execute unions clause-derived
Fields/Words with the binding's base and render needs before projection. Crossing origin and input position are static;
screen evaluates demand for the file.
Screen reads BoundPrograms::cut(binding): ordinary uses its load cut; layout uses FileLocal and starts at emit.
Intern each crossing directly with words.intern(key.text.bytes()). Merge accepted bindings by alias substitution
and ordinal remap,
without a fresh semantic check. In Lower::logical's callback, prepare the merged graph and move its StepNodes into
the owned result. BoundPrograms keys emit, node, reads and crossings by BindingNumber. Execute freezes the dictionary
and shares BoundPrograms by reference. Each worker seeds a private dictionary and evaluates only its job's bindings.
Retain the attempted BindingNumbers in logical input order. Dense emit and demand ordinal i maps to attempt i.
On Ok, map each RuleFault.rule to its binding before publishing successful reads, emits, crossings and bindings.
At load the single dense ordinal zero maps to the original rule. At bind pass request.kind_words unchanged
to prepare; execute interns these in kind-code order after reserving unknowns. Unclaimed and load-only use &[].
A synthetic merged Prepare Err returns an empty graph and faults only attempted successful bindings. Prior load or
binding failures retain their reasons. Look up reads before using the binding's emit or crossing.

The owner prepares shapes, matcher-free select records and kernel recipes, static file tests and compiled literal
patterns. A worker clones a compiled literal pattern on first use. Regex selects keep private search state; constant
tables, filters, join keys and other worker-dependent records bind on first ask and survive in FileBuffers across files.
A failed shared recipe is omitted so that only a file reaching its node faults. Load builds no worker matcher.

### 5e. What leaves the concept, and where to

`accepted_only`/`every_row` and `Bindings`/the file half of `Bound` to execute; `Program.requirements` and
`reader_declaration` to screen (screen prepares once per language from `Programs`: row 49); the rule digest and
`CompiledRules::identify` and `PreparedReporting::replay_closure` to cache; `PreparedReporting::metadata` to lint;
main's
`CompiledPlans` cross-request cache: not carried (decision 1). All listed by item in api.txt `# NO LONGER PUBLIC`.

### 5g. Counts

| Side | Public items in the concept | After the draft |
|---|---|---|
| main | 49 (+4 in `QueryLanguagePort`) | none carried as it is; 2 calls become 1 |
| tip | 42 (my boundary, listed in 3 and in api.txt) | all stop being public |
| B133 | `LoadUseCase` and 9 types used here (source in sections 2 and 3) | trait and `LoadedRules`, `RefusedRule`, `Programs` carried, changed |
| domain/programs | 71 items plus 34 variants, 10 impls and 36 re-exports | 151 listing lines |

### Surface audit

The six importing sheets are screen, execute, project, lint, sdk and cli. The audit includes their moves sources at
2a207464c, every other listing and fit probe, and checks/dataflow_paths.py. The following names need a signature,
a moved caller or the crate's downstream performance target even when outside probes omit their spelling.

| Public item or variant | Consumer |
|---|---|
| ProgramBase | Programs::bases returns each matching occurrence. batch.rs:253 reads its name. |
| BoundCrossing, BoundKey | BoundPrograms::crossings returns keys. check_session.rs:667–674 binds their columns and words. |
| InputSource | BoundPrograms::input classifies one input. check_session.rs:619–645 consumes that classification. |
| HostSlicing, InventoryNeed, LayoutUse | Admission fields read by batch.rs:274, 286 and 319. |
| Unkeyed, Proved, Unproved | batch.rs:286 and 319 distinguish both layout and file-key states. |
| Fields | RuleReads.tree preserves the field demand read at check_session.rs:1039. |
| ProjectFacts | check_session.rs:643 refuses the project-only relation with its name. |
| RefusedRule | LoadedRules.refused carries the original ordinal and reason to lint (batch.rs:249). |
| ProgramsPoint and its six variants | N50 and the downstream points test name the typed points. |

The value constructors let each implementer assemble its own results.

### 5h. Domain pattern

Each concept publishes interface, service and types. The sealed result lives in its value directory.

Private service tests exercise LoadService and BindService directly with local mocks.
Load's mixed case retains the accepted rule's own plan and returns the bad rule's ordinal and refusal.
Bind's mixed case checks the successful binding's emit and reads, and reads the failure at the refused binding.
Load implementers call Programs::new with the frozen dictionary, its reserved absent ID, the owned lowered
catalogs and LoadEntry records keyed by original ordinal. The accepted AdmittedRule owns its graph, bases,
hosts, flags and coverage for each eligible slice. Read cut and emit from its catalog plan by ordinal.
Retain refused ordinals and reasons. LoadedRules.refused lists them in request order.
Bind implementers call BoundPrograms::new with the merged graph, StepNodes, inputs indexed by relation input
and BindEntry records in attempt order. Index each entry by actual binding number. Publish successful
bindings by original ordinal in that order. BoundRule carries its effective cut, emit, reads and crossings.
Both constructors move their inputs. Tests and probes use local mocks for imported traits.
Use the seven Ryo production dependencies from IMPORTS. The only dev addition is divan.

### 5s. System review

BoundPrograms::input resolves ordinary inputs during bind. A supplied address identifies an actual table/layout.

### 5t. Tastemaker

The public environments live beside their services. Their collaborators are generic and injected.
**Files.** The concept tree (`PATTERN.md`; files named only by primitive; spec `idiomatic.arch/domain@0.1.0`):

```text
crates/domain/idiomatic-sh-ryo-programs/src/
├── lib.rs                        # pub mod load; pub mod bind; root exports in api.txt
├── load.rs                       # mod lines: `pub mod interface; pub mod service; pub mod types; pub mod programs; #[cfg(test)] mod service_test;`
├── load/                         # concept load: prepares one compatible group
│   ├── interface.rs              # pub trait Load: Send + Sync { fn load(&self, LoadRequest<'_>) -> LoadedRules; }
│   ├── service.rs                # pub struct LoadService<E>; pub trait LoadEnv { Parse, Lower, Prepare, Terms, Instruments }; new; impl Load for it
│   ├── service_test.rs           # the restated and missing load rows of section 6, the restated scenarios among them
│   ├── types.rs                  # LoadRequest, PackSource, RuleSource, Parameter, LinkedLanguage, RelationSupply, Supply,
│   │                             LoadedRules, RefusedRule, RuleRefusal, ProgramBase, Admission, HostFiles, HostSlicing, InventoryNeed, LayoutUse
│   ├── programs.rs               # mod lines: `pub mod value; #[cfg(test)] mod value_test;`
│   └── programs/                 # the load's value, read by every worker
│       ├── value.rs              # pub struct Programs (private fields): bases, cut, emit, symbols; Clone (shares), Debug;
│       │                         public new takes the dictionary seed, absent word, catalog plans and rule entries
│       └── value_test.rs         # Send + Sync assertion; Clone shares; nothing changes after load
├── bind.rs                       # mod lines: `pub mod interface; pub mod service; pub mod types; pub mod bound_programs; #[cfg(test)] mod service_test;`
└── bind/                         # concept bind: once per compatible load and language, all selected bindings prepared
    ├── interface.rs              # pub trait Bind: Send + Sync { fn bind(&self, &Programs, BindRequest<'_>, &mut impl Intern) -> BoundPrograms; }
    ├── service.rs                # pub struct BindService<E>; pub trait BindEnv { Lower, Prepare, Catalog, Instruments }; new; impl Bind for it; the
    │                             private binding of one rule and the reader-plan merge (the tip's bind, ReaderPlan)
    ├── service_test.rs           # the binding rows of section 6
    ├── types.rs                  # BindRequest, BindLanguage, RuleReads, FilledRead, TreeNeed, InputSource, BoundEmit,
    │                             BoundCrossing, BoundKey
    ├── bound_programs.rs         # mod lines: `pub mod value; #[cfg(test)] mod value_test;`
    └── bound_programs/           # the shared bound rules for one language
        ├── value.rs              # pub struct BoundPrograms (private fields): plan, effective cut, emit, reads, input, crossings; Debug;
        │                         public new takes the merged graph, step map, inputs and binding entries
        └── value_test.rs         # two binds of one Programs give equal reads; nothing in Programs changes
```

Publish load, bind and their listed submodules. Keep data fields of both shared plans private.

### 5L. Leaks

Owner: "we also need to prove that language concepts and benchmark rules have no leaked into any of the ryo crates"; "we
dont want an engine built around rules we're benchmarking on". `checks/leaks.py` prints nothing over this crate's
listing, pages and every line its moves.tsv carries, read as the builder writes it (a row's `L<n> «old» -> «new»` and
`L<n> drop`).

- The kind tests use a fake language `alpha` (row 40).

### 5df. Data flow

Execute calls bind from share. Both services report through their injected kit.

### 5r. Review

At 2a207464c, check_session.rs:616 skips closed steps and hosted overrides before any missing-input check.
shared.rs:21 keys hosts by table identity; check_session.rs:975 selects layout by binding. Lower::logical returns
StepNodes by value in its callback. The owner keeps that map with the prepared graph.

Prepare the single-rule graph at load. Check Err and Ok-with-refused before accepting any rule for file or closed
evaluation. Bind only accepted, successfully resolved inputs. The production merge remaps ordinals and aliases without
rechecking semantics (shared.rs:43–53); synthetic merged errors attach only to attempted successes.

Both services accept test implementations of each collaborator. Test their decisions through the external factory
paths with a local recording kit, lowerer and preparer through the same entry points.

## 6. Proof it brings

| Proof | Source | Fate |
|---|---|---|
| Compile-rule cases | main compile_rules/use_case_test.rs | Load prepares each accepted rule, parses a module once and retains kind refusal. Lint diagnoses the missing producer id. |
| rule_compilation rows (10) | main `execution/src/application/rule_compilation/service_test.rs:40-174` | the 8 about `CompiledPlans` (bounded FIFO, eviction, lock) go with it (decision 1); `a_blank_rule_never_reaches_the_compiler` and `blank_rule_is_refused_before_any_compile` **restated** (`RuleText::Missing` -> `Unread`, no parse) |
| Main scenarios | compile_rules and prepare acceptance features | Distinct rules and empty load here; repeated ids and missing named producers in lint. |
| B133 load feature, 12 scenarios | `engine/src/inbound/use_cases/load/acceptance.feature` at f0219b3b3 | **restated**: "accepts the rules it can lower and names each one it refuses", one lowering request for both rules, distinct parameters forwarded, and the width refusal retained at its ordinal; not carried: the pack (2), statistics (2), the fixed-name vocabulary (language's) |
| tip `kinds_test.rs`, 5 tests | `X/check_session/kinds_test.rs:28-57` | **carried**, driven through `load` instead of `query_batch` |
| main `tests/boundary_contract/compiled_rules`, 3 tests | main `execution/tests/...` | `independent_compilation_preserves_unused_steps_and_original_frontier_order` contradicts one merged plan (unused steps are not kept); the other two **restated**; not read in full Checked: read: the test asserts the compiled plan equals the authored one, unused steps and frontier order kept (`@f4ae3bd802:crates/ryo/crates/execution/tests/boundary_contract/compiled_rules/test.rs:265` onward). Build 139, whose per-query split mechanisms.md M9 keeps, keeps only the steps reached from the emit (`reached` from `emit.step`, `@2a207464c:crates/ryo/crates/executor/src/lower.rs:186` to :196), so unused steps go there too; execute/tests.tsv:21 restates it without them. |
| `Programs: Send + Sync`, `Clone` shares | none | **MISSING**: a compile-time assertion |
| Producer reuse | upgrades.md section 2 | One parse per text in the load; observe outputs by ordinal. |
| binding a load twice gives the same `reads` for every rule and language; nothing in `Programs` changes after `load` | none | **MISSING** (it is what makes sharing safe) |
| a `compile_fail` doctest that `Programs` cannot be built outside load | precedent: B133 `programs/types.rs:14`, main `preparation/types.rs:64` | **MISSING** at the tip; restated |
| Individual failures | tests.tsv | Single-plan Err and Ok-with-refused on project-only rules are retained before binding; typed-faulting successful lowers remain admitted. |
| `crossings` of one worker answer the key columns and words a fixture rule set of two cut rules states in the test (the tip's per-visit filters, `check_session.rs:665-667`); nothing interned after `freeze` | none | **MISSING**: `crossings_equal_tip` (tests.tsv) |
| Binding input checks | check_session.rs:616–643 | Skip closed-only and overridden inputs. Assert exact missing named/project messages on the reached file steps. |

## 7. Perf gains it carries

From `perf-gains.tsv`, every row whose crate column names programs:

| Row | Gain (measured) | State | What in the contract keeps it |
|---|---|---|---|
| 1 | whole pack lowered in one call; partition indexes closed readers once (start-up 341.3 -> 317.9 ms) | live | `load` takes every pack of the call and calls plan's `lower` once; the cut is computed once inside it and read through `cut(rule)`, never per source or per file |
| 8 | pack lowered once per request (lowering and parsing 888 -> 586 M instructions) | live | one `Lower::lower` per load over the packs build 139's `prepare_many` forms: a catalog's independent and observing rules lowered together with consumer-local contexts (`check_session.rs:317, 327`, M9); each rule then has its own plan |
| 13 | fastapi preparation at ten workers 1.637 CPU-s versus 0.351 at one | in build | Shared graph before spread; private worker records on first ask. |
| 25 | executor bound from the typed plan, no JSON plan (start-up django 166.1 -> 77.6 ms) | live | load and bind call plan's `logical` and operators' `prepare` on the lowered plan in process; no text, JSON or encoded plan between lowering and run; no `LoadSource::Pack` |
| 32 | filters compiled once and kept, not per file (cold-list django 2.144 -> 0.961 s, then 0.419 -> 0.137 s on another base: not one chain) | live | operators' node record: The owner prepares static file tests and literal patterns. Each worker binds regex selects on first ask and reuses them across files (upgrades.md §4). |
| 41 | per-node data flat (django 26.49 -> 18.14 CPU-s) | live | graph built in `Bind::bind`; private records at worker first ask, shared records at owner preparation, as the tip fills `args` and `frames` lazily (`finish.rs:486, 491`) |
| 46 | build 133's engine: table form, needs, rule preparation (prep 2.29 -> 1.59) | lost | its `LoadUseCase`, `LoadedRules`, `RefusedRule`, opaque `Programs` are restored (changed) |
| 48 | fused engine: compiled program cached (compile was 62% of a one-file run) | lost | not carried as a cache (decision 1); its point, compile not repeated per file, is kept by one load per missing compatible group |
| 49 | requirement cache per prepared program and reader (requirement programs 5,110 -> 552) | live | screen's requirement cache once per rule and language for the linter's life (ledger L47); `Programs` is fixed after load |

| Upgrade | Gate on the built engine (upgrades.md sections 2–4; gate-outcome.md section 8.4) |
|---|---|
| 2 | Fastapi one-worker lowering/admission 1,470,823,231 → 544,088,380 Ir; SharedSteps::append 282,041 → 0; zero-file expansion::lets 594,731 → 272,001. Record residual split cost. Python startup and CPU1 beat NF. |
| 3 | Fastapi zero-file 2,934,340,297 → 700,471,502 Ir on matched pack; remove RUF100 observer re-lowering (64 ms) and empty epoch (19 ms). Compare c63 startup_wall at fastapi 71.9 ms and dagster 74.1 ms; record residual typing against 103 ms separately. Hold TypeScript and Rust startup. |
| 4 | Fastapi ten-worker owner preparation 1.637 → 0.351 CPU-s, 412 requirement_bindings at each worker count. Equal requirement_programs at one and ten on all eight workloads. Six-vs-one median Ir difference within matched shard-specific self NF, ordinary G1 independently. |
| 4 whole fork | Pool-py pre-join driver, c63 pack: wall10 fastapi 0.276, Django 0.842, pandas 1.090, dagster 1.668 s. Wall10, CPU10, heap10 beat NF on these four; hold TypeScript/Rust. Attribute only shared preparation to §4. Keep the Tastemaker 7.3% join gain. Record any missed target as OWED. |

## 8. Benchmarks that cover it

- **Start-up** (Python 74 ms bar, 296 ms today) is measured by the lint images (`vec`, `vec_ts`, `vec_rust`,
  `executor/benches/lint_image`) with a zero-file request (`trial-1/summary.txt`), through the SDK only: no programs
  name is reached, so compare the full path at the gate. Lowering, typing and admission are measured separately.
- **Ten-worker wall** and **one edit** (start-up is inside the 301 ms findings-only edit) are measured the same way.
- **The Tastemaker benchmark project** reaches the tip's preparation by name:

```text
use ryo_executor::check_session::replay;  @2a207464c:crates/tastemaker/benchmarks/project/live/capture.rs:4
let mut work = batch.register_query(query.into(), req, |root| self.inventory(root, closed), None, layouts.map(|readers| (readers, None)))?;  @2a207464c:crates/ryo/crates/executor/src/check_session/replay.rs:88
```

Measure both services through their public constructors using the generated-rule bench.

## 9. Checks

IMPORTS: table, symbols, relations, operators, ryoql, plan, measure

CROSSED: per compatible group (load); per compatible load/language on the owner (bind)

LanguagePort::linked returns LinkedNames. The composer combines those answers into programs' LinkedLanguage. Domain
imports run strictly down the sheet’s IMPORTS line.

## 10. Decisions for the owner              (each: the example from the code; why; what we get; my recommendation)

1. **Admission unit.** One lint envelope for missing admissions; domain load once per compatible group in order. Retain
   per-rule/referenced-schema admissions across calls. D4; upgrades.md section 3, M3.52

2. **When to bind.** Owner binds all selected bindings once per compatible load and language before workers start;
   share the frozen result. D7: "i thought we were aligning on moving the speed upgrades in right off the bat";
   upgrades.md section 4

3. **Lowering and merge.** Prepare split rules at load; merge once per compatible load and language, shared for
   file-local evaluation. D7, upgrades.md sections 2 and 4

4. **Observation producers.** Parse and lower each source once; read producer outputs by load ordinal in the same
   lowering. D7, upgrades.md section 2

5. **Language facts.** The link composer builds LinkedLanguage from linked names, vocabulary, supplies and declared
   shapes; bind uses the actual language. Domain consumes data from its caller.

6. **Host identity.** Qualify the ordinal by load. Reuse admissions by rule and referenced schema; distinguish actual
   host tables and selected layout at bind. Reading of batch.rs:252–305 and shared.rs:17–51.

7. **One plan across module catalogs.** Keep per-catalog lowering and split plans. The merged graph can reuse equal
   remapped steps. A single lowering graph across catalogs remains open (upgrades.md section 2.6).

8. **Main's execution seam words and `PublicationUseCase`.** Superseded, not carried: `Load` and the run dictionary do
   their jobs; the seam's words and its two Tastemaker lines stay behind.

9. **Entity spelling tests.** Restate both hash-7 cases at the outbound language names service using logged places in
   an arena. Preserve entity identity coverage at its owner (M1.76).

10. **Dictionary loan.** Bind passes the owner dictionary to Prepare in the logical callback. No borrower retains or
    transfers the loan. Structure; PATTERN.md REQ-PAT-9 and R1.

11. **Refusal precedence.** Keep parse, lowering, admission, own-plan and binding failures on their inputs. Map partial
    faults by dense attempted-binding order; global faults reach all attempts. Reading of check_session.rs:983–990;
    production merge substitutes
    aliases and remaps validated ordinals.

12. **Cross-file plan.** Prepare each rule’s split plan at load. Err or Ok-with-refused prevents both file and closed
    execution of that rule. Reading of lower.rs:244 and batch.rs:782–783; M1.50.

13. **Admission and coverage.** Load computes flags and both eligible coverage descriptions from plan shapes, ordinary
step scopes,
    eligible slice steps and referenced host declarations. Structure; batch.rs:149–213 and completeness.rs:16–62.

14. **Word identities.** Intern ordinary empty, links and terms from Terms; reserve only absent and publish absent_word.
    Execute reserves language unknowns and interns kind words. Reading of reader.rs:29–48 and check_session.rs:885–893.

15. **Preparation and first ask.** Share section 4 records on the owner. Remaining records are private to a worker,
    bound on first ask and kept across files. D1: "1. im not folowing". The code’s way for private records; D7 accepts
    the section 4 shared subset.

16. **Test isolation.** Accepted (D8). “Every single crate needs to be self-contained.”
    Test each service directly with local mocks. Export no test code or Cargo feature.

## 11. Not checked

| Item | Owner | Why it is open |
|---|---|---|
| Remove per-rule split; equal nodes across catalogs | plan, programs | No agreed session-driver replacement; record remaining append calls. |
| Per-rule typing and non-Python start-up | plan, programs, lint | Measure remaining typing against 103 ms. TypeScript and Rust start-up are unsplit by cause. |
| Shared-set coverage | execute, programs | TypeScript and Rust ten-worker gains and cross-file sharing beyond the prototype are unmeasured. Hold the non-Python cells. |
| Layered dictionary and shared constants | symbols, operators | Outside section 4's measured set; workers copy the seed and keep constant tables private. |

## Reconciled with other crates

The edges compose LoadService::new(parse, lower, prepare, terms, kit) and BindService::new(lower, prepare, catalog,
kit).
Screen reads both sets. Project runs Programs::plan(rule) and borrows the rule’s selected coverage.

## Profiling (spec.md section 9; PATTERN.md section 9)

Takes the kit: `LoadService::new`, `BindService::new` (api.txt). Points: one `<Crate>Point` enum on the listing with
`From<..> for PointName`:

- `programs.load` (`Load`)
- `programs.load.parse` (`LoadParse`)
- `programs.load.lower` (`LoadLower`)
- `programs.load.assemble` (`LoadAssemble`)
- `programs.bind` (`Bind`)
- `programs.bind.rule` (`BindRule`)

No point here (one line per place: per cell, per row, per element or per token; measured out of process by crate):

- Each rule's text recorded in the step ledger: none: dropped with the ledger (dormant since d93a15aab4). No point
  replaces it, because no point is per rule text in this crate
- A literal alternative interned while binding: none: per-token

Swappable parts injected through `new`: Parse, Lower, Prepare and Terms, swappable at load; Lower, Prepare and Catalog
at bind.
