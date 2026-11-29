# domain/operators
DESCRIBE DROPPED 29 Nov (owner: "crate? delete both."; bead ryo-fmx3.1.13.23.4.131): `OperatorCatalog::describe`, `OperatorDescription`, `Purpose`, `FieldDescription`, `FieldName`, `FieldRequirement`, `OptionLine`, `Example` and each OperatorsItem's `describe` go (their readers were describe and ryoql's grammar description); `operators`, `shape`, `name`, `word`, `find` stay. Sections below that name them are the record.
STATUS: drafted (28 Nov 2026; bead ryo-fmx3.1.13.23.4.6; reviewed, not agreed)
Domain pattern (28 Nov): four concepts behind interfaces (`Prepare`, `Run`, `OperatorCatalog`, `Compare`) with their `<Dir>Service`s, `OperatorCall::name` and `OperatorName::{word, find}` moved onto `OperatorCatalog`, five values, every file named by primitive (sections 5u, 5t).
Revised after review.md (28 Nov): defines `StepNumber`, `Purpose` and the description types (B1), drops `FixedWords` and names `TextId` (B2), keeps `OperatorName::Join` as a written name, closes `FileBuffers`' internals behind `run` (C), adds the ledger fates (D), re-checks section 7 row by row against perf-gains.tsv and adds the aim-3 list.
Adversarial review (28 Nov): six blocking gaps fixed in place (store reachable from `FileBuffers`, fill split from `facts`, every input made before its kernel, input shapes declared to `plan`, the spike's per-cell and per-write costs barred, the screen's summary given main's `RowFailure` and row 21's bound tests), `CompareUseCase` binds once, and decision 6 (`roots`) raised; lines changed are marked "(ADV)" here and "ADV 28 Nov" in api.txt; see adversarial-review.md.
System review (28 Nov): the accessors other sheets were blocked on are listed (`PhysicalPlan::call`/`inputs` for the screen and row 35, `refused`/`rule_demands` for programs, `subject` + `PlanInputs::subjects` for row 23, `PlanInputs::phase` for the cross-file frame, `FileBuffers::counts` outside `profile`, `OperatorName::word`/`named`), `ParameterName` moved here, `PlanInputs::Rows` renamed `Input`; the PM's question on fix 3 (inputs made before the kernel) is answered in 5s.
Owner (28 Nov, no Option): the four public `Option`s are teased apart in 5d (`find -> OperatorLookup`,
`RunPhase::AfterLastFile(AdmittedSubjects)`, `subject_scope -> SubjectScope`, `node_kind -> OperatorName`).

Revisions: MAIN = `f4ae3bd802` (release 0.2.0, live). TIP = `2a207464c` (perf branch, build 139). B133 = `f0219b3b3`.
Every quote is one line of the repository at that revision, then two spaces and `@rev:path:line`. Read through
`git -C /workspaces/idiomatic-public-benchmark show|grep|ls-tree|log|diff` only. Lines naming a `ryo_table` type are
UNPROVEN until `domain/table/spike.md` records a pass.

## 1. Owns
What each query operator means: its name, its typed arguments, its output columns, what it needs of its inputs, and
the kernel that computes it, together with the expressions and functions a `where` or `extend` holds.
(One thing: "what an operator call means". The functions are inside it because a function means nothing outside the
expression of an operator call; the owner chose "functions in operators", 28 Nov.) [changed: REVIEW 29 Nov: H1: the step
ledger (`profile/`, M46) is the cost of running a call, keyed by the operator's name: it records what a call costs and
says nothing else; whether it belongs here is owner question 9 of section 10, because it writes a file (D3)] [superseded: RECHECK 29 Nov: H1: the ledger is dropped (PROFILING 29 Nov, O2), so Owns is the one thing above; a call's cost is measured at the injected kit's points, which the crate does not own]

## 2. On main (f4ae3bd802)
**Where.** The crate `crates/ryo/crates/operators` (package `idiomatic-sh-ryo-operators`, library `ryo_operators`):
461 files, 39,729 Rust lines with tests, 18,599 outside `*_test*`, `tests/`, `fixtures` and `cases.rs` files (by
file name), 166 `#[test]`. It depends on `language`, `matching`, `derived`, `relations`, `values` (its `Cargo.toml`).
The operators it means are values' typed plan enum, one dispatch to a kernel lowering:
```
pub enum Operation {  @f4ae3bd802:crates/ryo/crates/values/src/domain/plans/types.rs:65
        Operation::Select {  @f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/service/lowering/service.rs:53
pub enum QueryOperator {  @f4ae3bd802:crates/ryo/crates/values/src/domain/query_operators/types.rs:24
```
`Operation` has 27 variants, `QueryOperator` 26, `OperationKind` 27 (the 27 are the 26 plus `Hosted`). There is no
text dispatch on main: `lowering/service.rs` (323 lines) matches `Operation` once into 18 `Lowering` kinds.

