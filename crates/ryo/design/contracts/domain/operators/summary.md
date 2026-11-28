# operators: one page

**What it does.** Says what every query operator means (its name, arguments, output columns and the code that computes
it), turns a rule's program into a prepared plan once, and runs that plan's steps on one file when asked.

**Where that code is today.** The release has a crate (461 files, about 18,600 lines outside tests) leaning on five
others. The perf branch has none: `finish.rs` (4,388 lines), 41 files beside it and a 1,892-line screening file pick
the operator by its name as text, in five separate lists. The new crate keeps one list of operators, one of functions.

## The public API

Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match.

```rust
// The contract is these two calls.
pub trait PrepareUseCase: Sync {
    /// Once per run, when rules load: bind every literal, pattern and test, and prepare each step.
    fn plan(&self, program: &LogicalProgram<'_>, words: &mut impl InternUseCase) -> Result<PreparedProgram, OperatorFault>;
}
pub trait RunUseCase: Sync {
    /// Once per emitted node per file: make that node's rows, making only the steps it reads, stopping at an empty gate.
    fn run<S: TablePort>(&self, plan: &PreparedProgram, node: PlanNodeId, buffers: &mut FileBuffers<S>,
                         inputs: &mut impl PlanInputs, resources: &mut impl Resources) -> Result<(), OperatorFault>;
}
// Reads beside them that execute nothing.
pub trait CatalogUseCase { fn operators(..); fn describe(..); fn shape(&self, call: &OperatorCall, inputs: &[&Shape]) -> Result<Shape, OperatorFault>; }
pub trait CompareUseCase { fn bind(&self, f: Function, literal: TextBytes) -> Result<BoundComparison, OperatorFault>; }  // ryoql's kind check
impl PreparedProgram {  // read by screen, execute and programs, decided once in `plan`
    fn call(&self, n) -> &OperatorCall;  fn inputs(&self, n) -> &[PlanNodeId];  fn gate(&self, n) -> &Gate;
    fn shape(&self, n) -> &Shape;  fn summary(&self, n) -> &StepSummary;  fn demands(&self) -> &[InputDemand];
    fn node_kind(&self, n) -> OperatorName;  fn subject_scope(&self, n) -> SubjectScope;  fn refused(&self) -> &[RuleFault]; ..
}
impl OperatorName { fn word(self) -> OperatorWord<'static>; fn find(text: OperatorWord<'_>) -> OperatorLookup; }
pub struct InputDemand { input: RelationInput, demand: Demand }  pub struct RuleFault { rule: RuleOrdinal, fault: OperatorFault }
pub struct RunCounts { step_runs: StepCount, nodes_made: StepCount }  pub struct StepCount(u64);  // TM 28 Nov: no bare u64, no tuple
// What `run` must be handed (implemented by `execute` for a file, by `project` after the last file).
pub trait PlanInputs {
    fn fill(&mut self, relation: RelationInput, demand: &Demand, dictionary: &mut Dictionary);  // once per relation per file
    fn facts(&self, relation: RelationInput) -> FactRows<Self::Input<'_>>;                     // once per input per step
    fn tree(&self) -> &Self::Tree;
    fn phase(&self) -> RunPhase<'_>;   // File, or AfterLastFile(AdmittedSubjects)
    fn frontier(..); fn observation(..); fn hosted(..); fn roots(..);
}
pub trait Resources { fn source(&self) -> OpenFileBytes<'_>; fn symbols(&mut self) -> &mut Dictionary; fn path(..); fn render(..); }
// One worker's buffers: made once per worker, handed to every `run`, ended per file.
impl<S: TablePort> FileBuffers<S> { fn new(store: S) -> Self; fn rows(&self, n) -> NodeRows<'_, S>; fn counts(&self) -> RunCounts;
                                    fn ended(&mut self); fn store(&mut self) -> &mut S; fn into_store(self) -> S; }
pub enum OperatorCall { Select(SelectArguments), Antijoin(..), Union(..), .. }   // 34 operators, typed arguments
pub enum NodeRows<'b, S> { Materialized(S::Reader<'b>), Empty, Absent }
pub enum SubjectScope { AllRows, AdmittedBy(ColumnNumber) }
pub enum OperatorLookup { Named(OperatorName), Unknown }
pub enum OperatorFault { Unbound, InvalidPattern { .. }, NoSuchColumn { .. }, .. }   // 21 cases, none naming another crate
```

