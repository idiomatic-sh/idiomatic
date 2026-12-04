# domain/plan

The evidence for the plan crate: where its code is on main and on build 139, the drafted interface line by line, the
proof it brings, the perf gains it carries, and the decisions. spec.md states the contract; api.txt is the exact
listing.
The crate is one public concept `lower/` (interface `Lower`, `LowerService<E: LowerEnv>`), two public injected seams
(`passes/`, `partition/`) and three crate-private concepts (`expansion`, `typing`, `kind_check`); ryoql's older
lowering is removed, so `judge` answers `JudgedQuery` and a typed refusal is `PlanError::Refused(CheckError)` (5g; files
in 5t). Under M9 each compatible catalog group lowers once and splits into one plan per rule, in
`PlannedRule.steps`. For each compatible load and target language, `logical` merges the requested rules through
`SharedSteps` and returns `StepNodes`.

Revisions: MAIN = f4ae3bd802, TIP = 2a207464c. Every quote is one line, two spaces, `@rev:path:line`, re-checked with
`git show "REV:PATH" | sed -n 'Np'` (count in section 11). "X" below is `crates/ryo/crates/executor/src` at TIP; "QL" is
`crates/ryo/crates/query_language/src`; "V" is `crates/ryo/crates/values/src/domain`.

## 1. Owns

The plan: each pack's checked rule programs lowered once and split into one plan per rule, with what each rule's plan
decides before the first file is read (the passes' marks, its file/cross-file cut, the kind words it asks of the
languages). One thing: the passes, the cut and the kind words are all facts of one value, the plan, computed once when
rules load. What it does NOT own: parsing and front checks (ryoql), what an operator means, which inputs and
columns it reads and its output shape (operators), binding and freezing a request's programs for the workers
(programs).
One exception, stated so a builder does not look for it elsewhere: the passes and the cut read the typed
arguments of the calls they rewrite or cut (the tip's cut matches select, axis and antijoin readers for the columns
that cross, partition.rs:373-433, and join keys for locality, `classify`); decision 6.

## 2. On main (f4ae3bd802)