**The contract, word for word.** Two use cases, unchanged at B133 (`git diff f4ae3bd802 f0219b3b3` on the four
contract files is empty):
```
pub trait PlanUseCase: Sync {  @f4ae3bd802:crates/ryo/crates/operators/src/inbound/use_cases/plan/interface.rs:39
    fn plan(&self, program: &LogicalProgram<'_>) -> Result<PhysicalPlan, PortableOperatorFault>;  @f4ae3bd802:crates/ryo/crates/operators/src/inbound/use_cases/plan/interface.rs:45
pub trait RunUseCase: Sync {  @f4ae3bd802:crates/ryo/crates/operators/src/inbound/use_cases/run/interface.rs:32
    fn run(  @f4ae3bd802:crates/ryo/crates/operators/src/inbound/use_cases/run/interface.rs:39
        plan: &PhysicalPlan,  @f4ae3bd802:crates/ryo/crates/operators/src/inbound/use_cases/run/interface.rs:41
        node: PlanNodeId,  @f4ae3bd802:crates/ryo/crates/operators/src/inbound/use_cases/run/interface.rs:42
        buffers: &mut FileBuffers,  @f4ae3bd802:crates/ryo/crates/operators/src/inbound/use_cases/run/interface.rs:43
        inputs: &dyn PlanInputs,  @f4ae3bd802:crates/ryo/crates/operators/src/inbound/use_cases/run/interface.rs:44
        resources: &mut dyn Resources,  @f4ae3bd802:crates/ryo/crates/operators/src/inbound/use_cases/run/interface.rs:45
    ) -> Result<(), PortableOperatorFault>;  @f4ae3bd802:crates/ryo/crates/operators/src/inbound/use_cases/run/interface.rs:46
```
The doc of `run`: "Makes one node's rows for the open file, running only the pipelines it needs; its rows are then in
`buffers`." (`run/interface.rs:7`). So main's `run` is already a pull: the caller names a node, `run` makes only what
that node reads. What the caller hands in:
```
pub trait PlanInputs {  @f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types.rs:128
    fn facts(&self, relation: Relation) -> FactRows<'_>;  @f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types.rs:130
    fn roots(&self, root: PlanNodeId) -> Candidates<'_>;  @f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types.rs:132
    fn frontier(&self, place: FrontierPlace) -> HeldRows<'_>;  @f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types.rs:134
    fn observation(&self, place: BoundObservationPlace) -> HeldRows<'_>;  @f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types.rs:136
    fn hosted(&self, relation: HostedNumber) -> HeldRows<'_>;  @f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types.rs:138
pub trait Resources {  @f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types.rs:142
    fn texts(&self) -> Texts<'_>;  @f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types.rs:144
    fn intern(&mut self, text: CellText<'_>) -> Value;  @f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types.rs:146
    fn mint(&mut self, text: CellText<'_>) -> Value;  @f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types.rs:148
    fn source(&self) -> OpenFileBytes<'_>;  @f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types.rs:150
    fn tree(&self) -> &Elements;  @f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types.rs:152
pub struct PlanNodeId(pub u32);  @f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types.rs:45
    pub operation: &'p Operation,  @f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types.rs:97
    Materialized(&'b Table),  @f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types.rs:110
pub struct LogicalProgram<'p> {  @f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types/logical_program/value.rs:18
pub struct PhysicalPlan {  @f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types/physical_plan/value.rs:16
pub struct FileBuffers {  @f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types/file_buffers/value.rs:31
    pub fn rows(&self, node: PlanNodeId) -> NodeRows<'_> {  @f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types/file_buffers/value.rs:155
    pub fn retain(&mut self, node: PlanNodeId, mut keep: impl FnMut(&[Value]) -> PredicateOutcome) {  @f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types/file_buffers/value.rs:196
```
`Resources::render` is at `types.rs:158-161` (multi-line). The layout words in this contract: `Value` (the 16-byte
tagged cell), `Table` (row-major `Vec<Value>`), `ColumnsView` inside `FactRows::Lent`, `&[Value]` in `retain`,
`Elements` (language's tree). `PhysicalPlan` on main has two private fields (`nodes`, `indexes`), B133 six.

**The fault type.** 20 variants; two name other crates:
```
pub enum PortableOperatorFault {  @f4ae3bd802:crates/ryo/crates/operators/src/domain/contract/types.rs:26
    Derived(ryo_derived::domain::fault::types::DerivedFault),  @f4ae3bd802:crates/ryo/crates/operators/src/domain/contract/types.rs:69
    Pattern(ryo_matching::inbound::use_cases::matching::errors::MatchingError),  @f4ae3bd802:crates/ryo/crates/operators/src/domain/contract/types.rs:76
```

**The kernel collection.** 21 items in `domain/physical_plan/collections/kernels`: components, directed_walk,
distinct, extend, filter, group, hash_index, lookup, ordered_match, ordered_walk, probe, probe_right, project,
queued_walk, reach, render, scan_bound, scan_facts, scan_node, scan_roots, text_map. Four plan-time rewrites
(existence_probe, keyed_select, ordered_existence, tree_probe). Seven comparison families (affix, equality,
float_text, glob, membership, numeric, ordering). B133 adds kernels partition and pointer_chase and rewrites
band_existence, base_probe, facts_right, group_keys, partitioned_select, pointer_chase, seeded_closure (23 and 11).

**Traits.** 12 `pub trait` (CaptureOutput, ComparisonsItem, `sealed::Sealed`, PatternSemantics, PlanInputs, Resources,
TextRowDriver, TableRowOutput, WordOutput, PlanUseCase, RunUseCase, MatchingPort) and the 4 `pub(crate)` ones:
```
pub(crate) trait KernelsItem {  @f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/collections/kernels/interface.rs:6
pub(crate) trait RewritesItem {  @f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/collections/rewrites/interface.rs:7
pub(crate) trait KeptRoom {  @f4ae3bd802:crates/ryo/crates/operators/src/domain/kept_room/types.rs:14
pub(crate) trait Poolable: Default {  @f4ae3bd802:crates/ryo/crates/operators/src/domain/kept_room/types.rs:79
```
`KernelsItem`'s module is declared `#[cfg(test)]` (`kernels.rs:10-11`): on main the kernel collection's trait exists
only in test builds; the dispatch is the `Lowering` match. Matching came in through a sealed port and an outbound port:
```
pub trait PatternSemantics: sealed::Sealed {  @f4ae3bd802:crates/ryo/crates/operators/src/domain/patterns/types.rs:40
pub trait MatchingPort: Send + Sync {  @f4ae3bd802:crates/ryo/crates/operators/src/outbound/matching/interface.rs:9
pub trait ComparisonsItem {  @f4ae3bd802:crates/ryo/crates/operators/src/domain/comparing/collections/comparisons/interface.rs:9
```
Functions on main are a domain module of this crate (6 text makers; the 8 flag makers are `Test` variants):
```
pub fn apply(function: Function, arguments: &[MadeText], made: &mut MadeText) {  @f4ae3bd802:crates/ryo/crates/operators/src/domain/functions/service.rs:10
pub enum Function {  @f4ae3bd802:crates/ryo/crates/values/src/domain/plan_parts/types.rs:231
pub enum Test {  @f4ae3bd802:crates/ryo/crates/values/src/domain/plan_parts/types.rs:152
```

**Public items.** 168 lines declaring a `pub` item outside test, fixture and case files (grep; reachability not
computed); per module in api.txt's `# NO LONGER PUBLIC`.

**Implementors and constructors.** `PlanUseCaseImpl`, `RunUseCaseImpl` in this crate:
```
    pub const fn new() -> Self {  @f4ae3bd802:crates/ryo/crates/operators/src/inbound/use_cases/plan/use_case.rs:14
    pub fn new(matching: Arc<dyn MatchingPort>) -> Self {  @f4ae3bd802:crates/ryo/crates/operators/src/inbound/use_cases/run/use_case.rs:28
```
**Callers.** One port over the two calls, in `execution_runtime`, and its one adapter (`OperatorsUseCaseAdapter`):
```
pub trait OperatorsPort: Send + Sync + std::fmt::Debug {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/operators/interface.rs:19
    let plan = operators.plan(build.program()).map_err(portable_fault)?;  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/file_pass/service.rs:205
        .run(physical(&pass.program), node, buffers, inputs, resources)  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/file_pass/service/nodes/service.rs:292
impl PlanInputs for PassInputs<'_, '_, '_> {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/file_pass/service.rs:261
impl Resources for PassResources<'_> {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/file_pass/service.rs:296
```
plus the project pass (`project_pass/service/inputs/service.rs:31, 67`). Files naming `ryo_operators` outside the
crate: execution_runtime 35, execution_domain 32, core 11, execution 9, sdk 3, cli 4 (Cargo.toml, `src`, 2 tests),
tastemaker.toml and one spec. Composition at the edges: `cli/src/resources/query/run/composition.rs:83`, core fixtures.

**Proof.** 166 `#[test]`; 126 files holding `CaseName(` rows, 541 such lines (by `grep -c`): `inbound/use_cases/run`
27 files / 171 rows, physical-plan internals 48 / 136 (collections 25/60, types 20/62, service_test 3/14), comparison
families 7 / 70, the rest one file per domain module. Two acceptance features, two scenarios each:
```
    Scenario: a program whose nodes read only earlier nodes is planned  @f4ae3bd802:crates/ryo/crates/operators/src/inbound/use_cases/plan/acceptance.feature:6
    Scenario: a node that reads a later node is refused  @f4ae3bd802:crates/ryo/crates/operators/src/inbound/use_cases/plan/acceptance.feature:12
    Scenario: a select of a relation answers the rows that hold  @f4ae3bd802:crates/ryo/crates/operators/src/inbound/use_cases/run/acceptance.feature:6
    Scenario: a relation the facts refuse is never empty rows  @f4ae3bd802:crates/ryo/crates/operators/src/inbound/use_cases/run/acceptance.feature:12
        "allocation::operators::allocations_do_not_grow_with_rows_or_the_graph",  @f4ae3bd802:crates/ryo/crates/operators/tests/allocation.rs:19
```
8 `compile_fail` doctest lines (kernels and lowering unreachable; an implementor must supply `plan` and `run`). Benches
`kernels` and `graphs` (section 8). B133: 173 `#[test]`, 132 files / 578 `CaseName(` lines.

**Tastemaker entries on it** (main `crates/ryo/tastemaker.toml`): lines 34-35 (internal-package and sibling
allowlists: relations, values, matching, language, derived), 44 (`no-default-trait-methods` on the contract files), 72
(`operator-meaning-once` over `physical_plan/service.rs` and `lowering/service.rs`), 75 (`driver-implementers`: "a
second, engine-side execution path cannot return"), 89 (`allocation-test` template on `tests/allocation.rs`), 116
`crate-operators`, 117 `nu-hex-operators`.

## 3. On the perf branch (2a207464c)
**Where.** No operators crate (`git ls-tree` at the tip: absent). The concept is inside the proof-of-concept crate
`executor` (`crates/ryo/crates/executor`), with no contract: `finish.rs` (4,388 lines) and 41 files of
`executor/src/finish/`, plus `pair_summary.rs` (1,892) for screening; argument and expression types in
`values/src/domain/finish_plans`; function and kernel cores in `values/src/domain/{functions, rank, words, cycles}`;
descriptions in `execution_domain/src/domain/{describing, operator}`; regex and globs in `matching`.

**The interface actually called.** Not a trait: the run's `Exec` methods, a switch on the step's name as text:
```
pub struct Exec<'p> {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:1220
    pub fn eval(&mut self, f: &mut File<'_>, run: &mut Run, p: &mut dyn Provider, node: usize) -> R<Rc<Table>> {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:1876
    pub fn step(&mut self, f: &mut File<'_>, run: &mut Run, p: &mut dyn Provider, node: usize) -> R<Table> {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:2041
            other => Err(format!("operator {other} not in the step set").into()),  @2a207464c:crates/ryo/crates/executor/src/finish.rs:2433
        let t = exec.eval(frame, run, facts, slots[*node])?;  @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:430
```
`eval(node)` is the same shape as main's `run(node)`: the driver asks for each emitted node; `eval` → `res` →
`make_` pulls producers through `self.eval(..)` inside kernels, memoised per file (`File::memo`), and answers early:
`known_empty` (`finish.rs:1735`), the frame's gate ("a step over an empty input answers its shared empty table before
any set-up", `:1739`), views never made whole (`Res::View`), keyed pulls (`Exec::probe`, `:1785`), a closure never
made whole (`Exec::lazy`, `:1957`). The map is: `Exec` = prepared per-request state + per-worker caches; `File` =
per-file buffers; `Run` = the dictionary, regexes, globs, paths; `Provider` = the inputs (fill, render).

**The name lists, five of them, and where they disagree.**
```
pub enum QueryOperator {  @2a207464c:crates/ryo/crates/values/src/domain/query_operators/types.rs:24
pub const OPERATORS: [QueryOperator; 34] = [  @2a207464c:crates/ryo/crates/values/src/domain/query_operators/constants.rs:14
operation_kinds! {  @2a207464c:crates/ryo/crates/values/src/domain/query_operators/types.rs:120
pub enum FinishStep {  @2a207464c:crates/ryo/crates/values/src/domain/finish_plans/types.rs:160
    Unlisted(UnlistedArguments),  @2a207464c:crates/ryo/crates/values/src/domain/finish_plans/types.rs:214
pub fn visit_slots<'a>(step: &'a FinishStep, mut visit: impl FnMut(&'a str, usize)) -> &'a str {  @2a207464c:crates/ryo/crates/executor/src/finish/plan_load.rs:96
pub fn parameters(step: &FinishStep) -> Args {  @2a207464c:crates/ryo/crates/executor/src/finish/plan_load.rs:275
pub enum Op {  @2a207464c:crates/ryo/crates/executor/src/finish/frame.rs:9
```
- `QueryOperator` 34. `OperationKind` 31: lacks GroupMin, GroupMax, Order, Prefixes, SubtreeClass; has GroupBound and
  Hosted, which `QueryOperator` lacks. `FinishStep` 27 = 25 operators + `Base` + `Unlisted`: Join, Intersection,
  Difference, GroupDigest, Words, Rank, Cycles, Order, Worklist have no variant (9), and all but Join reach the
  executor as `Unlisted` text. The executor's text names (`Exec::step`, `Exec::schema`) are the 34 minus Join plus
  Base. `frame::Op` names 9 (`Select, Union, Antijoin, Extend, Base, Rows, Closure, Follow, GroupCount`, `Other`),
  matched from text at `frame.rs:44-52`.
- **The tip has typed steps and un-types them.** `PNode::op()` turns the typed `FinishStep` back into a `&str`
  through `visit_slots` (`plan_load.rs:215`), and `args()` turns its typed arguments into a text-keyed
  `BTreeMap<String, Param>` (`parameters`, memoised per node, `plan_load.rs:271`), which kernels read as
  `a["keys"]`, `a["from"]`.
- The same 34 names again: `Exec::schema` (output columns) and `pair_summary::Builder::step` (screening; it matches
  `FinishStep` variants, typed, and the `Unlisted` "order" by text at `:1600`):
```
    pub fn schema(&mut self, run: &mut Run, node: usize) -> R<Rc<Schema>> {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:1348
            other => return Err(format!("operator {other} not in the step set").into()),  @2a207464c:crates/ryo/crates/executor/src/finish.rs:1580
    pub fn step<'a>(  @2a207464c:crates/ryo/crates/executor/src/pair_summary.rs:1335
```
- **Three second paths behind environment switches** ("one path" is not held): union and antijoin are dispatched in
  `body` before `step`, and select has an old path:
```
            frame::Op::Union if !sw!("VEC_OLD_UNION") => return union_kernel::whole(self, f, run, p, node),  @2a207464c:crates/ryo/crates/executor/src/finish.rs:1981
            frame::Op::Antijoin if !sw!("VEC_OLD_ANTIJOIN") => return antijoin_kernel::whole(self, f, run, p, node),  @2a207464c:crates/ryo/crates/executor/src/finish.rs:1982
        if sw!("VEC_OLD_SELECT") {  @2a207464c:crates/ryo/crates/executor/src/finish/select_kernel.rs:444
```

**The 34 names of `Exec::step`** (X = `executor/src/finish`; ".cols lines" = lines matching `\.cols\b` in the arm or
kernel file; helpers = the `Table` methods used; MAIN = the `Operation` arm in main's `lowering/service.rs` and the
`Lowering` it makes, or "none"):

| # | Name | Kernel at the tip | .cols lines / helpers | MAIN counterpart |
|---|---|---|---|---|
| 1 | base | `finish.rs:2047` → `Exec::base` 2468-2490, `fill_len::fill_or_empty` | 0 / `copy`, `push_row` | none as an operator: `PlanInput::Relation` → scan_facts / scan_node |
| 2 | select | `:2048` (and `body` → `select_entry`, empty_sel.rs:174) → `select_k` X/select_kernel.rs:443 (1,174 lines) with band, keyed, view_*, cold_*; old `Exec::select` 2559-3006 | 16 in select_kernel.rs | `:53` Filter (+ rewrites keyed_select, existence_probe, tree_probe) |
| 3 | union | `:2049-2059` inline (only under `VEC_OLD_UNION`); live: X/union_kernel.rs:97 `whole` | 1 / `col`, `copy`; kernel 3 | `:93` set → Distinct |
| 4 | intersection | `:2060-2064` → X/set_ops.rs:6 `select_rows` | 0 / —; file 3 | `:94` set → Probe |
| 5 | difference | same as 4 | same | `:95` set → Probe |
| 6 | group-digest | `:2065-2070` → X/set_ops.rs:37 `digest` | 0 / — | `:207` Group |
| 7 | antijoin | `:2071` → `Exec::antijoin` 2491-2544 (only under `VEC_OLD_ANTIJOIN`); live: X/antijoin_kernel.rs:70 | 6; kernel 9 | `:96` set → Probe |
| 8 | extend | `:2072-2089` inline | 0 / `copy`, `push_const_col` | `:65` Extend |
| 9 | project | `:2090-2107` inline | 1 / `col`, `push_row` | `:59` Project |
| 10 | axis | `:2108` → `Exec::axis` 3007, `axis_over` 3075-3204, X/walk.rs | 2; walk.rs 4 | `:220` Axis |
| 11 | group-count | `:2109-2145` inline; `Exec::counted` 2003 (band) | 2 / `col`, `push_row` | `:99` Group |
| 12 | group-min | `:2146-2180` inline | 4 / `col`, `push_row`, `row` | none |
| 13 | group-max | same as 12 | same | none |
| 14 | cycles | `:2181-2186` → X/populations.rs:9 `cyclic` | 0 / `col`; file 4 | `:303` Components |
| 15 | rank | `:2187-2192` → X/populations.rs:36 `ranked` | 0 / — | `:109` TextMap(Rank) |
| 16 | closure | `:2193-2206` over `Exec::lazy` 1957 | 0 / `push_row` | `:211` Reach |
| 17 | follow | `:2207-2251` inline | 4 / `col`, `push_row` | none |
| 18 | ordered-match | `:2252` → `Exec::ordered` 3205-3315 | 6 | `:161` OrderedMatch |
| 19 | as-of | same as 18 (`as_of = true`) | 6 | none |
| 20 | span-between | `:2253-2267` inline | 2 / `col`, `copy` | `:125` TextMap |
| 21 | span-bounds | `:2268-2277` inline | 2 / `col`, `copy` | `:158` TextMap |
| 22 | words | `:2278-2284` → X/words.rs:14 `write` | 0 / `col`; file 1 | `:122` TextMap(Words) |
| 23 | source-matches | `:2285` → `Exec::source_matches` 3316-3398 | 2 | `:128` TextMap |
| 24 | replace | `:2286-2303` inline, `run.re` (the `regex` crate) | 2 / `col`, `copy` | `:112` TextMap |
| 25 | capture | `:2304-2320` → X/capture.rs:155 `write` | 0 / `col`; file 3 | `:106` TextMap(Capture) |
| 26 | group-ordinal | `:2321-2351` inline | 3 / `col`, `push_row`, `row` | none |
| 27 | render-syntax | `:2352-2366` inline, `p.render` once per row | 1 / `col`, `push_row`, `row` | `:179` Render (batched) |
| 28 | subtree-class | `:2367` → X/tree_class.rs:17 | file 5 | none |
| 29 | prefixes | `:2368` → X/prefixes.rs:12 | file 3 | none |
| 30 | order | `:2369` → X/ordering.rs:130 | file 5 | none |
| 31 | fits-rendered | `:2370-2398` inline | 2 / `col`, `push_row`, `row` | `:146` TextMap |
| 32 | rows | `:2399-2417` inline | 2 / `push_row` | `:311` ScanBound |
| 33 | worklist | `:2418-2425` → X/worklist.rs:94 `trace` | 0; file 8 | `:272` Worklist |
| 34 | ordered-dfs | `:2426-2432` → X/ordered_dfs.rs:33 `walked` | 0; file 9 | `:253` OrderedWalk |

Main has two arms with no tip name: `Join` (`:69`, `:183`; the tip lowers joins into select sources) and `Hosted`
(`:318`, ScanBound; the tip reads hosts through `base`, `Supplier::Host`). Eight tip operators have no main
counterpart (group-min, group-max, follow, as-of, group-ordinal, subtree-class, prefixes, order).

**Expressions and functions.** The compiled expression, its evaluator per row, and a per-row text dispatch of 14
functions; an unknown name answers `false` and is refused only after the emit:
```
pub enum E {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:1126
pub fn eval(run: &mut Run, f: &File<'_>, srcs: &[Src], cur: &[u32], e: &E) -> V {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:4106
pub fn call(run: &mut Run, name: &str, vs: &[V]) -> V {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:4180
            run.missing.insert(name.to_owned());  @2a207464c:crates/ryo/crates/executor/src/finish.rs:4273
            return Err(format!("unimplemented functions {:?}", run.missing).into());  @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:432
pub struct FunctionName(pub Box<str>);  @2a207464c:crates/ryo/crates/values/src/domain/finish_plans/expressions/types.rs:110
pub enum PlanExpression {  @2a207464c:crates/ryo/crates/values/src/domain/finish_plans/expressions/types.rs:19
```
The 14: matches, starts_with, ends_with, pascal, camel, snake, kebab, lower, concat, glob_any, natural_lt,
integer_successor, float_text_gte, numeric_gte (`finish.rs:4183-4275`); the case makers call main's old
`functions::apply`, moved to `values` (`ryo_values::domain::functions::service::apply`, `:4191`). The hot forms are
compiled once and cached per interned word (perf rows 21, 22):
```
pub enum TextTest {  @2a207464c:crates/ryo/crates/executor/src/finish/symbol_predicate.rs:93
    pub fn answer(&self, id: u32, test: impl FnOnce() -> bool) -> bool {  @2a207464c:crates/ryo/crates/executor/src/finish/symbol_predicate.rs:43
    pub fn re(&mut self, p: &str) -> Result<Rc<Bound<Rc<regex::bytes::Regex>>>, crate::check_session::refusal::Refusal> {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:386
```
`symbol_predicate.rs` (212 lines): `Bound<T>` keeps a per-symbol answer bitmap in pages of 512 symbols;
`PreparedGlob` wraps `CompiledTextGlobs`; `SymbolSet` binds a word list once. `glob_pattern.rs` (41 lines) turns a
glob into a regex (used by select and by `pair_summary`).

**Which of matching's 11 methods the operators need** (`MatchingUseCase`, `matching/.../interface.rs:10`; callers at
the tip outside `matching`, tests excluded):

| Method | Callers at the tip | Fate in the draft |
|---|---|---|
| `compile_regex`, `matches_regex` | ryoql's kind check only (`kind_check/service.rs:117, 128`); the executor uses the `regex` crate directly (`finish.rs:386`, `pair_summary/regexes.rs`) | regex compile and search: private to this crate (Function::Matches, replace, source-matches, capture); the kind check calls `CompareUseCase::holds` |
| `visit_regex_matches`, `visit_regex_captures` | none at the tip (on main: operators' `MatchingPort` for source-matches and capture) | private to source-matches and capture |
| `compile_text_globs`, `matches_text_globs`, `matches_text_glob` | executor `plan_select.rs:148`, `symbol_predicate.rs:163`, `finish.rs:4236`, `pair_checks.rs:498`, `pair_summary/regexes.rs:28, 83`; ryoql `kind_check/service.rs:122` | the glob comparison: private to `Function::GlobAny`; screening and the kind check reach it through this crate |
| `compile_globs`, `parse_glob`, `match_globs` | execution's globset adapter only (`adapter.rs:38, 44, 52`) | path globs: to `outbound/corpus` (not this sheet) |
```
pub trait MatchingUseCase {  @2a207464c:crates/ryo/crates/matching/src/inbound/use_cases/matching/interface.rs:10
    let regex = (test == Test::Matches).then(|| matching.compile_regex(RegexSource(word)));  @2a207464c:crates/ryo/crates/query_language/src/domain/kind_check/service.rs:117
            let matched = MatchingUseCaseImpl::new().matches_text_glob(GlobPattern(&String::from_utf8_lossy(&g)), SearchText(&subject));  @2a207464c:crates/ryo/crates/executor/src/finish.rs:4236
```
The executor builds `MatchingUseCaseImpl::new()` inside kernels (per call), not through an injected port.

**Descriptions.** `execution_domain/src/domain/operator/constants.rs:17` `describe(operator) -> OperatorDescription`,
behind:
```
pub trait MetadataUseCase {  @2a207464c:crates/ryo/crates/execution/src/inbound/use_cases/metadata/interface.rs:11
```
(2 methods at the tip; on main the same trait had 23 methods, `operators` and `describe` at `:132, :134`.)

**Callers.** `Exec::step` is called only by `Exec::body` (`finish.rs:1998`); `Exec::eval` by `finish/session.rs`,
`session/demand.rs`, and `Exec::new` in `check_session.rs:673, 990`, `replay/batch.rs:172, 783`,
`replay/closed_workers.rs:273`, `frontier.rs:294`. Nothing outside the executor names a kernel; the SDK and the
benches reach the session.

**Proof.** No test is about an operator as an operator. Executor: 49 `#[test]` in 21 files; the closest are
`finish.rs:4377` (a language not covering embedded content reads the own tree) and `filter_order.rs:70`. Values:
`functions/service_test.rs` (11 case rows, `:17-77`), `rank/service_test.rs` (3), `words/service_test.rs` (3);
`execution`'s metadata test (`use_case_test.rs:95`, counts the 34). Matching: 5 `#[test]`. The real proof at the tip
is end to end: Ruff parity 412/413 on three repositories, cases 12,770/13,167, Oxlint 2,644/2,687, Clippy
1,015/1,015 (PLAN section 3, check-in figures).

**Tastemaker entries.** `operator-meaning-once` (tip `tastemaker.toml:69`) no longer includes any path the executor
has: the text switch is unwatched. `crate-executor` (`:105`). No `crate-operators`, `nu-hex-operators`,
`allocation-test` or `driver-implementers`.

## 4. What changed between them
| Change | Commit / measurement | Lost that should not have been? |
|---|---|---|
| A second engine grew outside the contract: `finish.rs` and kernels, first as a bench (`engine/benches/vec`, then `languages/python/benchmarks/vec`), in `executor` since `f2869d1f74` (26 Nov) | perf rows 40-48; Django 36.0 → 19.9 (row 46) | no: the speed is real; its place is the fault |
| Kernel cores (cycles, functions, rank, words) moved from operators to `values` so the executor could share them | `60bbd5537c` (26 Nov) | the functions left their concept |
| The old interpreter and the operators engine deleted | `fc94354b0c` (26 Nov) | yes: the contract |
| `physical_plan`, `distinct_rows`, `scan_rows` deleted "with their only callers" | `ad4af428fb` (27 Nov) | yes |
| The operators and derived crates deleted ("nothing outside them used them"); the metadata use case made the catalog | `c46607e439` (27 Nov) | yes: the two calls, the 166 tests, 126 case-table files, 2 features, the allocation test, the 2 benches, 6 Tastemaker entries |
| Eight operators added (group-min, group-max, follow, as-of, group-ordinal, subtree-class, prefixes, order) | Ruff/Oxlint parity work | not lost: they have kernels at the tip and no definition anywhere |
| Nine operators lost their typed arguments (pass as `Unlisted`) | — | yes: main typed seven of them |
| Functions became a per-row text dispatch; regex compiled by the `regex` crate directly | perf rows 21, 22 bound the hot forms once | the typed `Function`/`Test` |
| Matching's contract kept, honoured for globs only; operators' `MatchingPort` gone | `c46607e439` | the port is not missed (owner: "we do not colocate by mechanism") |

The owner's sentence that settles it: "the new paths were proofs of concept that were meant to sit behind the
contracts" (27 Nov).

## 5. The drafted public interface
The listing is `api.txt` beside this sheet: 260 listing lines (72 `[main]`, 65 `[perf]`, 86 `[changed]`, 37 `[new]`; (ADV) after the adversarial review)
and the `# NO LONGER PUBLIC` section. Counts: main 168 `pub` item lines; tip about 450 in the executor plus 189 in
values (method in api.txt); draft 249 listing lines, of which about 40 are traits, use-case methods, structs or enums a
caller names and the rest are variants, fields and argument types (review section C: about 115 of them are the
program vocabulary `plan` writes, needed). This part explains every changed or new line.

### 5a. The claim it starts from, checked
Appendix A §3.4 drafts the two calls generic over `S: TablePort`, `PlanInputs<S>` and `Resources` with a
`symbols()` accessor, an `OperatorsItem` collection and `Demand`. Checked against the code: (1) main's contract equals
B133's (the appendix's `[133]` tags are `[main]` here); (2) main's `run` is already a pull by node, so the draft
keeps it rather than a push of inputs (trap 10.5 #4 holds only against `run(step, inputs, out)`, which nobody
proposes now); (3) `OperatorsItem` cannot carry `screening(arguments) -> Screening` as the appendix says, because the
tip's screening `Builder` is language-aware (`Builder { vocab, language, .. }`, `pair_summary.rs:240-256`); only the
operator's part (gate and column lineage) moves here; (4) `tree()` belongs in `PlanInputs` (appendix agrees), and
`Resources::source`, `render` stay.

### 5b. The two calls
```
pub fn ryo_operators::Prepare::prepare(&self, &LogicalProgram<'_>, &mut impl Intern) -> Result<PreparedProgram, OperatorFault>  @new
pub fn ryo_operators::Run::run<S: Tables>(&self, &PreparedProgram, PlanNodeId, &mut FileBuffers<S>, &mut impl PlanInputs, &mut impl Resources) -> Result<(), OperatorFault>  (ADV) @new
```
- `plan` gains the dictionary because the gains that matter most here are "bound once when rules load": literal
  globs compiled once (row 21), symbol tests bound once (22), equijoins bound at plan load (30), filters compiled at
  plan load (32), per-node data flat at plan load (41). On the tip these happen lazily on first use inside `Exec`
  (`ksel_prep`, `schemas`, `union_preps`, `antijoin_preps`, all `Rc`), which is why a prepared program cannot be
  shared by workers (426 `Rc` sites; ten-worker prep 1.637 s against 0.351 s). In the draft `plan` does all of it,
  once per request, and `PreparedProgram` is `Send + Sync`. The answer caches of bound tests (`Bound::answer` pages)
  are mutable, so they live in `FileBuffers` (per worker), keyed by the plan's test number.
- (ADV) `run` keeps main's five arguments and main's meaning: make `node`'s rows for the open file, pulling only what
  it reads. Pulling happens BETWEEN kernels, not inside one: `run` makes a node's producers depth first before the
  node's kernel starts, the gate input first and the `Gate` re-checked after each, so a gate that is empty still
  answers before any set-up (the 263,799 selects that answer nothing stop there). The tip pulls inside kernels
  (`self.eval`, `Exec::probe` :1785, `Exec::lazy` :1957) because its tables are `Rc`; here `FileBuffers<S>` owns the
  store and the tables; under the first table listing `TablePort::read(&'t self, ..)` borrowed the store, and a lent
  fact's reader borrows `&inputs` while `fill` needs `&mut inputs`, so a kernel holding a reader could not make a
  producer or fill a relation. (The table listing's revision, 28 Nov, makes a reader borrow only the table and the
  table a shared handle, which would allow node pulls inside a kernel again; relation fills still cannot.) One rule
  for both: inputs are made before the kernel. The tip's in-kernel pulls become reads of inputs already made: a keyed read is an index over a made input
  (kept per file in `FileBuffers`), a closure's made form is its adjacency (never its rows unless emitted), a view is [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M7): withdrawn: `run` evaluates as build 139's `Exec::eval`: a kernel pulls a producer it reads (`self.eval`, `Exec::lazy`), the keyed antijoin probes the right side by the left's distinct keys (`Exec::probe`, finish.rs:1785-1796), and a relation is filled on first read through `PlanInputs::fill` (the per-file cache, interior mutability as the tip's `Lazy`); the table revision (a reader borrows the table, a table is a shared handle) allows it; "inputs made before the kernel" is a later perf iteration]
  read in place. A relation input is filled (`PlanInputs::fill`, once per relation per file) before the first kernel
  that reads it, which is why `inputs` is `&mut`. `S` is fixed at compile time; `PlanInputs` and `Resources` are
  `impl` (generics), never `dyn`; neither use case is object-safe, and every holder is generic.