`S: TablePort` is the worker's memory pool for tables (the `store` crate), a type parameter so the hot path makes no
indirect calls; `PlanInputs` and `Resources` are generics for the same reason.

## The contract: what it promises

1. **Everything is bound once.** Patterns, literals and tests are compiled in `plan`; the prepared plan is shared by
   every worker and never changes while files run.
2. **`run` makes only what is read.** It makes a node's producing steps before that node, the gate input first, and
   stops at the first one that is empty; a node known empty makes no table.
3. **Each relation is filled at most once per file**, just before the first step that reads it, with only what the
   plan said it needs.
4. **One definition per operator.** Its name, arguments, columns, screening summary and code live in one place; no
   operator is ever chosen by matching text.
5. **Memory stays on its worker.** Tables are made in the store handed to `FileBuffers::new` and given back by
   `into_store`; nothing is read or kept outside the call.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `operators` may depend on exactly 3 crates (`table`, `tree`, `symbols`); any other import fails to build. Thread-safety of the shared plan and the fixed store type are checked too. | every build |
| The listing check | The built crate's generated public API must equal `api.txt` line for line. A new public item or a changed signature fails. | every gate |
| Tastemaker rules | `crate-operators` and `nu-hex-operators` (inside: `inbound` → `domain`, no `outbound`, never back). | pre-commit and CI |
| Contract tests in the crate | The 2 plan and 2 run scenarios; 171 run case rows, 70 comparison rows and the surviving physical-plan rows (of 136); the allocation test; 8 `compile_fail` tests that keep each kernel private; the catalog test (34 names); 17 function, rank and words rows. 8 operators still have no test on either side. | `cargo test` |
| The gate against build 139 | Same findings, Ruff, Clippy and Oxlint parity unchanged, and the whole speed and memory table no worse than the kept build-139 images. | once, at the end of the build |

## Your decisions (my pick in bold)

1. Is `run` generic over the store, with the store living in the worker's buffers? **Yes**: no table type in the
   contract, no indirect call per input, tables freed on the worker that made them.
2. Are the two calls the whole contract, with shape, gate and screening as reads of the prepared plan? **Yes**, plus
   the catalog (describe) and one compare call for ryoql's kind check, which execute nothing.
3. The first call is `plan`, beside a crate also called `plan`. **Rename to `PrepareUseCase::prepare` and
   `PreparedProgram`**. Made 28 Nov (owner: make it now): renamed on every listing.
4. The `derived` crate (ordering and views for three operators). **Fold it into those operators**, carrying its three
   promises as tests; the fault gets two typed cases instead of naming another crate.
5. Operators no longer import the relation catalog; the `plan` crate numbers relations. Made 28 Nov (owner: make it
   now): **the tree's column list (`NodeColumn`) moved down into `domain/tree`** beside `TreeRead`; no copy here.
6. `PlanInputs::roots`: nothing in the new design reads it; the tree input gives the same rows. Made 28 Nov (owner:
   make it now): **replaced by the tree input**; `roots`, `Candidates` and `project`'s empty version are gone.

## Callers to update

Applied 28 Nov (reconcile). ryoql 5: the parser names operators through `find`/`word`; describe calls neither `named` nor `find` (it matches `word` among the listed operators; its choice kept, this listing's `find` tag corrected); project 5s and system-review S4: `subject_scope -> SubjectScope`, `RunPhase::AfterLastFile(AdmittedSubjects)`; plan's `Crossing.subject` now holds `SubjectScope` itself.

**Full detail for a builder:** `sheet.md` (733 lines) and `api.txt` (425 lines). You don't need them to decide.