**Where.** Three crates. The planner was query_language's `compile` use case: the older lowering plus 13 optimizer
passes, producing `values::plans::Plan`, a plan that carried its own file/cross-file cut. The kind check was
execution_domain's. `execution`'s `compile_rules` called the planner per rule through a port (that use case is
preparing rules: the programs sheet's).

```text
/// Main's planner use case: compiled one query into a plan that carried its own cut; `Lower` takes its role.
pub trait CompileUseCase: Send + Sync {  @f4ae3bd802:crates/ryo/crates/query_language/src/inbound/use_cases/compile/interface.rs:8
/// Main's one planning call, query in, compiled plan out; `Lower::lower` replaces it.
fn compile(&self, request: QueryRequest) -> Result<CompileReport, CompileError>;  @f4ae3bd802:crates/ryo/crates/query_language/src/inbound/use_cases/compile/interface.rs:14
/// Main's compiled answer, the plan with its scopes and frontier; `Plan` replaces it.
pub struct CompileReport {  @f4ae3bd802:crates/ryo/crates/query_language/src/inbound/use_cases/compile/types.rs:10
/// Main's planning refusals; `PlanError` replaces them with build 139's texts.
pub enum CompileError {  @f4ae3bd802:crates/ryo/crates/query_language/src/inbound/use_cases/compile/errors.rs:7
/// Main's planner built over two `dyn` ports; this crate takes its collaborators as generics instead.
pub fn new(syntax: Arc<dyn SyntaxPort>, catalog: Arc<dyn CatalogPort>) -> Self {  @f4ae3bd802:crates/ryo/crates/query_language/src/inbound/use_cases/compile/use_case.rs:35
let plan = lower_with_observations(  @f4ae3bd802:crates/ryo/crates/query_language/src/inbound/use_cases/compile/use_case.rs:96
/// Main's plan type, which stored the cut; the design this crate restores in `PlannedRule.cut`.
pub struct Plan {  @f4ae3bd802:crates/ryo/crates/values/src/domain/plans/types.rs:23
pub frontier: Vec<Input>,  @f4ae3bd802:crates/ryo/crates/values/src/domain/plans/types.rs:38
/// Main's plan step, carrying its scope; scope is per step here too (`Cut.steps`).
pub struct PlanStep {  @f4ae3bd802:crates/ryo/crates/values/src/domain/plans/types.rs:56
pub scope: StepScope,  @f4ae3bd802:crates/ryo/crates/values/src/domain/plans/types.rs:60
/// The per-file or cross-file scope of a step; operators own it now and the cut fills it.
pub enum StepScope {  @f4ae3bd802:crates/ryo/crates/values/src/domain/plan_parts/types.rs:313
/// Main's planner deciding each step's scope; the cut's job in `partition/`.
pub(crate) fn scope_of(  @f4ae3bd802:crates/ryo/crates/query_language/src/domain/planning/service.rs:76
/// Main's planner computing what per-file steps hand over; `Cut.crossing` holds it now.
pub(crate) fn frontier_of(steps: &[plans::PlanStep]) -> Vec<parts::Input> {  @f4ae3bd802:crates/ryo/crates/query_language/src/domain/planning/service.rs:184
/// Main's cut of a handed-over relation to the columns later steps read; `Crossing.columns` keeps that property.
pub(crate) fn cut_handover(steps: Vec<PlanStep>, emitted: StepId) -> Planned {  @f4ae3bd802:crates/ryo/crates/query_language/src/domain/cutting/service.rs:28
/// Main's kind check over a plan with a matcher handed in; the kind check inside `lower` does the same job.
pub fn first_unknown<P: std::borrow::Borrow<Plan>>(  @f4ae3bd802:crates/ryo/crates/execution_domain/src/domain/kind_check/service.rs:200
/// Main's unknown-kind refusal; `UnknownKind { word, languages }` replaces it.
pub struct UnknownKind {  @f4ae3bd802:crates/ryo/crates/execution_domain/src/domain/kind_check/types.rs:33
/// Main's rule compilation through a port; programs' load takes it, not this crate.
pub trait CompileRulesUseCase {  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/compile_rules/interface.rs:10
/// Main's port from execution to the planner; gone, programs calls `Lower` directly.
pub trait QueryLanguagePort: Send + Sync {  @f4ae3bd802:crates/ryo/crates/execution/src/outbound/query_language/interface.rs:11
```

So main had the design this sheet restores: each step's `scope` (per file or cross-file) and the plan's `frontier`
(what per-file steps hand over) decided by the planner, and `cut_handover` cutting a handed-over relation to the
columns later steps read. Main's kind check took the pattern matcher handed in (`first_unknown(plans, bindings,
vocabularies, matcher: PatternMatcher<'_>)`).

**Lines without tests** (counted by script over `git show`, test, fixture and `_test` files excluded): compile use case
360; the 13 passes 4,814 (`capture_pushing` 160, `cutting` 329, `distinctness` 204, `fusing` 722, `inlining` 387,
`lineage` 317, `narrowing` 237, `pruning` 80, `pushing` 436, `regrouping` 422, `selection_pushing` 1,020, `walking` 414,
`widths` 86); `values::plans` 620; execution_domain `kind_check` 333. **6,127.** (The older lowering it ran first,
`lowering` 599 and `planning` 307, is still at the tip and is ryoql's: ryoql decision 1.)

**Public items in the concept: 27 (+1 method).** compile 5 (`CompileUseCase`, `CompileReport`, `CompileError`,
`CompileUseCaseImpl`, `new`) + `compile`; `values::plans` 11 (`Plan`, `RuleReads`, `PlanStep`, `Operation`, `Emit`,
`inputs_of`, `named`, `reads_of`, `each_input`, `kind_of`, `comparisons_of`); kind_check 10 (`kinds_asked`,
`first_unknown`, `unknown_message`, `refusal`, `AskedKind`, `RulePlace`, `UnknownKind`, `KindOrigin`, `KindMessage`,
`KindRefusal`); `StepScope` 1.

**Callers (production files).** `CompileUseCase`: execution's query-language adapter and factory (3 files), the SDK's
lint, query run and query validate compositions (3), the command line's query run and validate compositions (2).
kind_check: execution's `rule_compilation` (2 files), `compile_rules` (1), `metadata` (3). A step's scope or the plan's
frontier is read in 74 files across 8 crates (`git grep -l -E "\.frontier\b|StepScope::CrossFile"`: execution 28,
execution_runtime 13, core 9, execution_domain 8, operators 6, query_language 6, values 3, sdk 1).

**Proof.** compile: 44 `#[test]`, 198 case rows, 2 scenarios (`compile/acceptance.feature`). The 13 passes: 23
`#[test]`, 78 rows (`selection_pushing` 19, `fusing` 11, `walking` 8, `cutting` 6, `distinctness` 6, `pushing` 6,
`regrouping` 6, `widths` 5, `narrowing` 3, the other four 2 each). `values::plans` 1 test. kind_check 1 test over 20
rows (`kind_check/service_test.rs`). For example the cut's own property, as a row:

```text
name: CaseName("a_relation_asked_for_one_column_is_cut_to_it"),  @f4ae3bd802:crates/ryo/crates/query_language/src/domain/cutting/service_test.rs:42
```

**Tastemaker.** `crate-query-language` and `nu-hex-query-language` (`crates/ryo/tastemaker.toml:129,190`),
`crate-values`
and `nu-hex-values` (`:132,193`); `entry-traits-witnessed` names `compile_rules/interface.rs` (`:76`). None names the
planner's passes.

## 3. On the perf branch (2a207464c)

**Where.** Spread over four places, none of them a crate of its own:

- QL `domain/plan_lowering` (2,951 lines without tests; moved from build 133's `engine` crate at 04f8f4ec1b):
  the lowering (`expansion`), the passes (`semijoins`, `counts`, `axes`, `pushdown`), step numbering with hash-consing
  (`numbering`), column use (`readers`), and a fourth list of the operators (`operators/service.rs`, a `match` with 24
  operator-name arms building typed steps):

  ```text
  /// Lowers one pack to a stage; folded into `Lower::lower`, which always runs to the plan that runs.
  pub fn lowered(pack: &PackPrograms, stage: PlanningStage) -> FinishPlan {  @2a207464c:crates/ryo/crates/query_language/src/domain/plan_lowering/service.rs:25
  /// Runs the marking passes up to a stage; build 139's passes, now `PassesService` behind `Passes`.
  pub fn mark_through(plan: &mut FinishPlan, stage: PlanningStage) {  @2a207464c:crates/ryo/crates/query_language/src/domain/plan_lowering/service.rs:32
  /// Counts passed steps; imported and never called, it goes private.
  pub fn passed(plan: &mut FinishPlan, stage: PlanningStage) -> usize {  @2a207464c:crates/ryo/crates/query_language/src/domain/plan_lowering/service.rs:61
  /// The one hash-consing of steps: numbering, each rule's split and the call-wide merge in `logical`.
  pub struct SharedSteps {  @2a207464c:crates/ryo/crates/query_language/src/domain/plan_lowering/shared.rs:11
  /// Appends a step, answering its shared number; equal steps get one number, the source of row 20's gain.
  pub fn append(&mut self, mut step: FinishStep, inputs: &[usize]) -> usize {  @2a207464c:crates/ryo/crates/query_language/src/domain/plan_lowering/shared.rs:19
  /// Ends the hash-consing and yields the steps; the split plan or merged program comes from it.
  pub fn finish(self) -> Vec<FinishStep> {  @2a207464c:crates/ryo/crates/query_language/src/domain/plan_lowering/shared.rs:120
  /// One pack's rules, fragments and caller context; kept as this crate's `PackPrograms`.
  pub struct PackPrograms {  @2a207464c:crates/ryo/crates/query_language/src/domain/plan_lowering/types.rs:23
  /// The caller's parameters, tables and observations for a consuming rule; carried by PackRule.context.
  pub struct RuleContext {  @2a207464c:crates/ryo/crates/query_language/src/domain/plan_lowering/types.rs:43
  /// A caller table; kept as `ContextTable` with entries instead of a grid of cells.
  pub struct ContextTable {  @2a207464c:crates/ryo/crates/query_language/src/domain/plan_lowering/types.rs:64
  /// An observation a rule reads; kept as `ContextObservation`.
  pub struct ContextObservation {  @2a207464c:crates/ryo/crates/query_language/src/domain/plan_lowering/types.rs:86
  /// One producer of an observation; kept as `ObservationProducer`, keyed by ordinal.
  pub struct ObservationProducer {  @2a207464c:crates/ryo/crates/query_language/src/domain/plan_lowering/types.rs:108
  /// One rule of a pack; kept as `PackRule`, carrying source, role, original ordinal and local context.
  pub struct PackRule {  @2a207464c:crates/ryo/crates/query_language/src/domain/plan_lowering/types.rs:127
  /// A rule's checked or unread program; stays ryoql's.
  pub enum RuleProgram {  @2a207464c:crates/ryo/crates/query_language/src/domain/plan_lowering/types.rs:144
  /// A rule text that did not read; stays ryoql's, refused as `PlanLoweringError::Unread`.
  pub struct UnreadQuery(pub Box<str>);  @2a207464c:crates/ryo/crates/query_language/src/domain/plan_lowering/types.rs:161
  /// The stage boundary of the old chain; goes private, every caller runs to the end.
  pub enum PlanningStage {  @2a207464c:crates/ryo/crates/query_language/src/domain/plan_lowering/types.rs:173
  /// Text as written, quoted in refusals; kept as `WrittenText`.
  pub struct WrittenText(pub Box<str>);  @2a207464c:crates/ryo/crates/query_language/src/domain/plan_lowering/types.rs:194
  /// The lowering's refusals; kept as `PlanLoweringError`, carried in `PlanError::Unplanned`.
  pub enum PlanLoweringError {  @2a207464c:crates/ryo/crates/query_language/src/domain/plan_lowering/errors.rs:17
  /// Builds a typed step from an operator name: the sixth operator list; expansion writes operators' `OperatorCall` instead.
  pub(crate) fn operator_step(  @2a207464c:crates/ryo/crates/query_language/src/domain/plan_lowering/operators/service.rs:46
  /// Hash-conses one step at numbering; private in expansion, per element so no point.
  pub(crate) fn interned(  @2a207464c:crates/ryo/crates/query_language/src/domain/plan_lowering/numbering/service.rs:17
  /// The pushdown mark that writes a pushed filter into the select (row 16); kept in `PassesService`.
  pub(super) fn mark(plan: &mut FinishPlan, uses: &Uses) {  @2a207464c:crates/ryo/crates/query_language/src/domain/plan_lowering/pushdown.rs:17
  /// Asks whether a step's column is read later; private to the passes and the cut, per element.
  pub(crate) fn used(plan: &PlanReaders<'_>, memo: &mut [Worked], step: StepNumber, column: &str) -> bool {  @2a207464c:crates/ryo/crates/query_language/src/domain/plan_lowering/readers/service.rs:166
  ```

  It is reached because main's closed `domain` was opened: `pub mod kind_check;
  @2a207464c:crates/ryo/crates/query_language/src/domain.rs:15`
  and `pub mod plan_lowering;  @2a207464c:crates/ryo/crates/query_language/src/domain.rs:16`.
- QL `domain/kind_check` (197 lines), which reads the plan and builds a matcher inside:

  ```text
  /// Lists the kind words a plan asks, in order; the kind check walks each rule's steps the same way.
  pub fn asked(plan: &FinishPlan) -> Vec<(Test, String)> {  @2a207464c:crates/ryo/crates/query_language/src/domain/kind_check/service.rs:18
  /// Decides whether a word names a kind, building a matcher inside; operators' `Compare` is handed in instead.
  pub fn names_kind(test: Test, word: &str, vocabularies: &KindVocabularies) -> bool {  @2a207464c:crates/ryo/crates/query_language/src/domain/kind_check/service.rs:115
  let matching = MatchingUseCaseImpl::new();  @2a207464c:crates/ryo/crates/query_language/src/domain/kind_check/service.rs:116
  /// Finds a plan's first unknown kind word; per rule inside `lower` now.
  pub fn unknown_word(plan: &FinishPlan, vocabularies: &KindVocabularies) -> Option<String> {  @2a207464c:crates/ryo/crates/query_language/src/domain/kind_check/service.rs:137
  /// Writes the unknown-kind message; becomes `Display for UnknownKind`, text unchanged.
  pub fn unknown_message(word: &str, vocabularies: &KindVocabularies) -> String {  @2a207464c:crates/ryo/crates/query_language/src/domain/kind_check/service.rs:143
  /// Places a word in the query text; moves to ryoql as `Check::locate`.
  pub fn located(program: &WrittenProgram, word: &str) -> Option<(QuerySpan, Placed)> {  @2a207464c:crates/ryo/crates/query_language/src/domain/kind_check/location.rs:34
  ```

- V `finish_plans` (1,901 lines, 166 public items: 96 const, 49 struct, 17 enum, 4 fn). Of these only 8 are the plan's
  own; the rest are the step enum, its argument types, the expressions and the operator and argument names
  (operators'):

  ```text
  /// Build 139's plan type; renamed `Plan`.
  pub struct FinishPlan {  @2a207464c:crates/ryo/crates/values/src/domain/finish_plans/types.rs:33
  /// One rule of the plan; kept as `PlannedRule`, gaining its own steps, cut and slice.
  pub struct PlannedRule {  @2a207464c:crates/ryo/crates/values/src/domain/finish_plans/types.rs:54
  /// Whether a rule writes an emit; kept as `RuleEmit`.
  pub enum RuleEmit {  @2a207464c:crates/ryo/crates/values/src/domain/finish_plans/types.rs:73
  /// A rule's findings step; kept as `PlanEmit`.
  pub struct PlanEmit {  @2a207464c:crates/ryo/crates/values/src/domain/finish_plans/types.rs:93
  /// The subject an emit names; kept as `EmitSubject`.
  pub struct EmitSubject(pub Box<str>);  @2a207464c:crates/ryo/crates/values/src/domain/finish_plans/types.rs:112
  /// A rule the lowering refused; kept as `UnplannedRule` with a typed reason.
  pub struct UnplannedRule {  @2a207464c:crates/ryo/crates/values/src/domain/finish_plans/types.rs:126
  /// The ungiven parameter, made from the error; folded into the typed `PlanError`.
  pub ungiven: Option<Box<str>>,  @2a207464c:crates/ryo/crates/values/src/domain/finish_plans/types.rs:132
  /// The refusal sentence as text; gone, the typed error writes it.
  pub struct UnplannedReason(pub Box<str>);  @2a207464c:crates/ryo/crates/values/src/domain/finish_plans/types.rs:145
  /// The step enum, one of five operator lists; operators' `OperatorCall` replaces it.
  pub enum FinishStep {  @2a207464c:crates/ryo/crates/values/src/domain/finish_plans/types.rs:160
  /// One step's arguments; operators' argument types replace it.
  pub struct SelectStep {  @2a207464c:crates/ryo/crates/values/src/domain/finish_plans/types.rs:231
  /// A mark the passes write that the kernel reads; lives in operators' argument types, set by the passes.
  pub enum ProbeMark {  @2a207464c:crates/ryo/crates/values/src/domain/finish_plans/types.rs:329
  /// Each step's readers; private to the passes and the cut.
  pub fn readers(steps: &[FinishStep]) -> Vec<Vec<StepNumber>> {  @2a207464c:crates/ryo/crates/values/src/domain/finish_plans/service.rs:95
  use crate::domain::runs::types::RuleId;  @2a207464c:crates/ryo/crates/values/src/domain/finish_plans/types.rs:20
  ```

- The executor: its own driver of the lowering (X/`lower.rs`, 249 lines), the cut computed late over the executor's
  `Exec` and `Run` (X/`finish/partition.rs`, 525 lines, 0 tests, with its node demand in X/`finish/session/demand.rs`,
  598 lines), and the kind refusal (X/`check_session/kinds.rs`, 32 lines):

  ```text
  /// Supplies the observer diagnostic; lower reads producers from the batch by ordinal.
  pub fn query_parts(rule: &str, text: &str, mut context: RuleContext, keep: bool, separator: Option<&str>, modules: ParsedModules, observations: &[Observation], literals: &mut SharedPlanData) -> Result<(super::finish::Plan, ReadPack), Refusal> {  @2a207464c:crates/ryo/crates/executor/src/lower.rs:90
  /// Lowers a catalog's queries together and splits each its step subset (row 8, M9); private inside `lower`.
  pub fn query_batch(  @2a207464c:crates/ryo/crates/executor/src/lower.rs:120
  /// Keeps a one-rule pack's whole plan; private inside `lower`, a missing emit is `PlanError::MissingEmit`.
  pub fn finish_plan(pack: &ReadPack, keep_for_first: bool, separator: Option<&str>, emit: Option<&str>, literals: Option<&mut SharedPlanData>) -> Result<super::finish::Plan, Refusal> {  @2a207464c:crates/ryo/crates/executor/src/lower.rs:207
  /// Interns literal rows, conditions and projections across a load; private inside `lower`.
  pub struct SharedPlanData {  @2a207464c:crates/ryo/crates/executor/src/lower.rs:76
  /// The executor's late cut over its own numbering; `Cut` replaces it, decided at load.
  pub struct Partition {  @2a207464c:crates/ryo/crates/executor/src/finish/partition.rs:36
  /// The columns cross-file readers read per input; `Crossing.columns`.
  pub columns: BTreeMap<usize, Vec<bool>>,  @2a207464c:crates/ryo/crates/executor/src/finish/partition.rs:41
  /// The literal key filters a crossing row must meet; `Crossing.keys`.
  pub filters: BTreeMap<usize, Vec<(usize, Vec<u8>)>>,  @2a207464c:crates/ryo/crates/executor/src/finish/partition.rs:42
  /// Which steps run per file; `Cut.steps`.
  pub file_steps: Vec<bool>,  @2a207464c:crates/ryo/crates/executor/src/finish/partition.rs:44
  /// Computes the cut at admission; moves into `PartitionService::cut`, per rule at load.
  pub fn partition(  @2a207464c:crates/ryo/crates/executor/src/finish/partition.rs:328
  exec.schema(run, i)?;  @2a207464c:crates/ryo/crates/executor/src/finish/partition.rs:191
  /// Refuses a program for an unknown kind, once per program; folded into `lower`.
  pub fn unknown(plan: &FinishPlan, languages: impl FnOnce() -> Vec<(String, Vec<String>)>) -> Option<Refusal> {  @2a207464c:crates/ryo/crates/executor/src/check_session/kinds.rs:11
  ```

  The typecheck use case lowers through the same functions for `query validate` (QL `typecheck/keeper.rs`, 63 lines):

  ```text
  /// Lowers one query for validate and counts its steps; becomes `judge`.
  pub(super) fn lowered_plan(root: WrittenProgram, modules: ParsedModules) -> Result<(FinishPlan, usize), String> {  @2a207464c:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/keeper.rs:30
  /// Validate's plan half; `judge` answers it, inbound/validate builds the report.
  fn typecheck_kinds(&self, request: QueryRequest, kinds: &KindVocabularies) -> Result<ValidateReport, TypecheckError>;  @2a207464c:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/interface.rs:23
  ```

**Lines without tests:** plan_lowering 2,951 + kind_check 197 + finish_plans 1,901 + lower.rs 249 + partition.rs 525 +
kinds.rs 32 + keeper.rs 63 = **5,918**, plus the part of demand.rs (598) that describes a cut input's node demand.
Of finish_plans, the plan's own types are about 125 lines (`types.rs:22-146`); the rest is operators'.

**Public items in the concept: 49 (+2 methods).** plan_lowering 15 (+`append`, `finish`); kind_check 6; the plan's own
8 of finish_plans (`FinishPlan`, `PlannedRule`, `RuleEmit`, `PlanEmit`, `EmitSubject`, `UnplannedRule`,
`UnplannedReason`, `readers`); partition.rs 9; lower.rs 10 (`PackTexts`, `parsed`, `ReadPack`, `Producer`,
`Observation`, `SharedPlanData`, `intern`, `query_parts`, `query_batch`, `finish_plan`); kinds.rs 1.

**Interface actually called, and by whom.** No trait: every call is a free function or a public field.

- `lowered`/`mark_through`: X/`lower.rs` (twice, `Expanded` then `Axes`: lines 141/143 and 208/219) and QL
  `typecheck/keeper.rs` (lines 44/48). `passed` is imported by lower.rs (line 4) and never called.
- `SharedSteps`: X/`lower.rs:194` (per-query subset) and X/`check_session/shared.rs:11` (one plan per reader, merged
  per worker while binding: `let slot = self.steps.append(step, slots);
  @2a207464c:crates/ryo/crates/executor/src/check_session/shared.rs:52`).
- `RuleContext`/`ContextTable`: X/`check_session.rs:91`, X/`check_session/replay/batch.rs:230`, X/`request_input.rs`
  (the benchmark request's caller values).
- The cut: computed once per program at admission, in
  `pub fn prepare(id: usize, program: &Program, hosted: &[Hosted], catalog: &session::named::Catalog, patterns:
  &finish::Patterns) -> Result<Self, crate::check_session::refusal::Refusal> {
  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:149`,
  `let local = finish::partition::file_steps(&mut exec, &mut run, |name| {
  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:173`,
  `Some(Arc::new(finish::partition::partition(&mut exec, &mut run, local)?))
  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:203`;
  `Partition` is then read in 8 executor files (check_session.rs, frontier.rs, pairs.rs, closed_workers.rs,
  readers.rs, worker.rs, batch.rs, finish/session/contribution.rs).
- The kind check: `self.unknown_kind.get_or_init(|| kinds::unknown(&self.typed, languages)).clone()
  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:131`
  (once per program) and QL `typecheck/use_case.rs:148` (validate).
- A rule's lowering is driven per rule today: `let (plan, pack) = lower::query_parts(alias, &query.text, context, true,
  capture_separator, modules, &query.observations, literals)?;
  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:96`,
  and per module catalog for batched queries (`query_batch`, perf row 8). The executor's lowering returns the
  executor's own plan, not the typed one: `let executor_plan = super::finish::from_typed(plan.clone());
  @2a207464c:crates/ryo/crates/executor/src/lower.rs:244`.

**Proof.** plan_lowering: 6 `#[test]` over 7 rows (`axes` 1, `counts` 1, `joins` 4, `semijoins` 1; and
`operators/vocabulary_test.rs` 2 tests comparing the operator names the checks know with those the plan lowers).
kind_check, finish_plans, lower.rs, partition.rs, demand.rs: **0 tests**; kinds.rs: 5 tests in `kinds_test.rs` (4 kind
words, 1 missing parameter), carried by domain/programs (tests-coverage.tsv). Typecheck's 3 success rows compare
`steps`, which this sheet takes (ryoql sheet section 6).

**Tastemaker.** `idiomatic.ryo/fact-reads-through-lookup` includes `crates/query_language/src/domain/plan_lowering/**`
(`crates/ryo/tastemaker.toml:70`); `crate-query-language`, `nu-hex-query-language` (`:119,180`); `crate-values`,
`nu-hex-values` (`:122,183`). Nothing names the executor's lowering or cut.

## 4. What changed between them

- **Removed (main's planner):** the `compile` use case, the 13 optimizer passes, `compile_rules`, `rule_compilation`
  and the query-language port, at fd6122c42a ("query language: one front end: the checks, then the executor's
  plan lowering; the optimizer, the compile use case, compile_rules, rule_compilation and the query-language port are
  deleted"); main's kind check at c46607e439. `values::plans::Plan`, `Emit` and `RuleReads` are absent at
  the tip; `PlanStep`/`Operation` remain, read only by ryoql's older lowering.
- **Added (the prototype's lowering):** finish plan types and passes 8d3ced6f96, moved to values at
  c97750cc82; the shared reader plan 5aee5787c1; pushdown 63e72f56a8;
  literal, projection and predicate interning ec4081a6bf, ba2550e397, f0b9db3b86, 71c6843dc0; the
  pack lowered once per module catalog 28017029a9; the kind check once over the plan that runs
  f0db2d155a; plan_lowering into query_language 04f8f4ec1b; the cut indexes closed readers
  once ceb2047110. 23 commits touch the engine-era plan_lowering, 27 touch partition.rs.
- **Changed place of the cut:** on main the planner decided each step's scope and the frontier; on the tip the cut is
  computed in the executor at admission, over the executor's numbering, from step schemas the executor evaluates
  (`exec.schema`, above). The plan type itself no longer carries it.
- **Lost that should not have been:** (1) the cut as part of the plan (main's design) and its tests: main's `cutting`
  6 rows and `planning` 2 rows; the tip's cut has 0 tests; (2) the kind check's 20 rows (main) for a check whose own
  module has 0 tests at the tip; (3) the compile seam suite (44 tests, 198 rows) and the passes' 23 tests / 78 rows,
  whose subject (main's optimizer) is gone: only the cut's property survives in today's code; (4) main's closed
  `domain` in query_language (opened at the tip to export the lowering).

## 5. The drafted public interface        (explains every line of api.txt that is changed or new)

`api.txt` beside this sheet: **212 listing lines** above `# NO LONGER PUBLIC`. Corrections to the plan's first
draft:
26 public items, 8 methods, 20 variants, 2 impl lines; the review round removed `rule_plan` and `SharedSteps` and added
`RuleCut`, `RuleId`'s maker and error; the adversarial round removed `unknown_kind` and `RuleCut::Whole` and added
the `Lower` impl line, `LowerRequest`, `DeclaredShape`, `FileSlice`, `NodeDomain`, `RuleCut::{FileLocal,
ProjectOnly}`). Corrections to the plan's first
draft:

- `FinishPlan.needs: Vec<Demand>` is dropped: what a plan reads of each relation is operators'
  `PreparedProgram::demands()` (operators api.txt), computed in operators' `plan`; a second copy here would be two
  definitions of one concept. The plan's column use (`readers/service.rs:166`) stays private to the passes.
- `FinishPlan.cut` becomes one `Cut` per planned rule (`PlannedRule.cut`), because the tip computes it per program and
  its subtree-class rule depends on the whole program (`file_steps_by` takes the plan's single subtree-class step).
- `Lower::lower(programs, stage)` loses the stage and gains the hosted relations (the cut needs which caller
  tables hold File cells). Its argument is one `LowerRequest`: every pack, the hosted relations, the declared
  bases' shapes and the kind vocabularies.
- `unknown_kind` folds into `lower` (5a); `judge` (validate's half) is added because it has a caller today
  (`typecheck_kinds`);
  `logical` hands operators a borrowed `LogicalProgram`. Downstream code reads the split through `PlannedRule.steps`.

### 5a. The interface (`Lower`; was the use case `LowerUseCase`, 5g)

```text
/// The drafted interface: lower, merge, judge, one expansion with typed checks only in judge.
pub trait Lower: Send + Sync {  @new
/// Lowers every pack of a load; one plan per rule out.
fn lower(&self, request: LowerRequest<'_>) -> Plan;  @new
/// Merges a worker's rule plans into one program and hands over each step's node.
fn logical<T>(&self, plan: &Plan, rules: &[WorkerRule], then: impl FnOnce(&LogicalProgram<'_>, StepNodes) -> T) -> T;  @new
/// Judges one query: steps and headings, or the refusal.
fn judge(&self, query: &CheckedQuery, kinds: &KindVocabularies) -> Result<JudgedQuery, PlanError>;  @new
/// What one load hands `lower`: packs, hosted relations, declared shapes, kinds.
pub struct LowerRequest<'a> { pub packs: &'a [PackPrograms], pub hosted: &'a [HostedRelation], pub declared: &'a [DeclaredShape], pub kinds: &'a KindVocabularies }  @new
```

- `lower` takes **every pack of the load in one call** (programs assigns original ordinals before errors and regrouping).
  Under M9 (mechanisms.md) **each pack is one compatible catalog group**, including its producers and observers
  (`query_batch`, `@2a207464c:crates/ryo/crates/executor/src/lower.rs:120`, called once per catalog group by
  `prepare_many`, check_session.rs:313-338). Observers share the batch lowering; producers are read by ordinal.
  No step is shared across incompatible catalog groups, and literals are interned across the request through one
  `SharedPlanData` as build 139 shares it per session (check_session.rs:258, :334). Each emitting rule then gets **its
  own
  plan**, `PlannedRule.steps`: in a pack of several emitting rules, the steps its emit reaches, renumbered from 0 in
  step
  order through `SharedSteps` (lower.rs:175-204); in a pack with one emitting rule, the pack's whole plan
  (`finish_plan`).
  The merge runs per call for each compatible load and target (upgrade 2). `RuleOrdinal` is a rule's position
  assigned before catalog grouping; `HostedNumber` is a position in `hosted`; `ObservationBindingId` a position in
  its consuming rule's
  `RuleContext.observations`. `declared` is the shape of every relation a linked language declares (the tip types
  bases from the readers, `catalog.declare_bases`, batch.rs:165, before the cut); `kinds` is for the kind check below.
  The capture separator is the constant "/" at every caller today (batch.rs:233, check_session.rs:333), so it is a
  private constant of `lower`, not a field.
- `lower` is the three call pairs `lowered(.., Expanded)` then `mark_through(.., Axes)` (lower.rs 141/143, 208/219;
  keeper.rs 44/48) as one call, with the literal interning the executor does after it (`SharedPlanData`, lower.rs
  144-161, 226-242) moved inside, and the cut of each rule computed (5c). The stage goes private: every caller runs to
  `Axes`. The retain the executor does between the two stages
  (`if let Some(rule) = emit { plan.rules.retain(|r| r.rule.0.as_ref() == rule); }
  @2a207464c:crates/ryo/crates/executor/src/lower.rs:218`)
  becomes `RuleRole::Observed` on the producers, so the passes see exactly the emitting rules, as today.
- `query_batch`'s loop (lower.rs 175-204: the steps one rule's emit reaches, renumbered through `SharedSteps`) is
  private inside `lower` and its answer is `PlannedRule.steps`; `judge` counts the steps the rule's emit reaches
  (keeper's
  count), and `lower` records a rule the lowering refuses in `Plan.unplanned`, as today. A rule with no emit is not
  `lower`'s refusal: the tip's lowering always writes
  `RuleEmit::Written` (expansion/service.rs:129), and a caller that meets `Unwritten` refuses it with
  `PlanError::MissingEmit`, as lower.rs:183 does; the case is kept as designed.
- `logical(plan, rules, then)` **writes one program of the planned rules it is given**: their
  split plans are merged through the private `SharedSteps`, step by step in each rule's order, exactly as
  `ReaderPlan::append` does per worker (`let slot = self.steps.append(step, slots);
  @2a207464c:crates/ryo/crates/executor/src/check_session/shared.rs:52`),
  so equal steps share one node (gain 20). The map from each binding and local step to its node is handed to
  `then` as owned StepNodes. Programs prepares one rule at load and one merged graph per call for each compatible load
  and target (build 139
  also
  writes each query's program at load, `from_typed`, lower.rs:202-203). `ReaderPlan::add` (shared.rs:17-40) makes
  the binding's aliases (one per host table, one per layout part) and `append` renames each given `Base` to its alias
  before it hash-conses (shared.rs:46-51): making the aliases is the binding's (programs), and each rule's aliases
  reach `logical` as `WorkerRule.given`, so the merge keys a given base by its alias as build 139 does (decision 10).
- `logical` hands operators' `LogicalProgram` to `then` and returns what `then` returns. The continuation form
  is forced: a `LogicalNode<'p>` borrows its input list (`PlanInputList<'p>(&'p [PlanInput<'p>])`) and a `TreeInput<'p>`
  its columns (operators api.txt:63,66,70), and `Plan` owns neither, so a `LogicalProgram<'p>` returned from
  `&'p Plan` would borrow nothing that lives. The lists are built in `logical`'s frame and programs calls operators'
Programs calls `logical` per rule at load and once per call for each compatible load and target on the owner before
workers start.
Each WorkerRule identifies its load rule and its distinct binding. Iterate the selected rules' own steps, declaring
only reached inputs. Rewrite each given Base operand to PlanInput::Supplied at its call-wide alias address before
hash-consing. Declare that address with the base shape once. Execute reads the host table or layout part at that
address.
For an active BindingSlice::FileSlice take FileSlice.steps, otherwise take PlannedRule.scopes[step]. Merge equal
steps after remapping operands. Any per-file use makes the shared node per-file. Move StepNodes into the continuation
alongside the borrowed program. Programs retains it with the prepared result indexed by binding and local step.

Catalog::tree_reading identifies eligible Nodes, Edges, Places and TokenLinks. Project their native schema to the
reached base shape by column ordinal. Keep RelationInput for ordinary fill when the file supplies a reader override
or token order is unavailable for TokenLinks. Places orders id,file,span,start-line,end-line,start-byte,end-byte,
start-column,end-column. TokenLinks orders source,target,link-kind,file,span in provider link order.
Declare hosted, observation and declared sources at their corresponding PlanInput addresses. For each crossing
declare its frontier place with its saved intermediate output shape. Call subject(node, crossing.subject) before
prepare. At load, resolve the written PlanEmit.subject in the emit step’s output shape and store the ordinal
in PlanEmit.subject_column. Keep the written subject for its existing readers. Both logical builds call
emit(dense_ordinal, mapped_node, emit.subject_column), including for emits with no crossing.

  The source of the conversion is
  `pub fn from_typed(plan: Arc<FinishPlan>) -> Plan {
  @2a207464c:crates/ryo/crates/executor/src/finish/plan_load.rs:51`;
  the physical half is operators' `Prepare::prepare`, and binding it for workers is programs'.

- **The kind check is inside `lower`** (no `unknown_kind` method). The draft's `unknown_kind(&Plan)` ran over
  the one pack plan and could not say which rule wrote the word; the tip runs it once per program
  (`check_session.rs:131`). Now `lower` walks each rule's reached steps once, finds its first word no language of
  kinds names and records UnknownKind. Only catalog Nodes carry linked syntax kinds. Check equality, inequality and
  membership asks by exact word.
Bind GlobAny, Matches, StartsWith and EndsWith once per pattern ask and test the result against each kind.
An invalid pattern matches no kind. Preserve asked order within the rule and keep no matcher across rules. Lower asks
even with empty kinds.
- `judge` is the plan half of `typecheck_kinds` (ryoql decision 2): lower the checked query with placeholder
  parameters (keeper.rs 19-27), refuse what the lowering refuses, run the kind check when kinds are given (an empty
  vocabulary asks nothing, typecheck use_case.rs:147, unlike `lower`), and answer
  the steps of the rule's plan. It answers the first of `Refused`, then the first plan failure (including
  `Admission`) or `MissingEmit`, then `UnknownKind`
  (use_case.rs:120-152). For a query with observations the tip ran no plan lowering and no kind check and counted the
  older lowering's steps (use_case.rs:141-160); that lowering is deleted (ryoql decision 1), so `judge` lowers each
  observation as a bound input typed by its declared columns, hands the kind check empty vocabularies, and answers the
  typed checked step count (decision 11). It takes ryoql's `CheckedQuery`, so nothing is parsed twice. The
  `ValidateReport` (relations read,
  operators used, steps) is assembled by inbound/validate from `CheckedQuery` and this count, and the unknown word is
  placed there with ryoql's `locate` (decision 3).
Group rules by compatible module catalog. PackRule.ordinal is assigned before grouping and refusal.
Read each consumer’s tables and observations from its own PackRule.context. Expand producers before their observers.
Resolve (original producer ordinal, written output) in the same lowering. Share equal output steps once.
As each successful plan is appended, insert its position in Plan.indices. Resolve each selected rule by one lookup.
For logical.emit and rule_demands use the binding’s dense index in attempted slice order, zero for a single rule.
Keep WorkerRule.rule as load identity and WorkerRule.binding as map key. The caller retains binding order.
Original catalog inputs carry canonical relation and Catalog::number_of slot on PlanInput::Catalog or TreeInput.
Read catalog.columns in its borrowed declaration order. Retain ordinary scopes for every step, including ProjectOnly.
Normalize crossing columns across the entire shape in ordinal order, dropping only explicit false mask bits.
emitted(step) includes emits with readers. emit(rule) lends its written emit. bases(step) lends direct base occurrences
in written operand order, including catalog scope and node extent, hosted file columns, declarations and observations.

Before marking, LowerService computes reader adjacency from its injected OperatorCatalog::inputs over each typed
call. Save written_inputs before ordering operands by field. Steps lends calls(), readers(step) and shape(step).
A pass reads Select's shared items through items() and its predicate through expression(); the kind walk and cut use
the same readers. replace(step,call,inputs) preserves the output shape and updates both ends of changed edges before
the next pass. A replacement pass and cut can therefore inspect the actual graph.

A failed OperatorCatalog::shape at the admission schema request records UnplannedRule with PlanError::Admission,
preserving the OperatorFault, its shape and step/source context even with zero files. Programs retains other results
and maps this one to RuleRefusal::Plan. Lint validates only a refused rule to obtain its message (D3).
Judge resolves checked.named with every declared column kind including Span, takes kind attribution from root/linked
and retains the nested fragment trace and enclosing call span. Judge uses Description::vocabulary_of on the column;
for Closed(block), Terms::words_of and owner_of supply the ordered choices and owner. Use the projected column name
and article(column) for UnknownWord. Parse literal regexes only in judge, using regex-automata syntax and names_capture
over regex-syntax HIR. Record the first plan-only fault but continue independent typed checks. Return the first typed
refusal across statements before a saved planning failure, missing emit or unknown kind. Successful headings include
non-key projected columns in order even with zero rows.

Lower observers with their batch and read each producer output by ordinal from that lowering. Roll back a deferred
observer's tentative steps and retry it after recording the producers. Ignore failed producer outputs when a sibling
survives; no surviving output gives UnknownStep. Format unplanned lines in recording order with the query and
first-seen producer aliases. A single NotGiven retains the query wording.

### 5b. How it is built

`LowerService<E: LowerEnv>::new(compare: E::Compare, catalog: E::Catalog, description: E::Description, terms:
E::Terms, operators: E::Operators, passes: E::Passes,
partition: E::Partition, instruments: E::Instruments)`. Handed in: the comparisons the kind check needs, relations'
`Catalog` and operators' `OperatorCatalog` (the `shape` the typing and the cut read), the marking passes and the cut
(swappable seams, build 139's are `PassesService` and `PartitionService`) and the measuring adapter. Relations' catalog
and operators' shapes are those crates' interfaces (the domain pattern), so the service holds them
as type parameters through one environment (form B; concept 0.2.0 `service-shape`). The type parameters keep the call
static (no `dyn`); every method is crossed once per load, per rule, per call for each compatible load and target, or
per query. The listing
carries the impl line
(`impl<E: LowerEnv> Lower for LowerService<E>`, each collaborator bound `Send + Sync` for the trait's supertraits):
programs, the command line and the SDK name the impl.

### 5c. The cut

```text
/// Where a rule runs: per file only, cross-file only, or split with what crosses.
pub enum RuleCut { FileLocal, ProjectOnly, Split(Cut) }  @new
/// A split rule's per-step scopes, crossings and emit scope.
pub struct Cut { pub steps: Vec<StepScope>, pub crossing: Vec<Crossing>, pub emit: StepScope }  @new
/// One crossing input: its step, columns, key filters, row bound and subject scope.
pub struct Crossing { pub step: StepNumber, pub columns: ColumnSet, pub keys: Vec<CrossingKey>, pub bound: CrossingBound, pub subject: SubjectScope }  @new
/// Which rows of a crossing can be needed; at most one bound per input.
pub enum CrossingBound { All, KeyedBy { column: ColumnNumber, nodes: NodeDemand }, Reachable(NodeDemand), BelowAncestorDomain(StepNumber) }  @new
/// One literal equality a crossing row must meet.
pub struct CrossingKey { pub column: ColumnNumber, pub text: KeyBytes }  @new
/// The relations read as each file's own rows and the steps that are then per file.
pub struct FileSlice { pub relations: Vec<Relation>, pub steps: Vec<StepScope> }  @new
/// Whether a rule's held relations can be read per file.
pub enum RuleSlice { Sliced(FileSlice), Unsliced }  @new
```

 The draft's five `Option` fields are named choices:

- `Crossing.bound: CrossingBound` replaces `domain: Option<NodeDomain>`, `ancestor: Option<StepNumber>` and
  `reach: Option<NodeDemand>`. Each of the tip's three maps holds an input only when every cross-file reader of it is
  one operator form: selects with a key equality or descendant walks over it (`domains`, `walk_domains`), axes reading
  it as start rows or domain (`reach_domains`), ancestor axes over it as the edge relation (`ancestor_domains`), so at
  most one holds per input (argued from demand.rs, not tested); and the readers take `domains` before `reach`
  (pairs.rs:410, contribution.rs:100-103). `All` is "no bound proved: every row crosses". `KeyedBy.column` corrects
  the draft's `NodeDomain.step`: the tip's first value is the input column carrying the key (demand.rs:539-540,
  contribution.rs:102). `NodeDomain` is gone.
- `Crossing.subject: ryo_operators::SubjectScope` replaces `Option<ColumnNumber>`: `AdmittedBy(column)` when every
  reachable use keeps that file-subject column (the tip's `Use::File`), `AllRows` otherwise (`Use::Whole`,
  `Use::Unseen`;
  subject_scope.rs:8-13). Reconcile: this sheet first drafted its own `CrossingSubject { ByFile, Whole }`
  beside operators' `SubjectScope { AdmittedBy, AllRows }`, the same fact per crossing that
  `PreparedProgram::subject_scope`
  answers per node; one concept, one type, so the crossing holds operators' (this crate imports operators, never the
  reverse) and `plan` copies it onto the node unchanged.
- `PlannedRule.slice: RuleSlice` replaces `Option<FileSlice>`: `Sliced` when the held relations can be read as each
  file's own rows, `Unsliced` when not (the tip's `layout: None`, batch.rs:182-198).
**`RuleCut` has three cases, not two.** The tip's admission has three outcomes (batch.rs:155-160, 181, 202-204):
`scope_only` (every base project-held, hosted or `filesystem.file`: `closed`, no cut, the whole rule in the project
phase) is `ProjectOnly`; `!wide` (`closed == false`, no cut: the rule never enters the cross-file phase, gain 7) is
`FileLocal`; `wide` is `Split(Cut)`. The first draft's `Whole` was both of the first two, so a caller could not tell a
rule that leaves the cross-file phase from one that runs only there.
Each field against the tip's `Partition`: `steps` is `file_steps` (one value per step of the plan, indexed by
`StepNumber`, as operators' `StepScope`, main's word); `emit` is `local_emit`; `crossing` is one entry per element of
`inputs`, **sorted by step** (a lookup is a binary search where the tip used a `BTreeMap`), with `columns` its
`columns` entry (the columns cross-file readers read: a `Vec<bool>` today, operators' `ColumnSet` here), `keys` its
`filters` entry (the literal equalities one of which a crossing row must satisfy), and the three node maps the
tip keeps apart and reads apart (`ancestor_domains` at frontier.rs:37, 81, 117; `domains` then `reach` at pairs.rs:410
and contribution.rs:100-103), as the one choice `bound`: `KeyedBy` its `domains` entry (the key column
and the nodes it can need), `BelowAncestorDomain` its `ancestor_domains` entry, `Reachable` its `reach` entry, `All`
none of them (the field is `bound`), from
`let mut domains = super::session::demand::domains(exec, run, &local, &input_set);
@2a207464c:crates/ryo/crates/executor/src/finish/partition.rs:488`.
`NodeDemand` is demand.rs's `Nodes` (`Column`, `Children`, `Below`, `Above`, `Union`) numbered by plan steps.
`FileSlice` is `with_file_slice`'s answer (batch.rs:182-198): the project-held relations a rule reads as the
file's own rows and the steps that are then per file. It is `PlannedRule.slice` (`RuleSlice::Sliced`), so programs can
keep `layout` without
the partition functions, which stay private; asking the language whether it can answer that way stays project's.
Keys are bytes in the plan and are interned once at load by programs (the dictionary is symbols'), as the tip's
`bind` does per worker (`check_session.rs:667-669`); nothing compares them as bytes per row. Each rule's cut is computed
over that rule's own plan (`PlannedRule.steps`, its numbering; M9), as build 139 computes `Partition` per
program at admission (replay/batch.rs:149-204), so the work stays the sum of the rules' sizes as at the tip.
What the cut needs that the plan does not have today: each step's output kinds (the tip asks the executor,
`exec.schema(run, i)`). Under the draft it asks operators for the output shape of a call given its inputs' shapes, a
pure read with no execution: operators' `OperatorCatalog::shape(&OperatorCall, &[&Shape])`, added to its listing in
the review round for this (decision 1), the same `OperatorsItem::shape` its `plan` calls. Which relations are
project-wide comes from
`Catalog::scope_of` on plan's `R: Catalog`; which caller tables hold File cells, from the hosted relations handed to
`lower`; a
language-declared base's kinds, from `LowerRequest.declared`.
What stays with programs (not the plan): the admission's `file_cells`, `sliced_host` and `file_inventory` flags and
the `layout` decision, which read the request and the linked languages (`project::layout` asks a language whether it
can answer). `closed` is no longer a separate flag: it is `RuleCut::ProjectOnly` or `Split`; the slice `layout`
starts from is `PlannedRule.slice`.

### 5d. The types

- `Plan` is `FinishPlan` renamed (decision 2): `relations`, `rules`, `unplanned`; each `PlannedRule` holds its own
  `steps: Vec<OperatorCall>` (operators' one list, replacing `FinishStep`), the per-query `FinishPlan` build 139 splits
  out (lower.rs:202). The marks the passes write (`ProbeMark`, `CountMark`, `ExistsMark`, the pushed filter) live
  in operators' argument types (`SelectArguments`, `AxisArguments`), because the kernel reads them; the plan sets them.
- `PlannedRule` gains `cut`. `UnplannedRule` keeps the typed error in place of the sentence and of `ungiven`, both
  of which are made from it today:
  `PlanLoweringError::NotGiven(name) => Some(name.0.clone()),
  @2a207464c:crates/ryo/crates/query_language/src/domain/plan_lowering/expansion/service.rs:100`.
  The error is `PlanError` (`Unplanned(PlanLoweringError)` or `UnknownKind`), because the kind check runs in
  `lower`.
- `PlannedRule.rule`, `UnplannedRule.rule` and `ObservationProducer.rule` are `ryo_operators::RuleOrdinal`, not
  `RuleId`. Operators' `LogicalProgram::emit`, `FrontierPlace.rule` and `BoundObservationPlace.rule` and programs'
  `cut(RuleOrdinal)` and `RefusedRule.rule` all key a rule by ordinal, and programs' `Producer` (the same concept as
  `ObservationProducer`) names its rule by ordinal. `RuleId` stays on `PackRule` and as `RuleContext.parameters`' key.
  `PlannedRule` also gains `slice` (5c).
- `Plan.relations: Vec<PlanRelation>` is each `RelationInput`'s name, source (`RelationSource`: catalog, declared,
  hosted by its `HostedNumber`, observation by its `ObservationBindingId`) and `Shape`, so `logical` can declare every
  non-node input with `LogicalProgram::input` (operators refuses an undeclared one, `OperatorFault::Unbound`; decision
  15). Operators' `Base(RelationInput)` and
  `TreeInput.relation` carry numbers "as `plan` numbered it" (operators api.txt:68), and programs resolves each one
  once (`relation_named`, or a declared relation) for `RuleReads`. Without the table, no caller could say which
  relation a number names.
- `DeclaredShape { name, shape }` and `LowerRequest` are new (5a). Programs lends its merged declarations as this
same DeclaredShape slice.
- `PackPrograms`, `RuleContext`, `ContextTable`, `ContextObservation`, `ObservationProducer` are the tip's, with
  `ColumnName` the table's, `ObservationName` and `ParsedModules` ryoql's, `PlanConstant` operators', and
  `RuleContext.parameters` keyed by `RuleId`. `PackRule` carries role, original load ordinal and its own context.
  `RuleProgram` stays ryoql's (its api.txt).
- `RuleId` moves from `values::runs` (that module imports `ryo_language`, outbound, so it cannot be in domain).
- `StepCount` moves from `values::descriptions`, one type for plan's validate count and execute's step count (review
  B3), at execute's width `u64` (`values` had `usize`). `UnknownKind { word, languages }` is the executor's refusal
  fields, and its `Display` keeps the executor's text, which is also `unknown_message`'s:

  ```text
  Self::UnknownKind { word, languages } => write!(f, "kind `{word}` names no kind of {languages}"),  @2a207464c:crates/ryo/crates/executor/src/check_session/refusal.rs:42
  ```

- `PlanError` replaces the executor's string refusals for the lowering ("unplanned query {reason}", "missing query
  emit", `MissingParameter`) and keeper's `String`, with the same texts (review criterion 7: byte identity).
- `SharedSteps` stays private: it hash-conses each pack's steps once (`numbering::interned`), renumbers each rule's
  split plan (lower.rs:194-202), and is the merge inside `logical` (the tip's per-reader `ReaderPlan::append`,
  `check_session/shared.rs:52`, M9).
- `RuleCut` (review B1: programs names it) replaces `Option<Cut>` on `PlannedRule`. Its cases are `FileLocal`,
  `ProjectOnly` and `Split(Cut)` (5c), replacing the first draft's `Whole`. It is a named choice instead of an `Option`
  (and it answers the nominal-type worry of section 11).
- `RuleId` gets a private field and the SDK's maker and error with it (review B1 and SDK decision 5): `TryFrom<&str>`
  refusing blank text with `RuleIdSchemaError` ("a rule id is not blank"), `Display` and `AsRef<str>`; tip
  `sdk/resources/linter/lint/types.rs:21` and `schemas.rs:17, 29`. One `RuleId` instead of values' and the SDK's two.
- `KindVocabulary` (one language's kinds, fields and fixed names: tip `descriptions/types.rs:163`): programs' first
  draft named it `ryo_plan::KindVocabulary` and review B1 lists it under plan; but `KindVocabularies(pub
  Vec<KindVocabulary>)` goes to relations (review B1, decision 3), and plan above relations cannot define the element
  of a relations type. So it sits with `KindVocabularies` in relations; programs now names
  `ryo_relations::KindVocabulary` (needs relations: section 11).

### 5e. What stops being public

Listed by item in api.txt `# NO LONGER PUBLIC`: of the tip's 49, 16 carry over as types (9 of plan_lowering, 6 of
finish_plans, `Partition` as `Cut`); `lowered`/`mark_through`/`passed`/`PlanningStage` fold into `lower`; kind_check's
four functions go private (`names_kind` to operators, `located` to ryoql); `UnplannedReason` goes; `readers` goes
private; partition.rs's 8 functions go private (`with_file_slice`'s answer is `PlannedRule.slice`); lower.rs's 10 move
to ryoql (`PackTexts`, `parsed`), go private (`SharedPlanData`, `intern`) or are replaced (`query_parts`,
`query_batch`, `finish_plan`, `ReadPack`); `kinds::unknown` moves inside `lower`. The 158 other finish_plans items
are operators'. Main's 27 are not restored as they are.

Build 139 names this crate's moves read and what each becomes:

| Build 139 | Becomes |
|---|---|
| `TypecheckUseCase::typecheck_kinds` | `Lower::judge` (the plan half); inbound/validate the rest |
| `lowered(pack, PlanningStage::Expanded)` then `mark_through`, with `plan.rules.retain(..)` between | one `Lower::lower`, the retain as `RuleRole::Observed` |
| `FinishPlan { steps: Vec<FinishStep>, rules, unplanned }`; each query's `FinishPlan { steps: shared.finish(), .. }` | `Plan { relations, rules, unplanned, indices }`, each rule's `PlannedRule.steps` |
| `{ rule, reason: UnplannedReason(Box<str>), ungiven: Option<Box<str>> }` | `UnplannedRule { rule, reason: PlanError }` |
| `Refusal::UnknownKind { word, languages }` | `PlanError::UnknownKind(UnknownKind { word, languages })`, same text |
| `pub fn ryo_query_language::domain::kind_check::service::unknown_word(&FinishPlan, &KindVocabularies) -> Option<String>` | inside `lower` and `judge` (`KindVerdict`) |
| `Admission::{cut, closed}` | `PlannedRule.cut` (`RuleCut`); `closed` is `ProjectOnly` or `Split` |
| `Admission.layout` | stays with programs, starting from `PlannedRule.slice` |
| `Partition::{domains, ancestor_domains, reach}` | `Crossing.bound` (`KeyedBy`, `BelowAncestorDomain`, `Reachable`) |
| `Partition::filters` | `Crossing.keys` |
| `finish::session::demand::Nodes`, its `Column { step: usize, column: usize, tests: Vec<(usize, Vec<u8>)> }` | `NodeDemand`, `NodeDemand::Column { step, column, keys }` |
| `rows: Vec<Vec<Box<str>>>` (context table), `std::collections::BTreeMap<Box<str>, ryo_operators::PlanConstant>` (parameters) | `entries: Vec<ContextEntry>`; `BTreeMap<ParameterName, PlanConstant>` |
| `RuleId(pub Box<str>)` (values), `TryFrom<&str> for RuleId` (the SDK) | one `RuleId` with a private field, `TryFrom<WrittenText>`, `Display for RuleId` |

Sources of the merge and the split: `@2a207464c:crates/ryo/crates/executor/src/check_session/shared.rs:42-63` (the
merge `logical` takes), its append at `@2a207464c:crates/ryo/crates/executor/src/check_session/shared.rs:43`, and each
query's program written at load at `@2a207464c:crates/ryo/crates/executor/src/lower.rs:202`.

### 5f. Public interfaces side by side

| Side | Public items | Traits |
|---|---|---|
| main `f4ae3bd802` | 27 (+1 method): compile 5, values::plans 11, kind_check 10, `StepScope` | 1 (`CompileUseCase`); `CompileRulesUseCase` and `QueryLanguagePort` are programs' |
| tip `2a207464c` | 49 (+2): plan_lowering 15, kind_check 6, finish_plans 8, partition.rs 9, lower.rs 10, kinds.rs 1 | 0 |
| drafted | 212 listing lines: `Lower` (3 methods), the two seams and their values, the plan's types and the factories | 3 (`Lower`, `Passes`, `Partition`) |

### 5g. Domain pattern

Applied from `PATTERN.md`, the domain pattern and the plan half of spec.md. Every
listing line now names its concept directory and primitive file (`ryo_plan::lower::types::Plan` is
`src/lower/types.rs`) and `src/lib.rs` re-exports each item flat, so callers keep `ryo_plan::Plan`. Each change:

- **`LowerUseCase` -> `Lower`** (`src/lower/interface.rs`; V19, V36). A domain crate holds no `*UseCase`
  (import-directions,
  V28); a concept's interface is named for its directory with no kind suffix (kind-suffix 0.2.0) and may declare several
  methods (use-case-methods reaches use cases only). `lower`, `logical`, `judge` keep their names.
- **`LowerUseCaseImpl<C>` -> `LowerService<C, R, O>`**, `new(C, R, O)` (`src/lower/service.rs`; V44). The domain spec's
  `service-shape` wants collaborators as type parameters bounded by domain interfaces: `C: ryo_operators::Compare` (the
  kind check, as before), `R: ryo_relations::Catalog` (relations' 28 free functions are now its `Catalog` methods), `O:
  ryo_operators::OperatorCatalog` (the output `shape` of a call, read by typing and the cut; was `CatalogUseCase`).
- **`judge -> Result<JudgedQuery, PlanError>`** (was `Result<StepCount, PlanError>` with the precondition "never a
  `Deferred` observation"). ryoql's older lowering (18 modules, `Checked::{Deferred, Lowered}`) is deleted in the same
  landing, so plan's lowering is the one lowering: `JudgedQuery { steps: StepCount, headings: Vec<ColumnName> }`, the
  headings being the emit step's typed columns in order, what `Checked::Lowered.headings` gave `query run`. The
  precondition goes with `Deferred`.
- **`PlanError::Refused(ryo_ryoql::CheckError)`** (new, `src/lower/errors.rs`). A refusal that needs an input's columns
  (the older lowering's 26 kept texts and `ArgumentFault`'s 25 reasons, texts verbatim) is decided in plan and answered
  as ryoql's own `CheckError`, always `Located { origin, error: Type | Invalid }`, so validate and `query run` print it
  through the same `From<CheckError> for RefusedQuery`: same bytes. Only `judge` makes it: a lint load runs no typed
  check, and a rule with a typed fault that lowers runs, as build 139 (decision 9).
- **`PackRule.source: ryo_ryoql::QuerySourceId`** (new field): the rule's root source, the frame expansion's
  `SourceFrame` starts from. Expansion keeps a private `SourceFrame { source, trace }` and pushes the import and call
  site
  as it inlines a fragment, as ryoql's linker does; no span map crosses.
- **The private `typing` concept** (`src/typing/`; not listed: crate-private). `pub(crate) trait Typing { typed,
  contracted, emitted }` on `TypingService<'c, O: OperatorCatalog>`, run by `judge` only (decision 9).
  Each step expansion makes gets its `StepColumns` (name, kind, closed words) once, stored beside the numbered step, so
  a shared step is typed once. The refusals of spec.md section 7 are one
  `TypingError` (error-name: one enum per `errors.rs`) with `ArgumentFault` (25 reasons) a payload type in
  `typing/types.rs`.
- **`impl From<LocatedFault> for ryo_ryoql::CheckError`** (`src/typing/errors.rs`; the domain pattern). An
  `impl From<(QueryOrigin, TypingError)> for CheckError` cannot compile (a foreign trait for a foreign type
  over a tuple, which is not local) and names a bare tuple; `LocatedFault { origin: QueryOrigin, error: TypingError }`
  in `typing/types.rs` is local, so the impl is allowed by the orphan rule. It replaces ryoql's `unresolved`
  (typecheck service.rs:32-85). Not on the listing: `LocatedFault` is crate-private.
- **Argument reading stays in plan** (`expansion`: `given`, `operators`, `filters`), so each operator's arguments are
  read once and its argument-shape refusals (the G rows of spec.md section 7) are decided there; operators sits below
  ryoql and cannot name `Call` (decision 2).
- **`RuleId`'s `TryFrom<WrittenText>`** lives in its value file `src/lower/rule_id/value.rs` with `RuleIdSchemaError` in
  `src/lower/rule_id/errors.rs` (V73): a value's checked construction is its `value.rs`, not a `schemas.rs`.
- **Start-up.** A lint load runs no typed check (decision 9, owner D3): typing runs in `judge`, which lint asks only to
  word a rule lowering refused, so the lint path's start-up work is build 139's.
Types kept: every type of the listing; none renamed but the two above. Listing: 212 lines, 47 of them root
re-exports.

### 5s. System review

- `Crossing.subject: SubjectScope` (operators'; was `Option<ColumnNumber>`): the file-subject column of
  each cut input, at load (project P3, row 23).
- Numbering promised on `Plan`: `RelationInput(n)` reads `Plan.relations[n]`, across the request. Programs resolves each
  name to its per-language source once at load (`Programs::input`); the screen and cross_file map a `Crossing.step` to
  a node through `StepNodes` (needs screen, section 11).
- `ParameterName`: the plan review asked to move it down to plan; ryoql (below plan) names it in `PlanParameter`, so it
  goes one lower, to operators (`ryo_operators::ParameterName`), and `RuleContext.parameters` keys by it.

### 5t. Tastemaker and files

No bare primitive, `Option` or `Arc` is left in a public line (owner: "no public contracts have plain types").

- `judge` named `ryo_operators::StepCount` (moved to operators: one definition; `RunCounts` needs it); it is
  `JudgedQuery.steps` now.
- `ContextTable.entries: Vec<ContextEntry>` with `ContextEntry(pub Vec<ContextValue>)` and `opaque ContextValue with
paired String conversions`;
  `CrossingKey.text: KeyBytes` with `opaque KeyBytes made from and lending TextBytes` (V5).
- `RuleContext.parameters: BTreeMap<RuleId, BTreeMap<ryo_operators::ParameterName, PlanConstant>>` (`no-bare-keys`,
  V76).
- `RuleId` is made by `TryFrom<WrittenText>` (refuses blank text, `RuleIdSchemaError`); `AsRef<str>` goes (`Display`
  gives the text).
  Where that conversion is written (a `schemas.rs`, V73) is part of the pending layout.
- Rows V19, V36, V44 and V73 of tm-entries.md section 5.15 are resolved by the domain pattern (5g): `Lower` re-exported
  at the root, its three methods kept, `LowerService<E: LowerEnv>` (form B), `TryFrom` in `lower/rule_id/value.rs`.

**Files.** The concept tree (PATTERN.md; files named only by primitive; `idiomatic.arch/domain@0.1.0`):

```text
crates/ryo/crates/domain/idiomatic-sh-ryo-plan/src/
├── lib.rs                        # mod lines and the flat pub use of the listing
├── lower.rs                      # mod lines only
├── lower/                        # the public concept: lowering, merging, judging
│   ├── interface.rs              # pub trait Lower: Send + Sync { lower, logical, judge }
│   ├── service.rs                # LowerService<E>, new; LowerEnv { Compare, Catalog, Description, Terms, Operators, Passes, Partition, Instruments }; impl Lower: lower runs
│   │                             expand and mark each compatible batch, split emitting rules, then check kinds and partition each
│   │                             rule's plan; logical merges the given rules through SharedSteps
│   ├── service_test.rs           # the tests of the file beside it
│   ├── types.rs                  # LowerRequest, PackPrograms, PackRule, RuleContext, ContextObservation, ContextTable, ContextEntry, ContextValue,
│   │                             DeclaredShape, ObservationProducer, RuleRole, Plan, PlannedRule, UnplannedRule, RuleEmit,
│   │                             PlanEmit, EmitSubject, JudgedQuery, UnknownKind, WrittenText, PlanLoweringError
│   ├── constants.rs              # the capture separator "/"
│   ├── errors.rs                 # PlanError { MissingEmit, UnknownKind, Unplanned, Refused, UnplannedPack, Admission }
│   ├── step_nodes.rs             # mod lines only
│   ├── step_nodes/               # the (binding, local step) to node map logical hands over
│   │   ├── value.rs              # StepNodes (private slot lists, one per binding), node
│   │   └── value_test.rs         # the tests of the file beside it
│   ├── rule_id.rs                # mod lines only
│   └── rule_id/                  # the one rule id, checked when made
│       ├── value.rs              # RuleId: TryFrom<WrittenText>, Display
│       ├── value_test.rs         # the tests of the file beside it
│       └── errors.rs             # RuleIdSchemaError
├── expansion.rs                  # mod lines only
├── expansion/                    # crate-private: numbered, hash-consed steps and argument reading
│   ├── interface.rs              # pub(crate) trait Expansion { expand }: numbered, hash-consed steps; argument reading
│   │                             (given, operators, filters) with its faults; the SourceFrame each fragment instance pushes
│   ├── service.rs                # the lowering itself, argument faults included
│   ├── service_test.rs           # the tests of the file beside it
│   ├── types.rs                  # SourceFrame, SharedSteps (crate-private: append, finish; the one hash-consing, used by
│   │                             each pack's numbering, each rule's split and logical's merge)
│   ├── constants.rs              # MISSING_RETURNED_STEP (moved from ryoql's assembling)
│   ├── steps.rs                  # mod lines only
│   └── steps/                    # numbered calls and facts borrowed by the seams
│       ├── value.rs              # public Steps with private graph and provenance
│       └── value_test.rs         # direct readers, emitted steps and ordered bases
├── typing.rs                     # mod lines only
├── typing/                       # crate-private: each step's typed columns and the refusals that need them
│   ├── interface.rs              # pub(crate) trait Typing { typed, contracted, emitted }
│   ├── service.rs                # TypingService<'c, O: OperatorCatalog>
│   ├── service_test.rs           # the tests of the file beside it
│   ├── types.rs                  # StepColumns, TypedColumn, ColumnWords, StepLocality, WrittenStep, ContractSide,
│   │                             ArgumentFault (25 reasons), LocatedFault { origin, error }
│   └── errors.rs                 # TypingError (texts verbatim); impl From<LocatedFault> for ryo_ryoql::CheckError
├── passes.rs                     # mod lines only
├── passes/{interface.rs, service.rs, service_test.rs}             # pub trait Passes: Send + Sync { mark }; PassesService<I>, new(I): semijoins, counts, axes with pushdown, build 139's `mark_through`
├── kind_check.rs                 # mod lines only
├── kind_check/{interface.rs, service.rs, service_test.rs, types.rs}  # pub(crate) trait KindCheck { unknown }; KindVerdict
├── partition.rs                  # mod lines only
├── partition/{interface.rs, service.rs, service_test.rs, types.rs}   # pub trait Partition: Send + Sync { cut }; PartitionService<I>, new(I), origin, native_child;
│                                 types.rs: the public RuleCut, Cut, Crossing, CrossingBound, CrossingKey, KeyBytes,
│                                 NodeDemand, RuleSlice, FileSlice
├── partition/partitioned_rule.rs  # mod lines only
└── partition/partitioned_rule/   # each rule's ordinary scopes, cut and slice
    ├── value.rs                  # PartitionedRule with a public constructor
    └── value_test.rs             # preserves scopes for project-only rules
```

No nu-hex folder (`no-hex-folders`); no `dyn` (`static-domain-interfaces`); every interface without default bodies.

**Surface.** Owner: "the ONLY contracts that we should see are the use cases". api.txt has three sections: USE CASES
(`Lower`, everything it reaches, the two seams `Passes` and `Partition` with the values they name),
PORTS (none) and FACTORIES (`LowerService<E: LowerEnv>` with its eight members, `PassesService`, `PartitionService`).
PlanPoint and its conversion stay private under NO LONGER PUBLIC. LowerService takes one LowerEnv under FACTORIES.

**H4 consumer inventory.** Programs, execute, project, screen, lint, validate, the SDK and CLI import plan.
The following names are implicit at their call sites or appear only in a public signature.

| Items | Why the implementation needs to expose them |
|---|---|
| LowerRequest, PackRule, PlannedRule, UnplannedRule, PlanRelation, RelationSource | Programs builds the catalog group, then reads the successful plans and refusals. The query_batch call is at executor/src/check_session.rs:334. |
| ContextEntry, ContextValue, EmitSubject, PackAlias, UnplannedLine | Public table inputs, written emits and refusal payloads nest these values. Programs reads them through their containing types. |
| Cut, FileSlice, BindingSlice::FileSlice, RuleEmit, KeyBytes and bytes | Admission retains the actual cut and slice. Programs interns each borrowed crossing key; execute reads the written emit. |
| NotGiven, OperatorArgument, RelationArgument, UnknownFragment, UnknownParameter, UnknownStep, UnnamedColumn, Unread | Alternatives of the public PlanLoweringError carried by PlanError and UnplannedLine. |
| Passes::mark, Partition::cut, Steps::{calls, readers, replace, shape, emitted, emit, bases}, BaseUse, PartitionedRule::new | LowerEnv admits outside implementations. Marking reads emitted flags even for steps with readers (plan_lowering/readers/service.rs:21–32). Cutting needs actual catalog and host facts (replay/batch.rs:149–165). |
| StepNodes::{new, node} | Implementations of Lower::logical record the actual merged nodes in binding-local order. Callers read the binding-local mapping, as at check_session/shared.rs:43–58. |

Only plan emits PlanPoint. Keep its twelve variants and From conversion in lower/types.rs. Binding aliases come from
the caller’s numeric registry. The byte-order constructor has no consumer. StepNodes::new serves
both the production service and an independent Lower implementation.

### 5L. Leaks

Owner: "we also need to prove that language concepts and benchmark rules have no leaked into any of the ryo crates"; "we
dont want an engine built around rules we're benchmarking on". `checks/leaks.py` prints nothing over this crate's
listing, pages and every line its moves.tsv carries, read as the builder writes it (a row's `L<n> «old» -> «new»` and
`L<n> drop`).

- Restrict kind_column checks to Nodes; other kind columns carry catalog categories.
- Neutral fake languages and kinds in the kind tests (row 111); neutral rule ids in the doc examples (row 86); the
  prototype
  passes are cited by path in this sheet, not in the crate (row 37).

### 5T2. Tastemaker on the stubs

The stubs' Tastemaker results are in tm-assets/proof/stubs-specs.tsv.

- RuleIdSchemaError implements Display and Error. Blank displays "a rule id is not blank".

## 6. Proof it brings

| Proof | Source | Fate |
|---|---|---|
| `axes`, `counts`, `semijoins` (1 row each), `joins` (4 rows) | tip QL `plan_lowering/*/service_test.rs` | **carried**: they call the private passes, which stay in this crate |
| `vocabulary_test.rs` (2 tests: the checks and the plan know the same operator names) | tip QL `plan_lowering/operators/vocabulary_test.rs` | **restated**: with one `OperatorName` list in operators, they become "every operator ryoql's checks know lowers, and back", run here |
| typecheck's 3 success rows (they compare `steps`) | tip QL `typecheck/use_case_test.rs` | **restated** against `judge` |
| main's kind check, 20 rows | main `execution_domain/src/domain/kind_check/service_test.rs` | **restated** (against `lower`'s `Plan.unplanned` and `judge`; the plan type and the matcher change; the words and verdicts carry) |
| `RuleCut`'s three cases; an equal `Base` given one alias is one node, given two aliases two nodes | none | **MISSING**: one case each for `ProjectOnly` (bases all project-held or hosted), `FileLocal` and `Split`; planted bug: a scope-only rule answered `FileLocal` |
| main's `cutting` 6 rows (`a_relation_asked_for_one_column_is_cut_to_it` and siblings) and `planning` 2 rows | main QL `domain/{cutting, planning}` | **restated** against `Cut.crossing[].columns` and `Cut.steps`: the same properties on today's plan |
| main's compile seam (44 tests, 198 rows) and the other 12 passes (17 tests, 72 rows) | main QL | **not carried**: they assert main's optimizer, which is gone; the refusal rows among them are ryoql's to restate |
| the cut: per-step scope, crossing columns, crossing keys, node demand, the subtree-class case, a caller table read per file | none (partition.rs and demand.rs have 0 tests) | **MISSING**, and the largest gap: gains 7 and 1 rest on code no test holds. Planted bugs to catch: a step marked file-local that reads a cross-file input; a crossing column dropped that a reader reads; a key filter kept for an input one reader reads without it |
| the split per query: each rule's `PlannedRule.steps` are the steps its emit reaches, renumbered from 0 (a pack of several emitting rules), or the pack's whole plan (one emitting rule); no step is shared across incompatible catalog groups | none (`query_batch` and `finish_plan` have no test) | **MISSING**: rows `split_per_query`, `lower_once_per_catalog_group` |
| the merge: `logical` over several rules makes equal steps one node and answers `StepNodes` as `Bound.slots` does; over one rule it is that rule's program alone (gain 20) | none (`ReaderPlan` has no test) | **MISSING**: rows `logical_merges_equal_steps`, `step_numbers_map_to_nodes` |
| the service driven through fakes: `LowerService::<TestEnv>` over test fakes of `Compare`, `Catalog` and `OperatorCatalog` | none | **MISSING**: row `lower_through_fakes` |
| literal interning inside `lower` (one `Arc` per equal rows, condition, projection) | none | **MISSING** |
| `RuleRole::Observed` gives the same marks as today's retain | none | **MISSING**: one case per pass with a producer |

## 7. Perf gains it carries

From `contracts/perf-gains.tsv`, the rows whose crate column names `domain/plan`. Figures are the TSV's.

| Row | Gain (measured) | What in the draft keeps it |
|---|---|---|
| 1 | lowering moved in; partition indexes closed readers once (start-up 341.3 -> 317.9 ms) | `lower` takes every pack in one call, each compatible group lowered once; the cut is computed once per rule inside `lower`, over the rule's own plan `PlannedRule.steps`, keeping ceb2047110's one pass over closed readers (`partition.rs:355`), never per source or per file |
| 7 | file-local rules leave the cross-file phase (dagster 26.127 -> 22.124 CPU-s, 1,245.4 -> 477.0 MiB) | `PlannedRule.cut`: `RuleCut::FileLocal` says a rule never enters the cross-file phase, `ProjectOnly` that it runs only there (the first draft's `Whole` was both); `Crossing.columns` and `keys` say what leaves a file, decided at load. Release after the last reader is project's |
| 8 | pack lowered once per request (888 -> 586 M instructions) | `lower(LowerRequest { packs, .. })` once per load; each pack (a module catalog's queries, as `prepare_many` groups them) lowered once, then each rule given its step subset, renumbered, as `PlannedRule.steps` (`query_batch`, lower.rs:120-204) |
| 16 | scalar test pushed through an inner join into the scan (23.887 -> 23.267, flat) | `lower` always runs the `Axes` stage, whose `pushdown::mark` writes the pushed filter into the select's arguments (operators' `SelectArguments`) |
| 20 | one shared plan per reader (64.064 -> 52.952 CPU-s) | `Lower::logical(plan, rules, ..)`: the worker's rules merged through `SharedSteps` per call for each compatible load and target, as `ReaderPlan::append` merges them per worker (shared.rs:42-63), so equal steps of different rules are one node and a step result is reused by every rule in the file version; `StepNodes` is `Bound.slots`. The merge keys a step by the step alone, and a given `Base` by the alias its binding made (one per host table, `Rc<Table>`, and one per layout part, check_session/shared.rs:17-51), handed in as `WorkerRule.given` (decision 10) |
| 27 | rules as programs anchored at a node (lost: 17 to 43 times worse) | nothing: plans stay whole-file; the draft has no per-node anchoring |
| 35 | step summaries decide pairs (django 11.60 -> 9.10) | node identity of the program `logical` merges (`StepNodes`), so operators' per-node `StepSummary` is shared by every rule using the step; the plan offers no second description of rules |
| 23 | shared project populations; closed capture by subject (project 29.306 -> 3.565 for the subject half) | `Crossing.subject: ryo_operators::SubjectScope`, the file-subject column of each cut input, computed at load and read by operators' `PreparedProgram::subject_scope` (project carries the lever; plan and operators read it, perf-gains.tsv row 23) |
| 53 | findings-only kept cache (parked ba657e79b: fastapi 840 KB store, 301 ms one edit) | `RuleCut::FileLocal`: lint replays only rules `Programs::cut(rule)` proves file-local (perf-gains.tsv row 53); no room asked of this crate beyond the cut it already makes |
| 40 | Rust lowering replaces the Python chain (8.0 -> 0.093 CPU-s) | `lower` runs in process on parsed programs; no encoded or precompiled pack in any signature ("we aren't shipping rule packs") |
| 46 | crates/engine (lost) | its plan half is this crate (plan_lowering came from `engine`); its load/scan/project calls are programs', execute's and project's |

Not in the TSV but live and kept: literal rows, select predicates and projections interned across prepared programs
(ec4081a6bf, ba2550e397, f0b9db3b86, 71c6843dc0); no figure found. Kept by interning inside `lower`, so every rule's
steps share one Arc per equal literal.

Upgrade 2 measures fastapi lowering/admission against 544,088,380 Ir and zero-file expansion::lets against
272,001 calls. Record residual SharedSteps::append calls from the retained split. Upgrade 3 measures zero-file
start-up against 700,471,502 Ir. Python start-up on four benches and one-worker CPU must improve beyond noise;
hold TypeScript and Rust start-up and the Tastemaker check gain.

**Aim 3: which recorded changes would land inside this crate alone under the draft.** Alone: row 20 (the merge's
hash-consing is `logical`'s `SharedSteps`, M9), row 1's cut pass (one pass over closed readers, inside `lower`),
the lowering half of row 40, the literal interning commits (ec4081a6bf and the three after it), and the pushdown half
of row 16. Still crossing: row 16 (the select kernel must accept the pushed condition: operators' `SelectArguments`);
row 7 (the cut is here, release after the last reader is project's and execute's); row 8 (ryoql's parse, this
lowering, programs' load); row 35 (step identity here, `StepSummary` in operators, the screen); row 53 (cache, lint,
and this crate's cut); the observing-rule load cost (ryoql's `Arc`, `RuleRole::Observed` here, programs' producer ordinals).

## 8. Benchmarks that cover it

- benches/performance.rs registers lower, logical, judge, mark and cut at N and 4N. Construct the three services
  through new with InstrumentsOff. The bench target includes src/lib.rs at its root. Its private setup uses the
  crate-private expansion code to construct valid chains at both sizes before timing mark and cut. Compare both
  sizes under performance/plan. The benchmark owns its inputs.

- The lint images (`vec`, `vec_ts`, `vec_rust`, `tm`) measure it end to end: lowering is 95 to 98 ms of Python's 296 ms
  start-up (`ryo-poc-evidence:build/ports/stage2/discovery-inputs/review-performance.md:11`), and the dagster/fastapi
  CPU and memory cells carry gain 7.
- `build/one-engine/scripts/price-root-split.py:47` (evidence repo) buckets `ryo_query_language|plan_lowering|...|
  Admission|ReaderPlan|::lower|...|planning::service` as "lower". After the regroup it must match `ryo_plan` (and
  `ryo_ryoql` separately) or the start-up split goes blind.
- No stderr key or tracing event the gate reads is made here: the benchmarks sheet's stderr list
  (`HARNESS_STARTUP`, `UNANSWERED`, `ADMISSION_EPOCH`, `TM_ROUND_COUNTS`, benchmarks/sheet.md:293) is lint's and the
  harness's; the start-up split reads symbol names (`price-root-split.py`'s "lower" bucket, above).

## 9. Checks

IMPORTS: table, tree, symbols, relations, operators, ryoql, measure

CROSSED: per request

- symbols is imported because operators' `Compare::bind(Function, TextBytes)` takes `ryo_symbols::TextBytes`, which
  the kind check hands it before `BoundComparison::holds` per kind. tree is imported because `logical` builds
  `TreeInput.columns: &[ryo_table::ColumnNumber]` (ledger L21).
- Directions: all seven are below `plan` in the agreed order. Today's wrong-way edges and their fix: ryoql -> plan
  (kind_check, keeper.rs) goes because both move here; plan -> executor (lower.rs builds `finish::Plan` through
  `from_typed`) goes because `logical` hands operators' `LogicalProgram` up instead; plan -> `ryo_language` through
  `values::runs::RuleId` goes because `RuleId` moves here; plan -> `ryo_matching` (`names_kind`) goes to operators'
  `Compare`, handed in.
- No layout word: the cut speaks of steps, columns and keys, never of storage; `Crossing.columns` is a set of column
  numbers.
- Lower runs once per load; judge once per query; logical once per rule at load and once per call for each compatible
load and target.
  What programs reads of the plan per file
  (`Cut.steps[step]`, a binary search in `crossing`) is a plain
  index into data made at load. The table spike's lesson (a reader built per cell costs about 28 instructions each)
  cannot arise here: the table types this listing names are load-time data.
- `dyn`: none; `LowerService` is generic over the comparisons and both catalogs.
- Tastemaker: `fact-reads-through-lookup` must follow `plan_lowering` to its new path; `crate-plan` and `domain-plan`
  (`idiomatic.arch/domain@0.1.0`, tm-entries.md) entries are new; the `layer-order` sets name `idiomatic-sh-ryo-plan`.

## 10. Decisions for the owner              (each: the example from the code; why; what we get; my recommendation)

1. **Where the file/cross-file cut is decided.** Example: the tip computes it per program at admission over the
   executor's own numbering, evaluating each step's schema (`partition.rs:191`, `batch.rs:173, 203`); main's planner
   decided it and stored it in the plan (`plans/types.rs:38, 60`, `planning/service.rs:76, 184`). Why: gains 7 and 1
   (the largest memory gain on record) are the cut, it is a static fact of the plan, and today it has no test and
   lives in the 35,000-line proof of concept. What we get: the cut computed once when rules load, owned and tested
   with the plan, and `logical` able to give operators each node's `StepScope`. The cost: the plan must learn a call's
   output kinds without running it. **Recommend: the cut is the plan's (`PlannedRule.cut`), and operators exposes the
   output shape of a call from its inputs' shapes (a pure read) for it: `OperatorCatalog::shape`, now on operators'
   listing.**
   Accepted (owner: accept all picks for now): the plan decides at load which steps run per file and what crosses, with
   operators telling it a step's output columns without running it.
2. **Who owns the step type, and the plan's name.** Example: `FinishStep` (`finish_plans/types.rs:160`) is one of five
   operator lists, and plan_lowering's `operator_step` (`operators/service.rs:46`) is a sixth, a match over operator
   names building typed steps; operators' draft makes `OperatorCall` the one list and takes the argument types. Why:
   "one definition per operator". What we get: `Plan { steps: Vec<OperatorCall>, .. }`; the marks the passes write
   live in the argument types the kernels read. `FinishPlan` is the prototype's word ("finish") and becomes `Plan`
   (the executor's own `Plan`, `finish.rs:490`, goes with programs/execute). **Recommend: operators owns
   `OperatorCall` and its arguments; plan owns `Plan`, `PlannedRule`, `Cut`; reading a written call's arguments into
   an `OperatorCall` (today `operator_step` and `given/service.rs`) stays in plan (`expansion`, with its argument
   faults), the one reading.**
   Accepted (owner: accept all picks for now): operators own `OperatorCall` and its arguments; plan owns `Plan`,
   `PlannedRule`, `Cut` and reads a written call's arguments itself.
3. **Validate's plan half, and who builds the report.** Example: `typecheck_kinds` lowers through the running plan
   (keeper.rs:30) and runs `unknown_word` (use case line 148), returning a `ValidateReport` whose relations and
   operators come from the program, not the plan. Why: ryoql's decision 2 sends both methods here; but relations read
   and operators used are ryoql's facts (`CheckedQuery.reads`, `.operators`), and the unknown word's place is ryoql's
   `locate`. What we get: plan answers only what the plan knows (`judge -> StepCount`, `UnknownKind`); inbound/validate
   composes ryoql's check, plan's judge and ryoql's locate. The kind vocabularies (`values::descriptions`) need a
   domain home: proposed `relations` (a column's vocabulary is already the catalog's, `vocabulary_of`). **Recommend:
   `judge`
   as drafted; `ValidateReport` to inbound/validate; `KindVocabularies`, `KindWord`, `LanguageName`, `RelationName`,
   `HostedRelation` to relations.**
   Accepted (owner: accept all picks for now): plan answers only steps, headings or the refusal; inbound/validate
   assembles the `query validate` report.
4. **Plan shape downstream.** Example: today every rule becomes its own
   program (`query_parts` per rule, `query_batch`'s renumbered subset), and each worker merges the bound programs back
   into one plan per reader with `SharedSteps` (`shared.rs:52`). The first draft kept `rule_plan` and `SharedSteps`
   public "in this build"; the review calls that the half-way state the owner ruled out, and parked row 13 needs one
   frozen plan.
   Settled (mechanisms.md M9; owner: "take what we already learned and just put it into a sensible architecture"): each
   pack is lowered once and split per rule. Upgrade 2 builds the shared graph once per call for each compatible load
   and target.

5. **Which proof to restate.** Example: main's kind check (20 rows) and `cutting` (6 rows) test properties today's code
   still has and no tip test holds; main's compile seam (198 rows) tests an optimizer that is gone. Why: the cut has 0
   tests at the tip; the kind refusal's 5 tests (`kinds_test.rs`) are carried by domain/programs, and the kind check
   module itself has none. What we get: the cut's property proved again before the build moves it.
   **Recommend: restate the 20 kind rows and the 6+2 cut rows against `lower` (the kind check is inside it) and
   `Cut`, write the missing cut contract test of section 6, and record the compile seam as not carried.**
   Accepted (owner: accept all picks for now): main's 20 kind-check rows and 8 cut rows restated, plus a new test of the
   cut; main's optimizer tests recorded as not carried.
6. **Where operator knowledge in the cut lives.** Example: the tip's cut decides which columns of a crossing
   input its cross-file readers read by matching the reader's operator (select: the columns its conditions and items
   name; axis: `parent`, `child`; antijoin: its `right-on` keys; anything else: every column), partition.rs:373-433,
   and decides locality from join keys' kinds (`classify`, `keys_hold`). Section 1 says "which columns it reads" is
   operators'. Why it matters: a second list of per-operator facts is what decision 2 removes. Choices: (a) plan
   matches the typed `OperatorCall` variants it needs (three readers and the joins), as its passes already match
   select and axis; (b) operators adds a per-call read beside `OperatorCatalog::shape`, e.g. "the columns of input i
   this call reads", from each `OperatorsItem::needs`. What we get: (a) read the typed payload directly, and an operator
   change can need a plan change; (b) one more operators method, and the cut follows each operator's own `needs`.
   **Recommend (a), because the passes already need it.** Made (owner: make it now): **(a)**: plan matches the
   typed `OperatorCall` variants it needs (select, axis, antijoin, the joins); borrow the projection and predicate on
   the typed select.
7. The computed-column stop (spec.md section 7, row 22): **type computed columns and keep checking**; up to 694 mutant
   oracle rows change from accepted to refused.
   Accepted (owner: accept all picks for now): computed columns are typed and checking continues; up to 694
   mutant oracle rows change from accepted to refused.

8. **Review check A2 for a domain concept.** Example: `Lower`
   (`src/lower/interface.rs`) has three methods, `lower`, `logical` and `judge`, with three callers (programs at load,
   programs binding per call for each compatible load and target, validate per query). PATTERN.md section 2 permits a
   domain interface
   to hold the methods its callers need.
   Tastemaker's `use-case-methods` reaches nu-hex use cases only (tm-entries.md section 5.15 V36, fixed that way). Why:
   `lower` and
   `judge` share the one lowering (promise 4); three services over one lowering would share every private stage and
   hold it three times. What we get: the listing as it stands. **Recommend: A2 reads, for a
   domain
   crate, "one trait per concept, named for its directory, its methods the ones its callers ask for"; `Lower` keeps its
   three methods.** The other way: split `Lower` into `Lower`, `Logical` and `Judge` concepts, each with a service and
   an
   environment, and validate's factory bound changes to `Judge`.
   Accepted (owner: "sure whatever those look fine"): checklist A2 now reads, for a domain crate, "one trait per
   concept, named for its directory, its methods the ones its callers ask for"; `Lower` keeps its three methods
   (`lower`, `logical`, `judge`).
9. **A lint load and the typed checks (owner decision D3).** Example: build 139's lint path lowers through
   `plan_lowering` only (`lower.rs:4-10, :141, :208`) and runs the typed checks only to word a rule already refused
   (`sdk/src/resources/linter/lint/session/entry.rs:173-203`, `rule_error` -> `validate`). Made (owner: "3. not
   following"; the code's way): a lint load only LOWERS each rule. The full typed checks run only for a rule that
   lowering already refused, to produce its message, as build 139. A rule with a typed fault that lowers still runs.
   `ryo query validate` always runs the full check.
10. **The call-wide merge's key.** Example: `let slot = self.steps.append(step, slots);
    @2a207464c:crates/ryo/crates/executor/src/check_session/shared.rs:52`, after `append` renames each given `Base` to
    the alias `add` made (shared.rs:17-51). Made (the code's way, review finding 5): `logical` keys each step by the
    step alone and a given `Base` by `WorkerRule.given`'s alias; a merged node's scope is `PerFile` when any given rule
    runs the step per file, `CrossFile` otherwise; PlannedRule.scopes keeps each step's ordinary locality.
11. **`judge` on a query with observations.** Example: typecheck use_case.rs:141-160 runs no plan lowering and no kind
    check and counts the older lowering's steps. Made (a reading of the code under ryoql decision 1, Settled): each
    observation is a bound input typed by its declared columns, no kind check (empty vocabularies), and the answer is
    the historical typed checked step count or its deferred error on the unified walk.
12. **How the kind check matches a word.** Example: `let matching = MatchingUseCaseImpl::new();
    @2a207464c:crates/ryo/crates/query_language/src/domain/kind_check/service.rs:116`, a matcher per call. Made (the
    code's way, review finding 10): per rule, each pattern bound through `Compare::bind` when asked and tested with
    `BoundComparison::holds` per kind; nothing kept across rules.
13. **An observing rule's pack with an unplanned rule.** Example: lower.rs:100 aliases producers `producer {i}` and
    :211-216 joins "unplanned {alias} {reason}" lines. Made (the code's way, review finding 8, ledger L27): the `Emits`
    rule is unplanned with `PlanError::UnplannedPack`; failures are recorded in retry order; a single `NotGiven` is
    `PlanError::Unplanned(NotGiven)`.
14. **What the two seams' values carry.** Example: build 139's cut reads the run and the catalog (batch.rs:150-204,
    partition.rs:191, demand.rs:485-495). Made (structure, review findings 1 and 2): `Steps` carries every fact the cut
    reads, so `cut` needs nothing else and Steps exposes calls, readers, shape, emitted, emit, bases and replace;
    `PartitionedRule::new(RuleCut, RuleSlice, scopes)` lets a cut written elsewhere answer.
15. **Where each relation input's source and shape live.** Example: `exec.schema(run, i)` and `native_of` read the
    run (partition.rs:191, finish.rs:603-611). Made (structure, ledger L21 and L62, review findings 3 and 4):
    `Plan.relations: Vec<PlanRelation>`, so `logical` declares each reached non-node input; tree inputs through
    `Catalog::tree_reading`; the cut's `origin` (demand.rs:191-298) and `native_child` (:485-495) move into
    `partition/service.rs`.

16. **Lowering and admission at load.** Accepted, owner D7: "because we had many forks of perf gians we want the
    best of all" and "i thought we were aligning on moving the speed upgrades in right off the bat". Lower observers
    with the batch, partition from retained shapes and merge the bindings before spread
    per compatible load and target, including unclaimed.

17. **D8: self-contained tests.** Accepted. Owner D8: "we should just assume that contract is correct and we're just
    running that crate". Plan has no Cargo features and exports no test code. Private service tests cover LowerService,
    PassesService and PartitionService. Tests and probes mock imported traits locally, including Instruments.

## 11. Not checked

- Needs other sheets (the adversarial review, "Needs other sheets"). **operators:** `OperatorCatalog::inputs`
  (operators decision 16) gives a call's input steps, so the plan's hash-consing, reach, cut and kind check (today
  `finish_plans::service::{inputs, extend_inputs}` and `SharedSteps::append`'s match over every variant) need no sixth
  operator list; build 139 has no renumbering of a call's steps in operators. Also a bound form of `Compare`, so a
  word's regex is compiled once.
  **programs:** call `lower(LowerRequest)` once with every pack; call `logical` in the continuation form; read
  `RuleCut::{FileLocal, ProjectOnly, Split}` and `PlannedRule.slice`; take `DeclaredShape` and `ObservationProducer`
  for its linked shapes and producers; map `PlanError` to `RuleRefusal`; intern the cut's keys at load; take
  `ParameterName` down to plan. **project:** the `RuleCut` names. **ryoql:** a declared parameter's kind, typed, for
  `judge`.
- Quotes: all `@rev:path:line` quotes in this sheet were re-checked by script (count in the final line of this
  section). Inline `path:line` references in prose (`tastemaker.toml` lines, `partition.rs:355`, `finish.rs:490`,
  `use_case.rs:148`, lower.rs and keeper.rs line ranges, `review-performance.md:11`, `price-root-split.py:47`) were read
  by hand once and not script-checked.
- The cut's move: whether every base relation's column kinds are known from `ryo_relations` without the linked
  languages (the tip's admission declares bases through `session::named::Catalog::from_readers`, i.e. from the
  languages); whether `with_file_slice` and the subtree-class case (`demand::local_class`) need anything only the
  executor has; how `ancestor_domains` and `reach` map onto `NodeDemand` (I read demand.rs's heads, not its bodies).
  Checked: (1) a relation of the `ryo_relations` catalog has its kinds there; only a language-declared file relation
  needs the languages (`Catalog::from_readers` takes `FileSource::declarations` and refuses one naming a catalog
  relation, `@2a207464c:crates/ryo/crates/executor/src/check_session/named.rs:11-30`), which load has through programs'
  `LinkedLanguage` (mechanisms.md M10). (2) `with_file_slice`
  (`@2a207464c:crates/ryo/crates/executor/src/finish/partition.rs:8-34`, called at `check_session/replay/batch.rs:195`)
  reads the held project relations' kinds and the request's hosted tables (names, whether they hold files), so it
  depends on the call's host declarations, the question the landing gate measured on build 139; `local_class` reads the
  plan's steps and `relation_named` only (`@2a207464c:crates/ryo/crates/executor/src/finish/session/demand.rs:11-30`).
  (3) demand.rs touches the run only for `run.supplier` (provider or not, :487) and `run.texts`/`run.sym` (a column
  test's literal as a word, :243, :447): `ancestor_domains` is `CrossingBound::BelowAncestorDomain`, `reach_domains` is
  `Reachable(NodeDemand)`, a column test's literal is `NodeDemand::Column.keys`.
- That every operator's output shape follows from its inputs' shapes alone (operators' `OperatorCatalog::shape`): the
  tip's `Exec::schema` also reads the run for host and observation schemas; not checked arm by arm. Host shapes
  come from `LowerRequest.hosted` and declared bases from `declared`. An observation's kinds follow from its producer's
  plan, which is in the same lowering (not checked).
- Not an open item: `Cut.steps` indexes the
  rule's own plan, as build 139's per-program `Partition` does.
- That `logical` belongs here rather than in programs: operators' listing says "the program the `plan` crate writes";
  The plan gives `from_typed` to programs. The programs sheet does not exist yet.
- `StepNumber`, `PlanConstant`, `ColumnSet`, `StepScope`, `LogicalProgram`, `Compare` are named from operators'
  listing; `StepNumber` was added there in the review round (B1). Needs domain/relations: `RelationName`,
  `HostedRelation`, `NodeExtent`, `KindVocabularies`, `KindVocabulary`, `KindWord`, `LanguageName` on its listing
  (review B1; `KindVocabulary` beside `KindVocabularies`, 5d). Needs application/execute: import `ryo_plan::StepCount`
  (`u64`) instead of its own (review B3). Needs edges/sdk: `RuleId` and `RuleIdSchemaError` are now on this listing.
- `judge` needs each declared parameter's kind to make placeholders (keeper.rs:33 calls ryoql's crate-private
  `parameter_kind_named`); whether `WrittenProgram` exposes the kind typed is not checked. Checked: `judge` takes
  `&ryo_ryoql::CheckedQuery` (plan api.txt:31), whose `parameters: Vec<PlanParameter { name, kind: ParameterType }>`
  carries each declared kind typed (ryoql api.txt:101, :110), so no crate-private `parameter_kind_named` call is needed.
- Whether `RuleRole::Observed` gives exactly today's marks (the retain happens after `Expanded`; I argued, not tested).
  Checked: read: the marks read only `step_uses`: each step's readers over all of `plan.steps` and `emitted`, set from
  `plan.rules`' written emits
  (`@2a207464c:crates/ryo/crates/query_language/src/domain/plan_lowering/readers/service.rs:21` to :34); build 139
  retains the asked rule just before `mark_through` (`@2a207464c:crates/ryo/crates/executor/src/lower.rs:218-219`), and
  the retain removes rules, never steps. So `lower` counting `emitted` from `RuleRole::Emits` rules only gives exactly
  today's marks; the row in section 6 ("one case per pass with a producer") is the test that holds it.
- Programs keeps owned StepNodes alongside the prepared result for the call. Screen and project map a binding and
  local crossing step to the merged node. Execute reads a given base at its Supplied address.
- Main's `compile_rules`, `rule_compilation` and `QueryLanguagePort` were read only enough to give them to programs.
- Main's caller counts for the frontier/scope are file counts of a name pattern, not call graphs.
- No `tm check` on a skeleton of the draft; the nominal-type rules may object to `Box<[u8]>`,
  `Vec<Vec<Box<str>>>` in `ContextTable` (carried from the tip) and `BTreeMap<Box<str>, ..>` in `RuleContext`.
- Build 133 was not cited: plan_lowering existed there (in `engine`) and exists at the tip.
- Perf figures are the TSV's; nothing was measured.
- Quote check: 86 of 86 `@rev:path:line` quotes in this sheet match `git show` exactly (script); the `@new`
  lines are drafts. api.txt carries tags, not quotes.

## Reconciled with other crates

Applied to this crate from the other crates' "Needs other crates" lists. Where a line above says otherwise, this section
holds; api.txt carries each change.

- Its moves.tsv row 110 (check_session/shared.rs 1-41, 64-84) is programs' claim now (destination `bind/service.rs`,
  M8); plan keeps 42-63 (`logical`). The plan names the vocabulary ryoql lists (`WrittenProgram` .. `Linking`,
  `ParsedModules::fragments`, `From<QueryView> for QuerySourceId`, `QueryOrigin { source_id, span, trace: QueryTrace }`)
  where its moved plan_lowering reads them, and its `SourceFrame` makes the trace with
  `QueryTrace::from(Vec<QueryTraceSite>)` (ryoql's item 2). It builds each operators' argument struct by its listed
  fields, the expressions as `PlanExpression`/`ExpressionColumn`, the shared values by `From`, and binds and tests
  through `BoundComparison::holds` (operators' item 3). Plan tests its own located refusals on checked inputs.

Validate maps Refused to the typed diagnostic. Programs carries Admission as RuleRefusal::Plan and retains
MissingEmit, UnknownKind, Unplanned, UnplannedPack and Refused through their typed refusal paths.
Edges compose LowerService::new(compare,catalog,description,terms,operators,passes,partition,kit).
P38 covers plan. Benchmarks owns the per-rule compile and case times in bench-verify.

## Profiling

The locked spec is spec.md section 9 (PATTERN.md section 9).

Takes the kit: `LowerService::new`, `PassesService::new`, `PartitionService::new`; the passes and the cut are injected
into `LowerService` through `LowerEnv::Passes`, `LowerEnv::Partition` (N52) (api.txt). Points: one `<Crate>Point` enum
on the listing with `From<..> for PointName`:

- `plan.lower` (`Lower`)
- `plan.lower.pack` (`LowerPack`)
- `plan.expansion` (`Expansion`)
- `plan.typing` (`Typing`)
- `plan.passes.uses` (`PassUses`)
- `plan.passes.semijoins` (`PassSemijoins`)
- `plan.passes.counts` (`PassCounts`)
- `plan.passes.axes` (`PassAxes`)
- `plan.partition` (`Partition`)
- `plan.kind_check` (`KindCheck`)
- `plan.logical` (`Logical`)
- `plan.judge` (`Judge`)

Lower records ACCEPTED or REFUSED once per emitting rule. Judge records one outcome per call, even at zero steps.

No point here (one line per place: per cell, per row, per element or per token; measured out of process by crate):

- Step numbering (hash-consing one step): none: per-element
- A column's use, asked per step and column: none: per-element
- One word against the vocabularies: none: per-element
- One step appended to the merged program: none: per-element

Swappable parts injected through `new`: The marking passes (semijoins, counts, axes with pushdown); The cut: each rule's
file and cross-file split, crossings, slice.