- (ADV) What `run` returns: nothing but a fault. The rows are in `FileBuffers` and read with `rows(node) ->
  NodeRows<'_, S>`: `Materialized` is the store's reader (`S::Reader<'b>`), `Empty` is a node that answered nothing
  (no table made, the tip's `empty_rc`), `Absent` a node not run. That is main's shape with the layout taken out.
  Rows stay until `ended()` (the tip's `File::memo`). The caller reaches the worker's store through
  `FileBuffers::store()` (a reader borrows the table, not the store, in the table listing's revision) and takes it back with
  `into_store()` (execute's `close`). [changed: REVIEW 29 Nov: as listed now: `run(&self, &PreparedProgram, PlanNodeId,
  &mut FileBuffers<S>, &mut impl PlanInputs<S>, &mut impl Resources)` on `Run<S>` (DI 28 Nov); `into_store` is gone (the store
  ends with the buffers); `ended()` is public (execute ends each file); the fill takes the buffers, not the store
  (`PlanInputs::fill(&mut self, RelationInput, &Demand, &mut FileBuffers<S>)`, C2), and its implementer writes the filled
  relation through `FileBuffers::store()`; `store()` stays the one lend of the worker's store, to the buffers' owner (owner
  question 10 of section 10)] [changed: PICKS 29 Nov (owner, 29 Nov: "that should be DI'd in"; operators 5.10): `store()` is pub(crate); the implementer writes through the buffers' `prepare`/`write`, and the owner reads, packs and releases through `read`, `answers`, `pack`, `population`, `release`]
- Crossing: `plan` once per request; `run` once per emitted node per file (the driver's `exec.eval` per emit today).
  No kernel, cell or row crosses.

### 5c. One definition per operator: the collection behind the two calls (crate-internal)
`OperatorCall` is the one list; each variant is one directory `src/operator_catalog/collections/operators/<name>/` holding everything about
that operator, behind a crate-internal trait (the shape is fixed so two builders build the same thing):
```
pub(crate) trait OperatorsItem {                                       @new
    type Arguments;                       // the typed arguments (the OperatorCall variant's payload)
    const NAME: OperatorName;
    fn shape(arguments: &Self::Arguments, inputs: &[&Shape]) -> Result<Shape, OperatorFault>;   // today Exec::schema
    fn needs(arguments: &Self::Arguments, wanted: &Demand) -> Vec<Demand>;   // what it needs of each input
    fn gate(arguments: &Self::Arguments) -> Gate;                       // today frame.rs gate + screening pass-through
    fn summary(arguments: &Self::Arguments, inputs: &[&StepSummary]) -> StepSummary;   // today Builder::step's arm
    fn prepare<C: Compare>(arguments: &Self::Arguments, inputs: &[&Shape], compare: &C, symbols: &mut impl Intern) -> Result<Self::Prepared, OperatorFault>;   // [changed: HANDOFF 29 Nov: trial FIX 4] (describe dropped with inbound/describe)
    type Prepared: Send + Sync;           // today select_preps / union_preps / antijoin_preps / band shapes
    fn kernel<D: Run<S>, S: Tables, P: PlanInputs<S>, R: Resources>(prepared: &Self::Prepared, run: &mut KernelRun<'_, D, S, P, R>) -> Result<(), OperatorFault>;   // (ADV) [changed: HANDOFF 29 Nov: trial FIX 4]
}
```
(ADV) `KernelRun` holds the node's made inputs (readers obtained once for the run), `&I`, `&mut R`, the output
writer and the store's prepared shape of the node (`S::Prepared`). It is generic over all three: `PlanInputs` has a generic
associated type and cannot be `dyn`, and a `dyn` reader would cost about +0.7% on dagster (spike, planted bug). The
table spike's lesson binds every kernel: no `TableRead::cell` inside a row loop or a sort comparator (a column cursor,
spike D1, `TableRead::column`, once per run; NOCOPY 28 Nov: `column_into` is gone, so no kernel copies a column out of the store; dedup is the store's `distinct` [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M6): except the keyed antijoin, which copies, sorts and dedups its left key column with `column_into` into the store's spare, as finish/antijoin_kernel.rs:130-133 does] [changed: REMOVED 29 Nov (owner, 29 Nov: "unless we can capture this as a tm violation we need to stub it out right now"; mechanisms.md M6 REMOVED): no exception: the keyed antijoin reads its left keys through the store's `Copy` cursor (`TableRead::column`, `ColumnRead::at`) inside the kernel and dedups them through the store's `distinct`; the narrowed spike (bead .121) prices it against build 139's copy]), no reader built per
cell (F8), no shape copied per output table (D2: `Tables::prepare` per node, once per worker, kept in
`FileBuffers`; `write(&S::Prepared, RowCount)`). The table listing took D1, D2 and F8 in its own adversarial revision.
and the directory holds the kernel's file(s) and its `cases.rs`. `plan` calls `shape`, `needs`, `gate`, `summary`,
`prepare` once per node; `run` calls `kernel`. One `match` on `OperatorCall` (macro-generated from the collection)
replaces `Exec::step`, `Exec::schema`, `visit_slots`, `parameters`, `frame::Op` and `Builder::step`'s arms. The
functions are a second collection, `FunctionsItem { const NAME: Function; const KIND: FunctionKind (MakesText | Tests); fn apply(&[&[u8]], &mut Vec<u8>) -> FunctionAnswer }` (binding a test's written right side is `Compare::bind`), one directory each under `src/compare/collections/functions/` (DOMAIN 28 Nov). [changed: HANDOFF 29 Nov: trial FIX 10]

### 5d. What changed in the types, line by line
- `LogicalNode.call: &'p OperatorCall` replaces main's `operation: &'p Operation` (`types.rs:97`). Main's
  `bindings: NodeBindings` goes: parameters are resolved by `plan` before the call (the tip's lowering resolves them
  into the step). `OperatorCall` takes the tip's typed arguments (37 types in `finish_plans/arguments`), gives the
  nine `Unlisted` operators typed arguments (seven drafted from main's `Operation` fields; `Order` and `SetArguments`
  new), and has no `Join` variant (lowered into `Select`, as the tip does). `OperatorName` replaces `QueryOperator`,
  generated with `OperatorCall`, so the names exist once: 35 names, one per `OperatorCall` variant plus `Join`, kept
  as a written name with no kernel (review section B: validate's report names it byte for byte; describe decision 2
  is the same fix). `OperatorCatalog::operators` answers the 34 a query writes (Join in, Base out), as the tip's
  `OPERATORS` does.
- `StepNumber` (review B1: plan names it, nobody defined it) is the tip's `StepNumber(pub usize)` from
  `values::finish_plans::arguments`, moved with the argument types that name their inputs by it. It is the place of a
  step in the `plan` crate's step list; `PlanNodeId` is the node of the program `plan` hands to `Prepare::prepare`.
  Whether `logical` maps them one to one (then one of the two goes) is in section 11.
- The description types (review B1: describe names `Purpose`, defined nowhere): `OperatorDescription` gets its fields,
  and `Purpose`, `FieldDescription`, `FieldName`, `FieldRequirement`, `OptionLine`, `Example` move with it from
  `values::descriptions` (tip `descriptions/types.rs:75-122`); `name` becomes the typed `OperatorName`. `Example` is
  also what ryoql's `Production` names (ryoql sits above operators, so it imports it; the reverse would be a cycle).
- `OperatorCatalog::shape(&OperatorCall, &[&Shape]) -> Result<Shape, OperatorFault>` is new: the output shape of one
  call from its inputs' shapes, a pure read. The plan's cut needs each step's output kinds before `plan` runs (plan
  sheet decision 1; the tip evaluates `exec.schema(run, i)` in a throwaway run, `partition.rs:191`). It is the same
  `OperatorsItem::shape` that `plan` calls, so there is still one definition per operator. (ADV) The caller passes the
  shape of every input, relations and held rows included (`Base`'s one input is its relation).
- (ADV) `LogicalProgram::input(PlanInput, Shape)` is new: this crate no longer reads the catalog (decision 5), so
  `plan` cannot know a relation's, a frontier's, an observation's or a host relation's columns unless the program
  declares them; without it `PreparedProgram::shape` is not computable for any node reading a relation. `RelationInput`
  is the place in the relation list the `plan` crate writes beside the program; plan keeps the number -> catalog
  `Relation` map, which execute needs to call the language's fill (needs domain/plan and domain/programs).
- `PlanInput` gains `Tree(TreeInput)` and `Hosted`; `Relation` carries `RelationInput(u32)`, a number `plan` gives,
  instead of the catalog's `Relation`. `TreeInput` says which columns of the tree a tree relation reads
  (`TreeColumn`, the catalog's `NodeColumn` restated), so select reads the tree in place without asking the catalog
  (decision 5).
- `Expression` is the tip's `PlanExpression` moved; `FunctionCall.function: Function` replaces `FunctionName(Box<str>)`.
  `Function` is one closed list of 14 (main's 6 text makers + main's 8 flag-making `Test` variants = the tip's 14
  names). The per-row `call(run, name: &str, ..)` and the late "unimplemented functions" refusal disappear: an
  unknown function is a `plan` error in the `plan` crate, before any file.
- (ADV) `PlanInputs`: `type Rows<'a>: TableRead` (the implementor's reader for lent facts, carried inputs and host
  rows), `type Tree: TreeRead`; `fill(&mut self, relation, &Demand, &mut Dictionary)` (row 12's fill on first use,  [changed: RECHECK-SHARED 29 Nov: D4: `TreeRead: TreeText` (tree's text reads, `decoded_of` among them, moved to the supertrait), so the bound is unchanged]
  called by `run` at most once per relation per file with the plan's demand) and `facts(&self, relation)` (main's read
  of a filled relation). The first draft's lazy `facts(&self, relation, &Demand)` could only be built with interior
  mutability over the language and over the dictionary `Resources::symbols` lends at the same time; split, the borrow
  checker holds it. `Demand::Key` carries only a constant `plan` interned (row 36). `tree()` moved here from
  `Resources`; `frontier`, `observation`, `hosted` return `HeldRows<R>`. A reader is obtained once per input per kernel
  run (spike F8).
- (ADV) `Resources`: `symbols() -> &mut ryo_symbols::Dictionary` replaces main's `texts`, `intern`, `mint` (the symbols
  sheet's `NO LONGER PUBLIC` lists the same three). The first draft's associated `type Symbols: InternUseCase` is
  dropped: the symbols traits are sealed with `Dictionary` the one interning implementor, and `fill` must hand the same
  dictionary to the language, whose fill takes the concrete type. `FixedWords` is dropped (review B2:
  the symbols sheet removed it and no listing defines it); a language's fixed names are interned before freezing by
  programs' load. The rendered text is a `TextId` (review B2: the run's text number, symbols decision 1; the
  per-file `Symbol` stays in relations). `path(CellWord)` names what main's `Texts::paths` and the tip's `Run::paths`
  hold; `render` keeps main's batch (one crossing per set; the tip calls `p.render` once per row, `finish.rs:2359`).
  It also replaces main's `SemanticLookup::render_batch` (ledger row 71).
- `PreparedProgram` gains five reads: `shape(node)` (the tip's `Exec::schema`, computed once), `gate(node)`,
  `summary(node)` (screening reads the operator's part here, so `application/screen` never matches operator names),
  `demands()` (what the program needs of each relation, so `execute` fills only that) and `node_kind -> OperatorName`.
- (OWNER 28 Nov, no Option) Every `Option` in a public line is teased apart into named cases, read at TIP:
  - `OperatorName::named(&str) -> Option<OperatorName>` becomes `OperatorName::find(&str) -> OperatorLookup
    { Named(OperatorName), Unknown }` (DOMAIN 28 Nov: `OperatorCatalog::find`). The tip's `operator_named` is a linear find over `OPERATORS`, not a map read;
    its callers (the parser, validate, describe) each branch on "unknown operator", which now has its own name.
  - `PlanInputs::subjects() -> Option<&[CellWord]>` goes. It answered `None` exactly when `phase()` answered `File`,
    so the two calls were one fact told twice. `phase() -> RunPhase<'_>` with `RunPhase::File` and
    `RunPhase::AfterLastFile(AdmittedSubjects<'a>)`: a file's run has no subjects to give and nothing asks it for them.
  - `PreparedProgram::subject(node) -> Option<ColumnNumber>` becomes `subject_scope(node) -> SubjectScope { AllRows,
    AdmittedBy(ColumnNumber) }`. The tip keeps a `Use` per node (`Unseen`, `Whole`, `File(col)`,
    `subject_scope.rs:8-13`) and restricts only `File(col)` (`:154`); `Unseen` and `Whole` both keep every row, so
    they are one case, `AllRows`.
  - `PreparedProgram::node_kind(node) -> Option<OperatorName>` answers `OperatorName`. Main's `None` was only a node id
    out of range (`physical_plan/value.rs:48`); a `PlanNodeId` comes from the program, so like `call`, `gate` and
    `shape` it always answers.
- (ADV) `StepSummary { gate, fails, columns, tests }` is the screen sheet's decision 1(c) "Screening" description.
  `Gate` takes main's designed `PresenceMask` meaning (which inputs must have a row; `Always` for the first draft's
  `Never`); `fails: RowFailure` restores the other half of that contract (main
  `execution_domain/.../presence/types.rs:41`), so a screen never turns a refusal into an empty answer; `tests:
  [StepTest]` (input, column, `Function`, interned literal) is row 21's "bound predicate visible to the screen as a
  typed test", which a gate-and-lineage summary lost.
- (ADV) `FileBuffers<S>` owns the worker's store (`new(store)`); main already kept a table pool there
  (`pool: KeptPool<Table>`, `file_buffers/value.rs:45`). It is opaque (review section C: "one worker's internals"):
  public are `new`, `rows(node)` (the emitted node's rows, which execute reads), `ended()` (the file is done),
  `store()` (execute's `ScanScratch::store`: host tables, located answer tables) and `into_store()` (execute's
  `close`); without the last two the store, once moved in, could never be used by execute or given back. Main's
  `fed`, `used`, `unread`, `release`, `retain`, `empty_as`, `count_nodes`, `take_counters` and the five counter types
  (`NodeCounters`, `NodeWork`, `CountedNode`, `Makings`, `NodeFed`) become crate-internal. Nodes stay until `ended()`,
  as the tip's `File::memo`: the plan alone cannot say a node's last reader in a file, because which rules run is the
  screen's per-file answer (main had the caller tell it, `used`/`unread`); finer release is room (row 47). Kept across
  files: constant nodes, bound-test answer pages (keyed by `TextId`; the worker's dictionary is not cleared per file),
  the store's prepared shape per node.
- `OperatorFault` = main's 20 − `Derived` − `Pattern` + `InvalidPattern { pattern }` + `MissingInput` +
  `DuplicateDfsOrder` (the two `DerivedFault` cases main's variants lacked) = 21. `NoSuchColumn.index` is the table's
  `ColumnNumber`.
- (ADV) The two reads beside the calls: `OperatorCatalog { operators, describe, shape }` is the tip's `MetadataUseCase`
  moved to its owner (inbound/describe calls it); `Compare::bind(Function, TextBytes) -> BoundComparison` and
  `BoundComparison::holds(TextBytes)` are main's `ComparisonsItem::holds` made the call the kind check (plan's
  `unknown_kind`) makes for `matches` and `glob_any` over kind words ("the kind check uses the comparison operator's
  own definition", owner, 27 Nov). Split so a pattern is compiled once per written word, as the tip does:
```
    let regex = (test == Test::Matches).then(|| matching.compile_regex(RegexSource(word)));  @2a207464c:crates/ryo/crates/query_language/src/domain/kind_check/service.rs:117
```
- Built by an edge: `PrepareService::new()`, `RunService::new()` (no `MatchingPort` any more),
  `OperatorCatalogService::new()`, `CompareService::new()`.

### 5e. What it imports, and from whom
`ryo_table`: `Tables`, `TableRead`, `Shape`, `ColumnNumber`, `RowNumber`, `RowCount`, `CellWord`, `Position`.
`ryo_tree` (Made 28 Nov: the tree is its own domain crate): `TreeRead`. `ryo_symbols`: `Intern`, `Dictionary` (ADV), `TextId`, `TextBytes`. Nothing else in Ryo. Outside:
`regex` (or `regex-automata`, as matching used), `globset` is NOT needed (text globs are matching's own interpreter,
`domain/globbing`, 759 lines with tests at the tip, moving here), `heck` (case makers), `hashbrown`, `rustc-hash`, `num-bigint`,
`unicode-width`, `thiserror` (main's list minus the Ryo crates).

### 5f. Layout of the crate (domain pattern)
DOMAIN 28 Nov: no nu-hex folders. A domain crate is only concepts (`PATTERN.md`): `prepare/`, `run/`, `operator_catalog/`
(with the operators collection, 34 item directories), `compare/` (with the functions collection, 14); no `inbound`, no
`outbound` (no port: the store and the inputs come in as generics of `run`). The tree is section 5t, "Files".

### 5s. System review (SYS 28 Nov)
- **Inputs made before the kernel (fix 3) against rows 16, 20, 30, 32, 36, 41.** No measured gain is lost. Row 36
  is itself "keyed path deleted: every step made whole" (django 13.02 -> 11.98); the driving-keys figure (5.58 M ->
  0.96 M, c400195ba, CPU neutral) is the choice of the smaller side as driver INSIDE an equijoin kernel whose two
  inputs are already made; the 263,799 selects that answer nothing stop at the gate, which `run` makes first and
  re-checks after each producer; views are read in place, never made whole (row 30); filters and equijoins are bound
  at `plan` (rows 30, 32, 41); a pushed scalar test (row 16) stays a select source. [changed: FACT 29 Nov: was "Open: an
  early stop inside a kernel outside its gate (select_kernel.rs band) is not measured (section 11)"; measured in 7a: the
  in-kernel stops do not pay, the file-decided gate does (dagster 2.9%) and is now kept by `empty_when`; the 263,799 empty
  selects stop there, not at `Gate`]
- **Accessors (SYS 28 Nov).** `PreparedProgram::call`/`inputs` (screen A4; carrier of row 35); `refused`/`rule_demands`
  (programs V4/V5); `subject_scope` and the admitted subjects (row 23's subject restriction, plan's
  `Crossing.subject`); `PlanInputs::phase` with `RunPhase` (project V6, the tip's `after_last_file`), whose
  `AfterLastFile` carries `AdmittedSubjects` (OWNER 28 Nov, replacing `subjects()`); `FileBuffers::counts` with
  `RunCounts` (execute B4); `OperatorCatalog::word`/`find` (describe, ryoql, sdk, Tastemaker; DOMAIN 28 Nov: were `OperatorName` inherent calls). `FileBuffers::store` and
  `into_store` were already listed (execute B1 is met).
- **`ParameterName`** is defined here once (`ryo_operators::ParameterName`); programs' copy goes.
- **Rename.** `PlanInputs::Rows<'a>` is `PlanInputs::Input<'a>` (shared vocabulary B2).
- Not taken: project P4 (`Reuse`, a seeded node result): the tip's `exec.run_memo[i] = Some(table)` (session.rs:217) has
  no measured row of its own; recorded open in system-review.md.

### 5t. Tastemaker (TM 28 Nov, bead ryo-fmx3.1.13.23.4.104)

No bare primitive, tuple, `Option` or `Arc` is left in a public line (owner: "no public contracts have plain types").

- `RunCounts { step_runs: StepCount, nodes_made: StepCount }`: `StepCount(pub u64)` moves here from plan (one definition; operators
  sits below plan and counts the steps it runs); plan's `JudgedQuery.steps` and execute's `ScanCounters` name `ryo_operators::StepCount`.
- `OperatorWord<'a>(pub &'a str)`: what `OperatorCatalog::word` answers and `OperatorCatalog::find` reads, in place of `&'static str`/`&str`.
- `demands`/`rule_demands -> &[InputDemand]` and `refused -> &[RuleFault]` in place of tuples (V4).
- `OperatorCall::Rows(SharedRows)`: the perf tip's `Arc<RowsArguments>` behind a private field (`SharedRows::arguments`), so cloning a call
  still shares the rows and no public signature names `Arc` (`no-sync-in-public-api`).
- Rows V18, V29, V34, V35, V62 and V80 of tm-violations.md: settled by the domain pattern (DOMAIN 28 Nov, section 5u).

**Files (DOMAIN 28 Nov).** The concept tree (`PATTERN.md`; domain-interfaces.md section 5). Files are named only by
primitive (`interface`, `service`, `types`, `value`, `item`, `constants`) or are a module file `<dir>.rs` holding `mod` lines.

```
crates/domain/idiomatic-sh-ryo-operators/src/
├── lib.rs                        mod lines; flat pub use of every listed item
├── prepare.rs
├── prepare/
│   ├── interface.rs              Prepare
│   ├── service.rs                PrepareService<K, C, I>, impl Prepare (each item's shape, needs, gate, summary; each node prepared once through the injected `KernelPrepare`)  [changed: RECHECK 29 Nov: N52: the kernels, the comparisons and the kit come in through `new` (api.txt:453-455)]
│   ├── service_test.rs
│   ├── types.rs                  PlanInput, StepScope, TreeForm, LogicalNode, PlanInputList, TreeInput, BoundObservationPlace,
│   │                             FrontierPlace, HostedNumber, InputNumber, ObservationBindingId, PlanNodeId, RelationInput,
│   │                             RuleOrdinal, StepNumber, Demand, ColumnSet, InputDemand, RuleFault, Gate, RowFailure,
│   │                             ColumnOrigin, StepTest, StepSummary, SubjectScope, InputSet, NodeTotal
│   ├── logical_program.rs
│   ├── logical_program/{value.rs, value_test.rs}      LogicalProgram: new, node, input, emit, hold, nodes
│   ├── prepared_program.rs
│   ├── prepared_program/{value.rs, value_test.rs}     PreparedProgram: call, inputs, gate, shape, summary, demands,
│   │                                                  rule_demands, refused, subject_scope, node_count, node_kind, empty_when
│   ├── collections.rs
│   ├── collections/rewrites.rs
│   └── collections/rewrites/{interface.rs, <rewrite>.rs, <rewrite>/{item.rs, item_test.rs}}   RewritesItem (crate-private)
├── run.rs
├── run/
│   ├── interface.rs              Run; its handles PlanInputs, Resources
│   ├── service.rs                RunService<K, T, I>, impl Run (the pull between kernels; each node's stop asked of the injected `Stops<S>`, its kernel of the injected `Kernels<S>`)  [changed: RECHECK 29 Nov: N52: was "the one match over OperatorCall", which is `KernelsService`'s (api.txt:457-459)]
│   ├── service_test.rs
│   ├── types.rs                  NodeRows, RunPhase, AdmittedSubjects, RunCounts, StepCount, FactRows, HeldRows, WithheldInput,
│   │                             RenderOutcome, RenderOutcomes, RenderContext, RenderRequest, RenderRequests, OpenFileBytes,
│   │                             OperatorsPoint  [changed: RECHECK 29 Nov: D2: `KernelRun` is public in kernels/kernel_run/value.rs (api.txt:379); `OperatorsPoint` lives here (api.txt:385)]
│   ├── fixtures.rs               a PlanInputs and a Resources over fixture rows (the kernels' item tests use them)
│   ├── fixtures/                 contract.rs (PlanInputs, Resources cases) and the case-table fixtures of moves.tsv
│   ├── groups.rs
│   ├── groups/{value.rs, value_test.rs}               the grouping index, no cell copies (section 5x)
│   ├── file_buffers.rs
│   └── file_buffers/{value.rs, value_test.rs}         FileBuffers<S>: open, rows, seed, counts, ended, store   [changed: REVIEW 29 Nov: was new, into_store]
├── operator_catalog.rs
├── operator_catalog/
│   ├── interface.rs              OperatorCatalog
│   ├── service.rs                OperatorCatalogService, impl OperatorCatalog
│   ├── service_test.rs
│   ├── types.rs                  OperatorCall, the 30 *Arguments and what their fields name (AsOfBound, OutputColumn, Side,
│   │                             Direction, EdgeKeys, CountedRows, ExtendedValue, RowsArguments, ConstantRow, CapturedText,
│   │                             OptionalColumn, CaptureSeparator, SelectSource, SelectedColumns, SelectItem, RowCondition,
│   │                             ProbeMark, SourceOrdinal, CountMark, ExistsMark, OrderComparison, OrderKind, SortDirection),
│   │                             OperatorName, OperatorLookup, OperatorWord, ParameterName, OperatorFault, RenderRefusal
│   │                             [changed: REVIEW 29 Nov: B4; the describe types are dropped]
│   ├── shared_rows.rs
│   ├── shared_rows/{value.rs, value_test.rs}          SharedRows: arguments; From<RowsArguments>
│   ├── shared_items.rs
│   ├── shared_items/{value.rs, value_test.rs}         SharedItems: items; From<Vec<SelectItem>>   [new: REVIEW 29 Nov]
│   ├── collections.rs
│   ├── collections/operators.rs
│   └── collections/operators/
│       ├── interface.rs          OperatorsItem (crate-private; section 5c's shape)
│       ├── select.rs             .. 34 item module files
│       └── select/{item.rs, item_test.rs}   (constants.rs only where moves.tsv names one: base, capture)   .. 34 item directories   [changed: HANDOFF 29 Nov: trial FIX 5]
├── kernels.rs
├── kernels/                      [new: RECHECK 29 Nov: D2, N52: the concept the listing has (api.txt:374-379, 494-502); profile/ is gone (PROFILING 29 Nov, O2: the ledger is dropped)]
│   ├── interface.rs              Kernels<S> { kernel } (store-generic at the trait, as Run<S>); its handle KernelPrepare { prepare }
│   ├── service.rs                KernelsService<I>, new, with; impl KernelPrepare, impl Kernels<S>: the generated match over OperatorCall
│   │                             to each OperatorsItem (build 139's `Exec::step`, finish.rs 2041-2046)
│   ├── service_test.rs
│   ├── prepared_step.rs
│   ├── prepared_step/{value.rs, value_test.rs}      PreparedStep (private fields)
│   ├── kernel_run.rs
│   ├── kernel_run/{value.rs, value_test.rs}         KernelRun<'r, D, S, P, R> (private fields)
│   ├── swapped.rs
│   └── swapped/{value.rs, value_test.rs}            Swapped<K, X>: with; one operator answered by X
├── stops.rs
├── stops/                        [new: RECHECK 29 Nov: D2, N52 (api.txt:380-384, 503-505)]
│   ├── interface.rs              Stops<S> { stopped }
│   ├── service.rs                StopsService<I>, new; impl Stops<S>: build 139's file-decided stop (known.rs, emptyprop.rs)
│   ├── service_test.rs
│   └── types.rs                  StopAnswer { Proceed, Empty }
├── compare.rs
└── compare/
    ├── interface.rs              Compare
    ├── service.rs                CompareService, impl Compare
    ├── service_test.rs
    ├── types.rs                  Comparator, PlanExpression, ExpressionPair, Function, FunctionCall, ExpressionColumn, SourceAlias,
    │                             AliasName, LiteralText, RowComparison, PlanConstant, PlanNumber, ConstantEntry,
    │                             ConstantEntryKey, WholeNumber, FractionNumber, PredicateOutcome   [changed: REVIEW 29 Nov: B4]
    ├── shared_expression.rs
    ├── shared_expression/{value.rs, value_test.rs}    SharedExpression: expression; From<PlanExpression>   [new: REVIEW 29 Nov]
    ├── bound_comparison.rs
    ├── bound_comparison/{value.rs, value_test.rs}     BoundComparison: holds
    ├── collections.rs
    ├── collections/functions.rs
    └── collections/functions/{interface.rs, lower.rs, lower/{item.rs, item_test.rs}, ..}   FunctionsItem, 14 items
```

### 5u. Domain pattern (DOMAIN 28 Nov, bead ryo-fmx3.1.13.23.4.107 phase B)
Applied from domain-interfaces.md section 5 and `PATTERN.md`; the listing's changed lines say `DOMAIN 28 Nov`.
- **Four concepts, each an interface and its service.** `PrepareUseCase` -> `Prepare` (`prepare/interface.rs`), `RunUseCase` ->
  `Run` (`run/`), `CatalogUseCase` -> `OperatorCatalog` (`operator_catalog/`), `CompareUseCase` -> `Compare` (`compare/`). A
  domain interface is named for its concept directory with no kind suffix (kind-suffix 0.2.0, kind `concept`; V18), and a
  domain crate may not name a `*UseCase` (import-directions, V28). Methods and signatures are unchanged: `Prepare::prepare`,
  `Run::run`, `OperatorCatalog::{operators, describe, shape}`, `Compare::bind` (V34, V35: a concept interface may hold several
  methods). No method has a default body (`no-default-trait-methods`).
- **Services.** `PlanUseCaseImpl` -> `PrepareService`, `RunUseCaseImpl` -> `RunService`, `CatalogUseCaseImpl` ->
  `OperatorCatalogService`, `CompareUseCaseImpl` -> `CompareService`, each with `new()` and no field (stateless): the
  concept's `<Dir>Service` in `service.rs` (concept 0.2.0 `service-shape`).
- **Three inherent calls become catalog methods (V80).** `OperatorCall::name(&self)` -> `OperatorCatalog::name(&self, &OperatorCall)`,
  `OperatorName::word(self)` -> `OperatorCatalog::word(&self, OperatorName)`, `OperatorName::find(OperatorWord)` ->
  `OperatorCatalog::find(&self, OperatorWord)`: `OperatorCall` and `OperatorName` are `types.rs` enums, which hold no inherent
  impl. Answers are unchanged (`word` byte-identical; `find` answers `Base` only for its written word; `name` never `Join`).
  Callers (ryoql's parser, validate, describe, the SDK, Tastemaker's adapter, plan's typing) hold an
  `OperatorCatalog` (`OperatorCatalogService::new()`, static tables) as a generic and call the method.
- **Handles.** `PlanInputs` and `Resources` stay handed-in traits, in `run/interface.rs` as handles of `Run` (they bound its
  method; kind-suffix 0.2.0 counts them as handles; V62); application/execute and application/project implement them.
- **Values.** `LogicalProgram`, `PreparedProgram` (`prepare/<value>/value.rs`), `FileBuffers` (`run/file_buffers/`),
  `SharedRows` (`operator_catalog/shared_rows/`), `BoundComparison` (`compare/bound_comparison/`) keep their methods, in
  `value.rs` (V80).
- **Bounds that follow other crates' renames.** `&mut impl ryo_symbols::InternUseCase` -> `&mut impl ryo_symbols::Intern` (V29);
  `S: ryo_table::TablePort` -> `S: ryo_table::Tables` on `Run::run`, `FileBuffers<S>`, `NodeRows<'b, S>` and the kernels.
- **Types placed by concept.** Every type on the listing is kept and placed in its concept's `types.rs` (section 5t's tree).
  `OperatorFault` stays in `operator_catalog/types.rs` as domain-interfaces.md places it (the fault every concept returns,
  defined beside the operators that raise it), not an `errors.rs` `<Name>Error`: renaming it is not forced by any rule this
  pass applies; the concept spec's `error-name` on `errors.rs` does not reach a `types.rs` enum.
- **Collections.** `OperatorsItem` at `operator_catalog/collections/operators/` (34 items), `FunctionsItem` at
  `compare/collections/functions/` (14), both crate-private. `RewritesItem` (main's plan-time rewrites; domain-interfaces.md
  does not place it) goes to `prepare/collections/rewrites/`, the concept that runs it: my placement, flagged for review.
- **Generic, never `dyn`.** Every holder takes the four interfaces as type parameters (execute's `R: Run`, programs'
  `O: Prepare`, plan's `O: OperatorCatalog`, `C: Compare`); `static-domain-interfaces` refuses a `dyn` of any of them. The
  one `dyn` of a catalog today, describe's `Box<dyn ryo_operators::CatalogUseCase>`, is now a generic `C: OperatorCatalog` (applied 28 Nov, describe sheet 5u).

### 5j. Injection (DI 28 Nov, bead ryo-fmx3.1.13.23.4.114; PATTERN.md rule 3)
Owner, 28 Nov: dependency injection "makes testing so much easier"; the store must be swappable without contract changes. PATTERN.md rule 3: long-lived collaborators go in at `new` as generic parameters (A), one environment trait once a service holds another crate's service or more than three (B), `dyn` only at a boundary crossed once per call or file (C); per-worker state (the worker's store, its dictionary layer) is made from an injected factory into the worker's scratch; a method takes only the entity; only edges name concrete types. Every changed api.txt line is tagged `[changed: DI 28 Nov: ..]` with its old text.

- `Run<S: Tables>: Sync` is generic at the trait; `run(&self, &PreparedProgram, PlanNodeId, &mut FileBuffers<S>, &mut impl
  PlanInputs, &mut impl Resources)` has no method-level `<S>`; `impl<S: Tables> Run<S> for RunService` (still a unit service).
- `FileBuffers::open(&impl StoreFactory<Store = S>, WorkerShare) -> Self` makes the worker's store on its thread from the
  factory the opening service holds (execute's scan, project's cross-file); `FileBuffers::new(S)` and `into_store` go (NO
  LONGER PUBLIC): the store ends with the buffers, on the worker that made them.
- `PlanInputs::fill(&mut self, RelationInput, &Demand)` no longer takes `&mut Dictionary`: the worker's layer is per-worker
  state its implementer holds (execute's per-file inputs over the scratch; project's phase inputs); `Resources::symbols`
  lends the same layer to the operators that intern.

### 5w. Enum variants listed (ENUMS 28 Nov, bead .114)
`Comparator` (6), `PlanConstant` (5) and `PlanNumber` (2) list the tip's variants (2a207464c,
`values/src/domain/finish_plans/expressions/types.rs:144, :190, :244`). Their payloads add four types the listing lacked:
`ConstantEntry { key: ConstantEntryKey, value: PlanConstant }`, `ConstantEntryKey(pub Box<str>)`, `WholeNumber(pub i64)`
(the tip's `plan_parts::types::WholeNumber`, moved beside it) and `FractionNumber(pub u64)` (a fraction's bits).
`PlanConstant::Absent` is the tip's named case for a parameter its caller did not give, not an `Option`.

**Surface (SURFACE 28 Nov, bead ryo-fmx3.1.13.23.4.115).** Owner, 28 Nov: "the ONLY contracts that we should see are the use cases". api.txt now has three sections. Public lines: 304 before, 260 after (202 USE CASES, 46 PORTS, 12 FACTORIES). 44 lines are listed private, each with its reason. USE CASES: `Prepare`, `Run`, `OperatorCatalog`, `Compare` and the values they hand out, with the calls other crates make on them (`PreparedProgram::demands`, `call`, `inputs`, `refused`, `subject_scope`, `gate`, `shape`; the `LogicalProgram` calls plan makes to build it; `FileBuffers::open`, `counts`, `rows`, `store`). PORTS: `PlanInputs` and `Resources`, which execute and project implement. FACTORIES: the four services and their `new`. Private: the comparison expression types, `RowsArguments`, `StepSummary`, `NodeTotal`, `StepTest`, `ColumnOrigin`, `RowFailure` and seven value helpers (`rule_demands`, `node_count`, `node_kind`, `summary`, `ended`, `arguments`, `holds`). [changed: CONSIST 28 Nov: now 265 public lines (207 USE CASES, 46 PORTS, 12 FACTORIES): `OrderComparison`, `OrderKind` and `SortDirection` with their variants (section 11, the argument structs)]

### 5L. Leaks (LEAK 29 Nov, bead ryo-fmx3.1.13.23.4.134; leaks.md)

Owner, 29 Nov: "we also need to prove that language concepts and benchmark rules have no leaked into any of the ryo crates"; "we dont want an engine built around rules we're benchmarking on". `checks/leaks.py` prints nothing over this crate's listing, pages and every line its moves.tsv carries, read as the builder writes it (a row's `L<n> «old» -> «new»` and `L<n> drop`).
- Which relations the engine reads from the tree itself is the catalog's answer (`Catalog::tree_reading`, domain/relations 5L), never a match on the relation's name: moves.tsv rows 594 (`native_of`) carry the rewrite, each row's note giving the lines as the builder writes them.
- Engine tests use neutral fixtures: made-up kinds and extensions (row 71), a neutral marker in place of a suppression comment
  (row 137), a word split at a digit (rows 382, 779), a case named for what it checks (row 466), a generic lattice (rows 404,
  433); the extent doc names no language (row 701).

### 5T2. Tastemaker on the stubs (TM 29 Nov, bead ryo-fmx3.1.13.23.4.138; tm-assets/proof/stubs-specs.tsv)

- The `profile` ledger (MOVE 29 Nov, mechanisms.md M46) is the concept's interface `Profile` on the unit service `ProfileService`, its seven calls the methods, as the domain pattern makes every concept's free functions (`service-shape`, `concept-interface`); the ledger itself is build 139's. [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]

### 5df. Data flow (DATAFLOW 29 Nov, bead ryo-fmx3.1.13.23.4.132; dataflow.md)

Owner, 29 Nov: "we need to prove the data flow before we commit." `checks/dataflow.py` (the interface DAG) and the composition probe (`idiomatic-sh-ryo-probe`, cold `cargo check -D warnings`) found what this section changes; each api.txt line is tagged `[changed: DATAFLOW 29 Nov: ..]`. Build 139's mechanisms are moved, not redesigned.

- **`Profile` has callers** (dataflow.md D18; dataflow.py found it unreached): build 139's executor and SDK called the ledger from execute's [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
  scan (`scope`), project's population and cross-file run (`enter`, `leave`, `flush`), programs' load (`query`) and
  lint's round (`flush`); each of those listings names `Profile` on a `# DATAFLOW` CALLS line. Nothing in this listing changes. [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
- `PlanInputs<S>`'s handles (D2) are a named point of dataflow.py's hot-data check: the handle belongs to the store
  `Run::run` holds in `&mut FileBuffers<S>` in the same call.

### 5r. Re-review (REVIEW 29 Nov, bead ryo-fmx3.1.13.23.4.145; REVIEW-CHECKLIST.md; review.md beside this sheet)

Each api.txt line changed is tagged `[changed: REVIEW 29 Nov: <check>: ..]` or `[new: REVIEW 29 Nov: ..]`.
- **C2.** `PlanInputs::fill(&mut self, RelationInput, &Demand, &mut FileBuffers<S>)`: the fill reaches the store through the
  buffers that hold it, so no method takes the store. `FileBuffers::store` still returns it (decision 10). [changed: PICKS 29 Nov (owner, 29 Nov: "that should be DI'd in"; operators 5.10): no longer: `store` is pub(crate) and the buffers do the store's work for their callers]
- **A1.** The `Profile` ledger (interface, seven methods, `Ledger*` types) is in USE CASES; `ProfileService`, its impls and its [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
  one factory `ProfileService::new` (A6) are in FACTORIES; `Default` goes (a second constructor). [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
- **A2/A4.** The SURFACE pass made private what callers need: `FileBuffers::ended` (execute ends each file),
  `PreparedProgram::summary` with `StepSummary`, `ColumnOrigin`, `RowFailure`, `StepTest` (the screen, DECISIONS 9.1),
  `PreparedProgram::rule_demands` (programs), `BoundComparison::holds` and `PredicateOutcome` (plan's kind check), and the
  expression types plan writes (`Comparator`, `ExpressionPair`, `FunctionCall`, `RowComparison`, and `Expression` and
  `ColumnReference` renamed `PlanExpression` (the tip's name) and `ExpressionColumn`, because ryoql's query syntax now lists
  its own `Expression` and `ColumnReference`, other concepts: B3). All are public again.
- **B4.** The 22 argument structs that were opaque (`[perf]`, "moved, not changed") list the tip's fields
  (`values/src/domain/finish_plans/arguments/*/types.rs`, `finish_plans/types.rs` at 2a207464c), with the types those fields
  name: `AsOfBound`, `OutputColumn`, `Side`, `Direction` (8 variants), `EdgeKeys`, `CountedRows`, `ExtendedValue`,
  `RowsArguments`, `ConstantRow`, `CapturedText`, `OptionalColumn`, `SelectSource`, `SelectedColumns`, `SelectItem`,
  `RowCondition`, `ProbeMark`, `SourceOrdinal`, `CountMark`, `SourceAlias`, `AliasName`. Without them plan could not build an
  `OperatorCall`. The tip's `CaptureArguments.separator: Option<LiteralText>` is `CaptureSeparator::{Unwritten, Written}`
  (the tip's own `OptionalColumn` form). Its two `Arc`s (`SelectedColumns::Items`, `RowCondition::Tested`) are the opaque
  values `SharedItems` and `SharedExpression`, each built by `From`, as `SharedRows` now is (`From<RowsArguments>`).
- **D2.** The plan and run acceptance features move to `tests/features/{prepare, run}.feature`, and their steps into
  `tests/bdd.rs`.
- **F1, F4, I1, I4, J3.** Section 7's stale item names, the brief's gate lines (now commands) and its expected improvements
  (each with its figure and its cell; row 13 is OWED under M8), and the summary's promises (M7, M8) are corrected.

## 6. Proof it brings
| Proof | Source | Fate |
|---|---|---|
| the 2 plan scenarios | main `plan/acceptance.feature:6, 12` | carried as they are |
| the 2 run scenarios | main `run/acceptance.feature:6, 12` | restated: their inputs build row tables (`fixtures.rs:124 TableInputs`) |
| 171 run case rows (27 files) | main `inbound/use_cases/run/use_case_test*` | restated generic over `S: Tables` against a test store; the rows' meaning is unchanged, their literals name `Table { kinds, cells, count }` |
| 70 comparison rows (7 files) | main `comparing/collections/comparisons/*` | carried into `functions/<name>/cases.rs`; `Datum` becomes `TextBytes` |
| 136 physical-plan rows (48 files) | main `physical_plan/{collections, types, service_test}` | restated where the kernel survives as an operator's kernel; the rest (lowering kinds, rewrites the tip does not have) dropped with the reason per file, never silently |
| ~164 other domain rows (one file per module) | main `domain/*/service_test.rs` | carried with their module into the operator's directory |
| the allocation test | main `tests/allocation.rs:19` | restated against `FileBuffers<S>` with a test store; it is the gate of row 37 |
| 8 `compile_fail` doctests | main plan and run interfaces | carried; they hold "a kernel is private" by the compiler |
| 11 function rows, 3 rank, 3 words | tip `values/.../{functions, rank, words}/service_test.rs` | carried into their directories |
| metadata test (counts 34) | tip `execution/.../metadata/use_case_test.rs:95` | carried as the catalog test |
| one case table per tip-only operator (8) | — | **missing**: group-min, group-max, follow, as-of, group-ordinal, subtree-class, prefixes, order have no unit test on either side |
| a test per function name dispatch | — | **missing** on the tip; made impossible by the closed `Function` |
| Ruff/Oxlint/Clippy parity and the case suites | tip benches | carried unchanged: the proof that nothing moved |

**Build 133's 15 failures** (`fork-b/workspace-test-baseline-f0219b3b3.txt`: operators 265 passed, 15 failed, exit 101):
`allocation::operators::allocations_do_not_grow_with_rows_or_the_graph`;
`domain::physical_plan::collections::rewrites::keyed_select::item_test::succeeds`;
`domain::physical_plan::service_test::catalog_test::{refuses, succeeds}`;
`inbound::use_cases::run::use_case_test::axis_layout::test::{refuses, succeeds}`;
`...::fed::counters::test::succeeds`; `...::graphs::worklist::test::refuses`; `...::relational::test::refuses`;
`...::streaming::{combined, faults, probes, stages}::test::succeeds`; `...::streaming::test::succeeds`;
`inbound::use_cases::run::use_case_test::succeeds`. So the allocation test and the streaming seam were red at B133;
main's state of the same tests is not checked (no baseline file for main exists).

### 5x. Grouping without copying cells: `inline_key.rs` rewritten (CONSIST 28 Nov, bead ryo-fmx3.1.13.23.4.111 item j)

The tip's grouping key copies the key's cells: `Key::of(cells)` writes up to four cells into an inline array, else into
a `Vec<u64>`, and the grouping maps own one per distinct key:
```
pub fn of(cells: &[u64]) -> Key {  @2a207464c:crates/ryo/crates/executor/src/finish/inline_key.rs:19
let mut groups: FxHashMap<inline_key::Key, u64> = FxHashMap::default();  @2a207464c:crates/ryo/crates/executor/src/finish.rs:2012
```
That is a cell copy per group, which no-cell-copies (PATTERN.md section 8, tm-entries.md section 6) forbids. The rewrite
keys a group by the number of its first row and reads every cell through the input's cursor:
- **`run/groups/value.rs`, `Groups<T>`** (private to the crate): `table: hashbrown::HashTable<GroupNumber>` and `groups:
  Vec<Group<T>>`, `Group<T> { first: RowNumber, hash: u64, items: List<T> }`. `GroupNumber` is the group's place in
  `groups`, so groups come out in first-row order, as the tip's `order: Vec<Key>` already emits them (finish.rs:2013).
- **Insert a row**: hash the row's key cells, read one by one through the key columns' `Cursor`s
  (`ryo_table::ColumnRead`), into an `FxHasher`; probe `table` with that hash, comparing a candidate by reading its
  `first` row's key cells and the new row's through the same cursors, cell by cell; on a miss push a `Group` and insert
  its number; on a hit push the item. A rehash reads `Group.hash`, never the cells again.
- **What is held**: row numbers, one `u64` hash per group and the items; no cell, no `[u64; N]`, no `Vec<u64>`.
  `List<T>` (the first item inline) is kept: it holds items, not cells.
- **The index maps** (`index: FxHashMap<usize, List<(Key, Rc<Index>)>>`, finish.rs:675) key an index by the columns it
  covers, not by cells: that `Key` becomes `ryo_operators::ColumnSet`, already on the listing, and the index itself is
  the store's (outbound/store moves.tsv, `WorkerTable`'s index; perf row 22).
- **Proof** (tests.tsv): `groups_hold_no_cell` (a counting allocator: grouping 1,000 and 100,000 rows of three key
  columns with 7 distinct keys allocates the same), `groups_read_each_key_cell_once_per_insert_and_compare` (the table's
  crossing counters, fixtures feature: cells read equal key columns times rows plus the compares the probe makes), and
  `groups_answer_as_the_tip` (the group-count, group-digest and distinct case rows give the same rows in the same first-row
  order as the tip's `Key`-keyed maps).

## 7. Perf gains it carries

SPIKE 29 Nov (bead .165, spike-c2-diagnosis.md): a step's prep holds its item columns once, as `ColumnNumber`, never names or a rebuilt `Shape`; a kernel that never writes holds no `Prepared`; the step's schema is the table's shared `Shape` (a clone is a reference count). The C2 spike broke all three and paid fastapi `core` +0.20%, `alloc` +0.65% and dagster peak +1%.

Re-checked row by row against `contracts/perf-gains.tsv` (this sheet was first written from PLAN 10.3, before the
TSV existed; review section E). Every live row whose crate column names `domain/operators`, then the rows review E
named (12, 20, 25, 37, 38) and 47 (lost) for room. Figures are the TSV's.

| Row | State | Gain (TSV figure) | Code at the tip | What in the draft keeps it |
|---|---|---|---|---|
| 16 | live | scalar test pushed through an inner join into the scan (23.887 -> 23.267 CPU-s, paired -0.036: flat) | `plan_lowering/pushdown.rs` (to `plan`), `select_kernel.rs` | `SelectArguments` keeps a condition per source; the plan writes it, `prepare` binds it on the scan |
| 21 | live | literal glob compiled once, answer reused per interned subject (57.226 -> 36.237) | `symbol_predicate.rs` (`PreparedGlob`, `Bound::answer`), `Run::prepared_globs`, `pair_summary/regexes.rs` | `Prepare::prepare(.., &mut impl Intern)` binds the glob once [changed: REVIEW 29 Nov: F1: was `plan(.., &mut impl InternUseCase)`]; `TextId` stable for the run; the answer pages per worker in `FileBuffers`, kept across files by `ended()` (ADV); the bound test visible to screen as `StepSummary::tests` (ADV: the first draft's summary had no field for it) |
| 22 | live | columns and indexes set up once per file version; symbol tests bound once (paired -5.645 and -2.338 CPU-s) | `symbol_predicate.rs`, `cold_text.rs`, `file_version.rs`, `File::index`, `fact_ix` | fact handles (`PlanInputs::facts -> FactRows<S::Table>`, `tree()`) shared by every rule on the file, read through readers `run` makes (D2) [changed: REVIEW 29 Nov: F1: was `PlanInputs::Rows`, which no listing has]; per-file indexes inside `FileBuffers`, reset by `ended()`. (ADV) At risk where readers are made per kernel run: the store's lent column cache and per-column index must live with the filled table, not in `WorkerReader` (needs outbound/store) |
| 30 | live | equijoin bound at plan load; joins read base views (small) | `view_pair.rs`, `view_probe.rs`, `select_kernel.rs` | `prepare` at `plan`; joins read `PlanInputs` readers in place |
| 32 | live | filters compiled at plan load; row-id lists borrow the provider's index (cold-list 2.144 -> 0.961 s, then on another base 0.419 -> 0.137 s: two passes, not one chain) | `cold_word.rs`, `cold_pred.rs`, `cold_test.rs`, `cold_text.rs` | compile in `prepare`; the borrowed index is the table sheet's `TableRead::matching` on a lent reader |
| 34 | lost | typed projection kernel; fused tuple pass (no gain on the second half) | - | nothing to carry (TSV: "nothing to keep") |
| 36 | live | keyed path deleted: every step made whole (django 13.02 -> 11.98) | `finish.rs` `make_`, `File::memo` | (ADV) `run` makes a node whole once per file and keeps it until `ended()`; no keyed or demand-driven evaluation crosses `run` or `fill` (`Demand::Key` is a plan constant; `fill` once per relation per file). The narrow keyed read that came back (`finish/keyed.rs`, `Exec::probe`; TSV row 36) is pulled inside the kernel as build 139 does (M7) [changed: REVIEW 29 Nov: F1: was "an index over an input made before the kernel", withdrawn by M7] |
| 42 | live | union and antijoin kernels; the step clock stops calling the system (32.68 -> 24.82) | `union_kernel.rs`, `antijoin_kernel.rs` | `Prepared` per node at `plan`; scratch in `FileBuffers`; no clock in the crate: per-operator CPU, calls and rows at `operators.kernel.<word>` through the injected kit, `InstrumentsOff` (every tool Off) in product, so no system call per step in a product build [changed: RECHECK 29 Nov: F1, N58: was "counters only under the `profile` feature"] |  [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was `ryo_scheduler::GateKit` (every slot Off but RunCounters, O8); now `AllOff` in the product and every gate image, build 139's clock keys read in the measuring images (profiling.md 1.7)] [changed: SIMPLER 29 Nov: owner "simplify it"]
| 43 | live | two select kernels (17.30 -> 16.73 s, little) | `select_kernel.rs` | `Prepared` per node at `plan` |
| 41 | live (crate column: execute, programs) | known-empty before the step bracket; per-node data flat at plan load (26.49 -> 18.14) | `known.rs`, `frame.rs`, `finish.rs:1735-1751` | `Gate` computed in `plan`, checked by `run` before any set-up; flat per-node data in `PreparedProgram` (built complete, no `OnceLock`) |
| 12 | live (language, execute) | fill on first use (not measured) | `Provider::fill` | `PlanInputs::fill(relation, &Demand, &mut FileBuffers<S>)` is a pull: called by `run` the first time a kernel reads the relation in the file, told what is wanted, then read through `facts(relation)` [changed: REVIEW 29 Nov: F1: was `facts(relation, &Demand)`; the demand is `fill`'s] |
| 20 | live (plan, execute) | one shared plan; step results reused per file version (64.064 -> 52.952) | `check_session/shared.rs`, `File::memo` | [changed: RECONCILE 29 Nov (plan's REVIEW 29 Nov item 4): stale: the merge is plan's `Lower::logical`, per worker at execute's `open` (M9); `OperatorCall::inputs` and the renumbering of a call's input steps stay, since `SharedSteps::append` and the split depend on them; was:] with one pack plan (plan sheet, review B4) equal steps are one node, made once per file and read by every rule's emit; constant nodes kept across files in `FileBuffers` (the tip's `Exec::run_memo`) |
| 25 | live (programs, store) | bound from the typed plan, no JSON plan; provider columns lent (django start-up 166.1 -> 77.6 ms) | `plan_load.rs` `from_typed` | `plan` takes the typed `LogicalProgram` in process (no codec in any signature); filled columns read in place through `PlanInputs::facts` handles [changed: REVIEW 29 Nov: F1: was `PlanInputs::Rows`] |
| 37 | live (store, sdk, cli) | pools for columns, tables, per-file buffers; allocator in the binary (-14 to -17%) | `finish.rs:155-275` pools | the store is opened in `FileBuffers` from the injected factory and its tables are released on that worker (`ended()`) [changed: REVIEW 29 Nov: F1: `into_store()` is gone (DI 28 Nov)]; the allocator is the binary's. (ADV) A first-draft `write(&Shape)` from `PreparedProgram::shape` per output table copied names and kinds each time (spike A: +1.2 B, 755,324 writes on dagster); the kernels write from each node's `S::Prepared`, made once per worker and kept in `FileBuffers`, with the room they expect (`write(&Prepared, RowCount)`, the table listing's revision) |
| 38 | live (execute, screen) | empty-run propagation (django 16.28 -> 14.34) | `known.rs`, `frame.rs` | `Gate` per node, propagated by `run` over the plan per file, the gate input made first and re-checked after each input (ADV); a node known empty is not entered and makes no table (`NodeRows::Empty`, the tip's shared `empty_rc`) |
| 47 | lost | old engine stages: release after last reader, per-file guards | - | (ADV) room: release after the last reader needs the file's enabled rules, which `run` is not told (main's `used`/`unread`); the draft releases at `ended()` as the tip does; the `Gate` per file is kept |

(ADV) **The table spike's lesson, applied.** Through this interface the measured costs sit in three places, each now barred on the sheet (5c): a reader built per cell (`facts`/`rows` return a reader by value: called once per input per kernel run, F8, +0.9 B on dagster when per cell), `TableRead::cell` in a sort comparator or row loop (the dedup, +0.17 B; column cursor D1 or `column_into` once), and a shape copied per output table (+1.2 B in A; the store's prepared shape per node, D2). None of the three needs a new public item here; D1, D2 and F8 reached the table listing in its own adversarial revision (28 Nov), unproven until its next variant measures them.

Made room for: 13 (parked: plan, constants, patterns and symbol tables frozen once and shared: `PreparedProgram: Send +
Sync`, `plan` interns before the dictionary is frozen).

**Aim 3: which recorded changes would land inside this crate alone under the draft.** Alone: 30, 34, 36, 42, 43 (each
is one operator's `prepare` and `kernel`), 38 and the second half of 41 (the `Gate` and flat per-node data are
`PreparedProgram`'s), 32's compile half. Still crossing: 16 (plan writes the pushed condition, the select kernel takes
it); 12 (`PlanInputs::facts` here, execute, screen's `ScreenFile::facts`, language's fill); 21 (here, symbols'
`TextId`, screen reads the bound test); 22 (store's indexes, table's `matching`, here, symbols); 32's borrowed index
(table, store); 13 (programs, symbols, here, screen, store, scheduler); 35 (plan's step identity, `StepSummary` here,
screen); 3 and 45 (languages, relations, `Demand` here). Of these, 12, 21 and 22 cross because the work is truly
split (a fill is the language's, a dictionary is symbols'); 16 crosses only through a field of `SelectArguments`.

### 7a. Early stops inside a kernel, measured (FACT 29 Nov, bead ryo-fmx3.1.13.23.4.125)
**Question.** Build 139's kernels stop early beyond the `Gate`: does it matter, and does the draft keep it? **Method.**
Every early-exit path in `executor/src/finish/*.rs` and `finish.rs` at 2a207464c was read (`git show`). Each one has an
existing runtime switch that turns it off, and each switch was run on build 139's kept image
(`/workspaces/ryo-reference-images/2a207464c/vec`, the price-line pack at `tip-2a207464c-5a3556d2`, `RAYON_NUM_THREADS=1`,
pinned to 6 CPUs). Instructions were counted under `valgrind --tool=exp-bbv`, summing all threads. Every arm's findings
are byte-equal to its base arm's (fastapi also equals the oracle; dagster's archived oracle is the known unequal one,
the same in every arm). Results: `one-engine/runs/ablation/b139-early-stops.jsonl`. Δ is base minus switched-off: a
positive Δ is what the early stop saves. Noise: the same base on CPUs 0-5 and on CPUs 4-9 differs by 0.10% on dagster, so
each arm is compared with the base on its own CPU set. How often each path fires is the entry count of its function in
the existing Callgrind traces of the same image (`one-engine/runs/price-line/spk139a/{fastapi,dagster}/entry/trace.cg`).
An entry is a call, not a stop: the stop is one branch inside it.

| # | Early exit (code at the tip) | Entries fastapi / dagster | Δ saved fastapi (20.33 G) | Δ saved dagster (160.2 G) | Draft keeps it? |
|---|---|---|---|---|---|
| 1 | Semijoin: a kept row's band scan stops at its first partner, and an empty kept side ends the step before the probed side is made (`band.rs:100-147`, `ProbeMark::Probed`; `VEC_NO_SEMI`) | `semi` 89,605 / 612,053; `band_rows` 470,855 / 4,647,071 | **-47 M (-0.23%)** | **-282 M (-0.18%)** | Yes. `SelectArguments` is the tip's whole `SelectStep`, so `probe`/`count` come with it (tag made explicit). The kept-side-first order is the `Gate` order. The probe of an unmade probed side by the kept keys is the keyed read (row 3), which the draft drops |
| 2 | Axis marked `exists`: a start keeps only its first admitted relative; an empty domain ends the step (`walk.rs:26, :90, :109, :118`; `ExistsMark`; `VEC_NO_AXISWALK`, which also turns off the top-down walk) | `walk_axis` 96,072 / 743,083 | -28 M (-0.14%) | +69 M (+0.04%) | **No, before this change.** `OperatorCall::Axis(AxisArguments)` carried the tip's `AxisArguments { from, relation, direction, domain }`, but the mark sits beside it in `AxisStep` (finish_plans/types.rs:386), so it was dropped. **Changed:** `AxisArguments` gains `exists: ExistsMark`, which is now listed (api.txt, `[changed: FACT 29 Nov]`), as the plan sheet 5d already said |
| 3 | Keyed sub-select: a step with one consumer is not made whole but read by its consumer's keys (`keyed.rs`, `Exec::probe` `finish.rs:1785-1812`, `select_keyed`; `VEC_NO_KEYED_READ`) | `probe` 80,029 / 574,743; `select_keyed` 23,571 / 200,889; `keyed_size` 2.51 M / 17.6 M | **-239 M (-1.17%)** | +352 M (+0.22%) | No: inputs are made before the kernel (5b). Measured as no loss: it costs more than it saves on fastapi and is near the noise on dagster. No change |
| 4 | Keyed join: a join's deferred source is read by the driver's keys, and its size 0 ends the join (`select_kernel.rs:524-547, :609-617, :660-678`; `VEC_NO_KEYED_JOIN`) | in `ksel_run_` 5.94 M / 54.7 M | **-279 M (-1.37%)** | **-1,032 M (-0.64%)** | No (as 3). Dropping it is a gain on both. No change |
| 5 | Empty view entry: a select whose view entry (after its kind tests) is empty ends before any other source is read (`ksel_zero`, `select_kernel.rs:469-494, :593`; `VEC_ESEL_NO_ZERO`) | inlined (no entry count) | -47 M (-0.23%) | -390 M (-0.24%) | Partly: the in-kernel check stays, but a non-view source is made first. Measured as no loss. No change |
| 6 | Fill known empty: a relation whose supplier counts 0 rows in the file is never filled (`fill_len.rs:24-30`; `VEC_NO_FILL_LEN`) | `fill_or_empty` 12,960 / 64,821 | -15 M (-0.07%) | not run | Yes: inside the implementer of `PlanInputs::fill` (execute / the language). Also a leaf of row 7 (`EmptyLeaf::NoRows`) |
| 7 | **The file-decided gate:** a step is known empty from the open file alone, propagated through its unmade inputs: kinds absent, a per-file (path) test failing, emptyprop's no-row and literal leaves (`known.rs:66-140`, `emptyprop.rs`, `filter_order.rs:43-58`, the in-kernel `file_fails` at `select_kernel.rs:455, :587`; `VEC_NO_KNOWN`, `VEC_NO_EMPTYPROP`, `VEC_NO_FILECONST`) | steps skipped (`skipped`) 92,709 / 561,222; `static_empty_` 1.87 M / 13.56 M; `file_fails` 531,185 / 3,640,055 | **+189 M (+0.93%)** known; **+195 M (+0.96%)** emptyprop; **+139 M (+0.68%)** file tests | **+4,670 M (+2.91%)** known; **+2,342 M (+1.46%)** emptyprop; **+1,295 M (+0.81%)** file tests | **No, before this change.** `Gate` is only "which inputs must have a row", so a step whose leaf is empty was found empty only after its inputs were made, or a relation filled and a kernel entered. **Changed:** `PreparedProgram::empty_when(node) -> &EmptyWhen` (crate-private; `Any`/`All`/`Leaf`/`Never`), built at `prepare` by propagating through the gate graph. `EmptyLeaf` is `KindsAbsent(KindSet)` (read from `PlanInputs::tree().kinds_present()`), `FileTestFails(FileTest)`, `NoRows(RelationInput)` or `LiteralAbsent { input, column, literal }`. `run` checks it before the gate, once per node per file, kept in `FileBuffers`. `RunPhase::File` carries the file's `CellWord` so a path test can be decided (no `Option`; `AfterLastFile` decides none, as the tip). All tagged `[changed: FACT 29 Nov]` |
| 8 | Sources made in order, and an empty one ends a select; an antijoin's empty left ends it before the right is made (`select_kernel.rs:628-660`, `finish.rs:2580-2590`, `antijoin_kernel.rs:69-86`) | inside 7's counts | not separable (no switch; it is `Exec::make_`'s frame gate) | not separable | Yes: `run` makes the gate input first and re-checks the `Gate` after each producer (5b) |
| 9 | A closure read through its adjacency by keys, never made whole (`Exec::lazy` `finish.rs:1957`, `band.rs:165-176`) | `lazy` 22,205 / 126,291 | no switch | no switch | Yes, as made form = adjacency (5b), keyed lookups inside the reader's kernel over a made input |

**What it says.**
1. The early stops *inside* a kernel do not pay on build 139. Turning off the semijoin, the axis walk, the empty view
   entry or the fill count costs nothing, and some arms are cheaper without them. The keyed reads and keyed joins, which
   the draft drops by making inputs before the kernel, cost 1.2-1.4% on fastapi and 0.6% on dagster (joins), or sit
   within the noise (reads, dagster). The 263,799 selects that answer nothing are answered by row 7, not by an in-kernel
   stop.
2. What pays is the **file-decided gate** (row 7): 2.9% of dagster's instructions and 0.9% of fastapi's for the whole
   of it, 1.5% / 1.0% for emptyprop's leaves alone, 0.8% / 0.7% for the path tests alone. The draft's `Gate` did not
   keep it. It now does, through `empty_when`.
3. The draft had also dropped the axis's `ExistsMark` by a type slip: the mark sat beside the argument struct it carries.
   That is not a measured loss (row 2), but the plan sheet's existence pass had no field to write to. It is restored.

Caveat: a switch turns off its whole mechanism, set-up included, so Δ is "the tip's way against none", not "a
well-built early stop against none". A cheaper semijoin or keyed read under the new store could still pay. Each one
that comes back is measured against this base. `VEC_NO_FILL_LEN` was not run on dagster.

## 8. Benchmarks that cover it
| Benchmark | Names today | After the draft |
|---|---|---|
| operators `kernels`, `graphs` (main only: `operators/benches/performance/{kernels,graphs}/bench.rs`) | `ryo_values::domain::rows::types::{RowCount, Table}`, `PrepareUseCaseImpl`, `RunUseCaseImpl` | restored; build inputs through a test store; call `plan` and `run` only. Today nothing at the tip benches a kernel (table sheet 8a) |
| the lint images `vec`, `vec_ts`, `vec_rust` (`executor/benches/lint_image`) and the `tm` check | the SDK only | unchanged; the measure of "not lost" (the whole bar table against the kept build-139 images) |
| per-operator CPU split (STEP-COSTS: select 64.8%, antijoin 13.0, union 7.9) | `pub use ryo_values::profile as operators;` and `profile::leave(start, kind: &str, ..)`, keyed by the text name | main's `NodeCounters` keyed by `OperatorName`, crate-internal (review C); exported only under the non-default `profile` cargo feature (`FileBuffers::take_counters`), so the split tool keeps working and no product build carries a clock per step (row 42) | [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
| Ruff, Clippy, Oxlint case suites and parity | the SDK | unchanged |
```
pub use ryo_values::profile as operators;  @2a207464c:crates/ryo/crates/executor/src/finish.rs:15  // [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
pub fn leave(start: ThreadTime, kind: &str, rows: usize, ran: bool) {  @2a207464c:crates/ryo/crates/values/src/profile.rs:113
```

## 9. Checks
IMPORTS: table, tree, symbols, measure
[changed: PROFILING 29 Nov: IMPORTS + measure: the crate's services take the injected kit `I: ryo_measure::instruments::interface::Instruments` (profiling-beads/; PATTERN.md section 9)]
CROSSED: per step
- Directions: domain imports only domain; `table`, `tree`, `symbols` < `operators`. Not `relations` (decision 5), not
  `language` (main imported it for `Elements`, `RenderRequest`, `RenderOutcome`: all restated or replaced), not
  `values` (dissolved: its operator types move here), not `matching` (broken apart), not `derived` (decision 4).
  `ryoql` and `plan` import this crate (ryoql for `Function`/`Expression` and `Compare`; plan to write
  `LogicalProgram`).
- No layout word in a signature: no `Table`, `Value`, `ColumnsView`, `Vec<Vec<u64>>`, `&[Value]`, `Rc<Table>`;
  readers are associated types of the table contract.
- (ADV) Crossing: `plan` per request; `run` per step asked per file (per emitted node; producers are made inside,
  before each kernel); `PlanInputs::fill` at most once per relation per file; `facts`, `rows` and every reader once per
  input per kernel run, never per row or cell; `Resources::render` per set; `symbols()` per kernel run (hot interning
  stays per row inside the kernel, as on the tip; the call is static dispatch).
- (ADV) Generics, not `dyn`: `S: Tables`, `impl PlanInputs`, `impl Resources`, `impl Intern`, and
  `KernelRun<'_, S, I, R>` inside; `Prepare` and `Run` are not object-safe (generic methods), and no sheet
  holds either as `dyn`.
- Review criteria: 2 (one path: the three `VEC_OLD_*` paths and the text switch go), 3 (kernels private, sealed by
  visibility, `compile_fail` carried), 4 (seam tests by the two calls), 6 (one list of operators, one of functions),
  11 (no per-row crossing), 19 (the draft adds `Compare`, `OperatorCatalog::shape` and five `PreparedProgram` reads; each has a named
  caller: ryoql, plan, screen, execute).

## 10. Decisions for the owner
1. **`run` generic over the store, with the store inside the worker's buffers.** Example: main's
   `buffers: &mut FileBuffers, inputs: &dyn PlanInputs, resources: &mut dyn Resources` (`run/interface.rs:43-45`)
   against the tip's per-thread pool (`finish.rs:155-275`). Why: naming one table type is what blew the contract up
   when rows became columns; `dyn` on the hot path costs a call per kernel input. What we get: the same five
   arguments as main, no layout, tables released on the worker that made them. Pick: generic (`S: Tables`) and
   `FileBuffers::new(store)`.
   Accepted 29 Nov (owner: accept all picks for now): `run` is generic over the store (`Run<S>`); the store lives in the worker's `FileBuffers`, opened from the injected factory.
2. **The two calls are the contract; screening, shape and needs are reads of the plan, not more calls.** Example:
   the tip computes a node's columns in `Exec::schema` (`:1348`) and its screening in `Builder::step`
   (`pair_summary.rs:1335`), each a second switch. Why: "i thought we had a simple contract?". What we get: one
   operator definition; `screen` and `execute` read `PreparedProgram::{summary, gate, shape, demands}` decided once at
   load. The language-aware part of screening stays in `screen`. Pick: this, plus `OperatorCatalog` (moved, 2
   methods, plus `shape` for the plan's cut) and `Compare` (1 method, for ryoql's kind check) as reads that execute nothing.
   Accepted 29 Nov (owner: accept all picks for now): the two calls are the whole contract; shape, gate and screening are reads of `PreparedProgram`, with `OperatorCatalog` and one compare call beside them.
3. **The name of the first call beside a crate called `plan`.** Example: main's `PlanUseCase::plan` (`plan/interface.rs:39`)
   makes a `PhysicalPlan` out of what the `plan` crate made. Why: two "plans" for two things. What we get: no
   ambiguity in imports and logs. Pick: rename to `PrepareUseCase::prepare` (and `PhysicalPlan` to `PreparedProgram`).
   Made 28 Nov (owner: make it now): **renamed** on every listing and sheet (`PrepareUseCase::prepare`,
   `PrepareUseCaseImpl`, `PreparedProgram`); sections 2-4 keep main's names, which they quote.
4. **The fault, and `derived`.** Example: `Derived(ryo_derived::domain::fault::types::DerivedFault)` and
   `Pattern(ryo_matching::..::MatchingError)` (`contract/types.rs:69, 76`); the tip refuses with
   `Refusal::Other(String)` texts ("operator {other} not in the step set", "regex {p}: {e}"). Why: a fault that names
   another crate drags it into every caller. What we get: `OperatorFault`, 21 variants, typed. `derived` (6 traits on
   main: `RowCells`, `ValueTexts`, `CanonicalTexts`, `BuildUseCase`, `PrepareDerivedUseCase`, `ViewUseCase`) serves
   ordered-match's ordering and the derived views. `derived` is a designed contract (its three use cases are held
   by "preparation never reads rows", "a build neither acquires inputs nor retains them", "a view borrows", each a
   doctest at main `derived/src/inbound/use_cases/{prepare_derived,build,view}/interface.rs`), so it is not dropped
   for having few callers. Pick: fold it into the operators that use it (ordered-match, closure, cycles), not restored
   as a crate: the three properties become `OperatorsItem::prepare` (runs in `plan`, reads no rows) and `kernel`
   (borrows its inputs through `KernelRun`, keeps nothing past the call), with the three doctests carried on
   `OperatorsItem`; `RowCells`, `ValueTexts`, `CanonicalTexts` are `TableRead` and `Resources::symbols()` (ledger rows
   58-63, api.txt `# NO LONGER PUBLIC`); its two missing fault cases are added here. If you want `derived` kept as its
   own contract instead, it sits beside operators in domain and the three operators call it.
   Accepted 29 Nov (owner: accept all picks for now): the `derived` crate is folded into closure, cycles, ordered_dfs and ordered_match, its three promises carried as tests; the fault gets two typed cases.
5. **Operators do not import `relations`.** Example: main's `PlanInputs::facts(relation: Relation)` and main deciding
   "is this the tree?" from the catalog; the tip's `Native::{Tree, Child, Location, Token, Fact}` (`finish.rs:540`).
   Why: "why do operators depend on rewlations idgi". What we get: `plan` numbers relations (`RelationInput`) and says
   which are the tree and which tree column each reads (`TreeInput`). Made 28 Nov (owner: make it now): the catalog's
   `NodeColumn` (10 variants) moved down beside `TreeRead`, which is now `domain/tree`, and `TreeInput.columns` names
   `ryo_tree::NodeColumn`; `TreeColumn` (its restatement) is gone. One definition, no relations import.

6. (ADV) **`PlanInputs::roots` and `Candidates`.** Example: main's `fn roots(&self, root: PlanNodeId) -> Candidates<'_>;`
   (`physical_plan/types.rs:132`), read by main's scan_roots and queued_walk kernels (`kernels/scan_roots/item.rs:44`,
   `queued_walk/item.rs:106`); project's draft implements it as `Candidates(&[])`. Why: in this draft no `PlanInput`
   variant and no operator reaches it; the tree nodes it gave are `PlanInput::Tree` read through
   `TreeRead::ids_of_kind`, so keeping it is a second path to the same rows, and dropping it removes a designed
   contract, which only you decide. What we get by replacing it: one way to read a tree relation; project's no-op impl
   goes. Pick: replace by `PlanInput::Tree` (fate "replaced-by" in the ledger, `queued_walk`'s roots become its tree
   input). Made 28 Nov (owner: make it now; system review O3): **replaced**: `roots` and `Candidates` are under
   `# NO LONGER PUBLIC` with that fate, and project's `Candidates(&[])` no-op is gone.
7. `RewritesItem` (main's plan-time rewrites), which the domain design does not place: **`prepare/collections/rewrites/`**, the concept that runs them. [changed: CONSIST 28 Nov: numbered here so every decision has one number, DECISIONS.md]
   Accepted 29 Nov (owner: accept all picks for now): `RewritesItem` lives at `prepare/collections/rewrites/`.
8. **How `run` reads its inputs (dataflow.md D2).** Example: `Run::run(&self, &PreparedProgram, PlanNodeId, &mut FileBuffers<S>,
   &mut impl PlanInputs, ..)`: the file's facts are filled into the store `FileBuffers` owns, so execute cannot lend readers
   of that store while it hands `&mut FileBuffers` to `run` (probe E0499). Options: (a) the inputs answer table handles and
   `run` makes each reader from the buffers' store between its writes; (b) `FileBuffers` holds the fact tables; (c) `run`
   takes the store split from its buffers. **Recommend: (a): one store, no alias, the per-cell read still static.**
   Accepted 29 Nov (owner: sure.): (a): `PlanInputs<S>` answers `FactRows<S::Table>` and `HeldRows<S::Table>`, `fill` takes the store `run` lends (`&mut S`), `Input<'a>` goes; the cross-file run's inputs are the store's populations (`Tables::population`, table and store listings; application/project).
   [changed: REVIEW 29 Nov: C2: `fill` now takes `&mut FileBuffers<S>` (the buffers hold the store), so no method takes the store; see 10]
9. **(REVIEW 29 Nov, D3) The step ledger writes a file from a domain crate.** Example: `Profile::configure(&self, &Path) -> [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
   Result<(), io::Error>` opens build 139's STEP-COSTS file and `flush` writes it (`values/src/profile.rs:83-135`, moved whole [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
   by M46). PATTERN.md section 2: a service has "no I/O"; mechanisms.md: move, don't redesign. Options: (a) keep build 139's
   ledger as it is in `ryo_operators::profile` (the I/O stays in a domain crate); (b) the ledger keeps its entries in memory [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
   (`enter`/`leave`/`scope`/`query`/`rows_in` unchanged) and `flush(&self) -> LedgerLines` hands them back, the SDK edge [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
   writing the file it was told (`configure` becomes `open(&self)`, no path); (c) the ledger moves to an outbound crate.
   **Recommend: (b)**: no I/O in the domain, the ledger's clock and keys unchanged, one write at the edge as today's one
   flush; it changes the two edge calls (SDK `configure`, lint's round `flush`) only.
   Accepted 29 Nov (owner: "sure whatever those look fine"): the step ledger hands its lines back: `Profile::open(&self)` with no path and `Profile::flush(&self) -> LedgerLines`; lint returns each round's lines (`LintRound.ledger`) and the SDK edge writes them to the ledger file; no I/O in the domain; the ledger otherwise as build 139's. [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
10. **(REVIEW 29 Nov, C2) `FileBuffers::store(&mut self) -> &mut S`.** Example: execute's `ScanScratch::store` (host tables,
   located answers, their release) and every `PlanInputs::fill` implementer write into the worker's store through it.
   checks/check-di.py fails it ("returns the worker's store"); PATTERN.md section 7 allows it ("A scratch may lend its own state
   to its owner (`ScanScratch::store`, `parts`)"). Options: (a) keep the lend and exempt, in C2 and check-di.py, a value's
   lend of a store it owns to its owner; (b) `FileBuffers` forwards each store call its owners make (`write`, `answers`,
   `pack`, `population`, `release`), a second copy of `Tables`' surface. **Recommend: (a)**: one lend, the compiler keeps the
   store on its worker, and (b) only renames the store.
   Accepted 29 Nov (owner: "sure whatever those look fine"; then "that should be DI'd in"): no exemption: the worker's store enters operators only through the injected `StoreFactory`; `FileBuffers` owns it privately (`store` is pub(crate), reached by `run` inside the crate), and the callers go through the buffers' calls that do the work (`prepare`, `write`, `read`, `answers`, `pack`, `population`, `release`); no public method takes or returns the store, and check-di.py passes with no exemption.

## 11. Not checked
- The argument structs' fields: names only; the 37 tip types are said to move unchanged, not compared field by field
  with main's `Operation` variants. The seven `[new]` argument structs (`CyclesArguments`, `GroupDigestArguments`,
  `RankArguments`, `SetArguments`, `WordsArguments`, `WorklistArguments`, `OrderArguments`) [changed: CONSIST 28 Nov:
  their fields are drafted on api.txt: six from main's `Operation` variants (values plans/types.rs:118-306) in the
  tip's argument convention (inputs by `StepNumber`, columns by `ColumnName`, parameters by `ParameterName`), plus
  `Words`' written output column `word`; `Order`'s six from the tip's `order` description (operator/constants.rs:333),
  with `OrderComparison`, `OrderKind` and `SortDirection` for its `by` list. Not checked: whether `GroupDigest` and
  `Rank` name their appended columns in a written query (main appended them unnamed)]. FACT 29 Nov: they do, at build 139: `group-digest` takes `from`, `keys`, `distinct` and names both appended columns `digest` and `count`, and `rank` names its `output`, all required (`@2a207464c:crates/ryo/crates/execution_domain/src/domain/operator/constants.rs:184` to :257); `rank`'s `sets` reaches the run as the bound value (`ranked` reads `args["sets"]` as the list of sets, `finish/populations.rs:36-42`). The listing's `GroupDigestArguments` now has `distinct`, `digest`, `count` (was `over`), `RankArguments` has `output` and `sets: PlanConstant` (was `ParameterName`). The other five match build 139's written fields (`cycles`, `order`, `words`, `union`/`difference`; `worklist` is main's only). The 37 tip types move as build 139 has them (mechanisms.md: move, never redesign), so a field-by-field match with main's `Operation` decides nothing. [changed: FACT 29 Nov: was "names only", "not checked"]
- Whether dropping `LogicalNode.bindings` loses anything: I did not trace main's `ParameterBinding` users nor confirm
  the tip resolves every parameter before the executor (it resolves `Rows` literals; others not read). FACT 29 Nov: nothing is lost: build 139 substitutes every parameter at lowering, its value a constant of the finish plan (`["lit", value]`, a parameter no caller gave `Absent`, `@2a207464c:crates/ryo/crates/values/src/domain/finish_plans/expressions/types.rs:22` to :24 and :199), an ungiven required one refused at expansion (`query_language/src/domain/plan_lowering/expansion/service.rs:99`), so no binding reaches the executor (`rank`'s sets included); main's `ParameterBinding` users are the old executor's `rule_compilation` and its tests (f4ae3bd802), deleted with it. [changed: FACT 29 Nov: was "not traced"]
- `StepSummary` and `Gate`: drafted from reading `Builder::step`'s pass-through arms (`:1443`, `:1457`, `:1598-1599`)
  and `frame.rs`; the Select, Axis and SourceMatches arms (`:1347-1388`, `:1498-1597`) were not read in full, so
  whether lineage plus gate is all screening needs from an operator is not shown. FACT 29 Nov: read in full with the screen's U-screen-01 (`Builder::step`, `pair_summary.rs:1335-1622`): lineage plus gate is not all: `Select` (symbol literals, `glob_any` disjunctions), `Capture` (path pattern), `Axis` (direction and a native child base input), `SourceMatches` (pattern, span column), `GroupCount` (keys), `Rows` (empty) read the node's own call, and `Antijoin`/`Axis` their input steps, through `PreparedProgram::call`/`inputs`; `StepSummary` covers the pass-through arms. Screen decision 1 option (c) is that split. [changed: FACT 29 Nov: was "not shown"]
- Line counts at the tip per operator: only `.cols` lines and helpers per arm; kernel bodies of band, keyed, view_*,
  cold_* were not read. Join's lowering into select at the tip was not traced.
- Main's 168 and the tip's ~450 public item counts are grep counts of declaration lines, not reachable items.
- Main's suite state: no main test baseline exists; whether main's operators tests pass is not checked.
- `derived`'s views: traits counted, bodies not read; whether closure and cycles at main used them is not checked. FACT 29 Nov: they did not: at f4ae3bd802 `ryo_derived` is used in operators by `ordered_match` (`domain/ordered_match/service.rs:34-35`, `RowCells`; its kernel item) and `table_texts`' `DerivedTexts` (`ValueTexts`), and by `contract/types.rs` (the fault); closure and cycles name nothing of it; its views (`ViewUseCase`) served the old executor's `execution_domain/src/domain/derived_views`. So decision 4's fold lands in ordered_match (and the text compare); closure, cycles and ordered_dfs carry only the three promises as tests. [changed: FACT 29 Nov: was "not checked"]
- `NodeCounters`' own public methods on main were not listed (fields are `pub(crate)`). FACT 29 Nov: two public methods, `merge(&mut self, other: Self)` and `counts(&self) -> impl Iterator<Item = CountedNode>` (`@f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types/node_counters/value.rs:182` and :199); `made`, `opened`, `closed` are `pub(crate)` (:210-251), and `NodeWork::add` is public (:307). [changed: FACT 29 Nov: was "not listed"]
- The cost of moving the store into `FileBuffers` against the tip's thread-local pool, and of the generic `run`, is
  not measured; the table spike measures only select, antijoin and one text function.
- Whether `symbols()` per kernel run (rather than a field) costs anything: not measured.
- Tastemaker: no new entries drafted; `operator-meaning-once` would need new params naming `OperatorCall`.
- The `CaseName(` counts include each file's struct-literal lines only approximately (a file's own `CaseName` type
  definition or helper may add one); exact rows per file not taken.
- Review round (28 Nov), cross-sheet items this sheet now relies on and cannot change itself:
  domain/symbols took option (c) in the same round (`TextId`, `TextBytes`, `InternUseCase` over `DictionaryUseCase`),
  which this listing names; needs inbound/describe: read `OperatorDescription`'s fields (now listed) and
  `ryo_operators::Purpose` (now defined); needs domain/table: the spike decides whether `write(&Shape)` keeps the row hint row 37 pools on.
- `StepNumber` against `PlanNodeId`: whether the plan's `logical` gives one program node per plan step (then one
  number is enough and `StepNumber` should be `PlanNodeId`, or the reverse) is not checked; the cut may add nodes. FACT 29 Nov: two numbers, with a map: build 139 numbers each rule's plan densely from 0 (`numbers[at] = shared.append(..)` over the steps reached from the emit, `@2a207464c:crates/ryo/crates/executor/src/lower.rs:186-196`), and each worker merges the rules into its reader plan with one slot per distinct step, keeping per binding `Bound.slots`, rule step to merged slot (`@2a207464c:crates/ryo/crates/executor/src/check_session/shared.rs:43-52`, `SharedSteps::append`). So `StepNumber` (a rule's plan, plan's `Crossing.step`) and `PlanNodeId` (the merged program) differ whenever two rules share a step; the map is made where the merge is, at execute's `open` (mechanisms.md M8, M9), and the screen and cross_file read a rule's cut through it. [changed: FACT 29 Nov: was "not checked"]
- `OperatorCatalog::shape` (added in this round for the plan's cut) has no caller yet but plan's draft; whether every
  operator's shape is computable from its inputs' shapes alone (the tip's `Exec::schema` reads `run` for host and
  observation schemas) is not checked arm by arm. FACT 29 Nov: read arm by arm (`@2a207464c:crates/ryo/crates/executor/src/finish.rs:1348-1586`, 27 arms): only `base` reads the run for a shape (`native_of(run, rel)`, else `run.catalog(rel)`: the native layout or a declared or host relation's names and kinds, :1361-1367); `select` hands the run to `sel`, which interns its literals and types its items from its sources' shapes (:1586-1610); every other arm reads only its inputs' shapes and its own arguments. So every operator's shape follows from its inputs' shapes, and a base's is its relation's, which `LogicalProgram::input(PlanInput, Shape)` already takes. [changed: FACT 29 Nov: was "not checked arm by arm"]
- The the `ryo-profile` binary exports `take_counters`; whether the STEP-COSTS tool can be pointed at it without a second [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
  clock path is not checked. FACT 29 Nov: it cannot: build 139's split is the operator ledger `ryo_values::profile`, a `ThreadTime` per step taken only once `configure` opened the ledger file (`@2a207464c:crates/ryo/crates/values/src/profile.rs:83` to :135), keyed by text name, and execute and cross_file time their stages through it too (`check_session/hosted.rs:163-166`, `check_session/project.rs:423-497`); `take_counters` would be a second clock path. The draft had replaced the ledger, a mechanism change: mechanisms.md M46 (REVERT, added 29 Nov) moves it as it is, `ryo_operators::profile` on the listing, moves.tsv's profile.rs row and the brief changed. [changed: FACT 29 Nov: was "not checked"] [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
- (ADV) Making every producer before its kernel (5b) against the tip's in-kernel pulls: not measured. The tip's kernels
  may stop before pulling a second source when the first is empty; the draft keeps that only where the `Gate` says so.
  [changed: FACT 29 Nov: was "Whether any kernel's early stop outside its gate carried a measured share is not checked";
  measured in 7a, by ablation on build 139 (fastapi, dagster)] MOOT 29 Nov: mechanisms.md M7 reverted it: `run` pulls producers inside the kernel as `Exec::eval` does, so the tip's early stop is kept as it is and there is nothing to measure against. [changed: MOOT 29 Nov]
- (ADV) `StepTest` is drafted from row 21's wording and the files it names (`pair_summary/patterns.rs`,
  `regexes.rs`), not from reading them; main's `AbsenceMask` (contributor rows of a difference,
  `execution_domain/src/domain/contributor_rows/service.rs:27`) is not placed: the screen sheet decides whether it needs
  it beside `Gate` and `RowFailure`. FACT 29 Nov: read: `patterns.rs` gathers an `Or` of `glob_any` calls on one column, each with one literal or a list, into one membership test, capped at 16 KiB of literals (`@2a207464c:crates/ryo/crates/executor/src/pair_summary/patterns.rs:9` to :58), and `regexes.rs` matches the file with the select's own glob semantics; so `StepTest` holds a list (`literals: Box<[TextId]>`, was one `literal`). Main's `AbsenceMask` lived in `execution_domain` (`contributor_rows`, `operator/contract`), deleted with the old executor; build 139's equivalent is the screen's own `rejected_filter` on the antijoin arm (`pair_summary.rs:1440`), read from the node's call, so nothing is placed beside `Gate`. [changed: FACT 29 Nov: was "not from reading them", "not placed"]

## RECONCILE 29 Nov (bead ryo-fmx3.1.13.23.4.164; the other crates' re-reviews, reconcile.md)

Applied to this crate from the other crates' "Needs other crates" lists. Where a line above says otherwise, this section holds; the listing (api.txt) carries each change in a `[changed: RECONCILE 29 Nov: ..]` tag.

- `Profile` is injected by its holders (execute's `ScanEnv::Profile`, cross_file's `CrossFileEnv::Profile` and `ProjectPopulationUseCaseImpl<P>`, programs' `LoadEnv::Profile`, lint's `LintEnv::Profile`); the edges call `ProfileService::new()` (item 4). ryoql names `ryo_operators::SourceAlias` and its `Alias` is gone (item 5). Select reads `NodeColumn::Ordinal` and sorts views by ordinal with `TreeRead::ordinal_of` (tree's item 4). The restored `kernels` and `graphs` benches build over the table's reference store, not `ryo_store` (store's item 6; PATTERN.md section 7). [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
- Decided 29 Nov (PICKS): operators 5.10 (`FileBuffers::store` pub(crate); the buffers do the store's work) and 5.9 (the ledger hands its lines back). [was: DECIDED (PICKS 29 Nov, owner: "sure whatever those look fine"; was WAITING)]

## PROFILING 29 Nov (bead ryo-fmx3.1.13.23.4.166.5; locked spec profiling-beads/5-operators.md; PATTERN.md section 9)

Takes the kit: `PrepareService::new`, `RunService::new`, `OperatorCatalogService::new`, `CompareService::new`, `KernelsService::new`, `StopsService::new` (api.txt, each line tagged `[changed: PROFILING 29 Nov: ..]`). Points: one `<Crate>Point` enum on the listing with `From<..> for PointName`:
- `operators.prepare` (`Prepare`)
- `operators.prepare.<word>` (`PrepareStep`)
- `operators.compare.bind.<function>` (`Bind`)
- `operators.catalog.shape` (`Shape`)
- `operators.run` (`Run`)
- `operators.stop` (`Stop`)
- `operators.fill` (`Fill`)
- `operators.kernel.<word>` (`Kernel`)  [changed: RECHECK 29 Nov: N50: the three templated names had lost their closing `>`]
- `operators.kernel.antijoin.probe` (`Probe`)
- `operators.kernel.select.band` (`Band`)
- `operators.kernel.closure.adjacency` (`Adjacency`)
- `operators.render` (`Render`)

No point here (one line per place: per cell, per row, per element or per token; measured out of process by crate):
- Operator word lookup (`find`, `word`): none: per-token
- Expression evaluation: none: per-row
- Function call (14 functions): none: per-row
- A bound test's answer, cached per interned word: none: per-element
- Select row filter: none: per-row
- Antijoin knock-out: none: per-row
- Interning a word inside a kernel: none: per-token

Swappable parts injected through `new`: the 34 kernels (build 139's text switch `Exec::step`, plus union, antijoin and select dispatched before it), `Kernels<S>` and its handle `KernelPrepare`, into `PrepareService` and `RunService`; the file-decided early stop (`empty_when`: kinds absent, path test fails, no-row and literal leaves), `Stops<S>`, into `RunService`; function and pattern binding at prepare (regex compile, glob compile, word sets), `Compare`, into `PrepareService`. [changed: RECHECK 29 Nov: N52: the list was cut mid-word; completed from profiling-beads/5-operators.md, with the A2 rename]

Landing-gate lines (per-step points):
- `operators.kernel.<word>` and the `Kernels::kernel` call that replaces `Exec::step` (per step): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]
- `operators.run` (per emitted node per file): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]
- `Stops::stopped` and `operators.stop` (per node per file): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]
- `operators.fill` (per relation per file): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]
- `operators.kernel.antijoin.probe` (per antijoin run): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]
- `operators.kernel.select.band` (per select run with a probed side): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]
- `operators.kernel.closure.adjacency` (per closure node per file): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]
- `operators.render` (per render-syntax run): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]
