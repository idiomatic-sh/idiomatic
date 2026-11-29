# operators: one page
REVIEW 29 Nov (bead ryo-fmx3.1.13.23.4.145; review.md): the fill takes the buffers, not the store (C2); the ledger sits in USE CASES with its factory (A1, A6); what callers need is public again (A2); every argument struct lists its fields (B4); the promises follow M7 and M8 (J3); decisions 9 and 10 are new.
DATAFLOW 29 Nov (bead ryo-fmx3.1.13.23.4.132; dataflow.md D16-D19; sheet 5df): `Profile` has callers (execute, project, programs, lint, as build 139's executor and SDK); nothing in the listing changes. [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
DESCRIBE DROPPED 29 Nov (owner: "crate? delete both."; bead ryo-fmx3.1.13.23.4.131): `OperatorCatalog::describe`, `OperatorDescription`, `Purpose`, `FieldDescription`, `FieldName`, `FieldRequirement`, `OptionLine`, `Example` and each OperatorsItem's `describe` go (their readers were describe and ryoql's grammar description); `operators`, `shape`, `name`, `word`, `find` stay. Sections below that name them are the record.

**What it does.** Says what every query operator means (its name, arguments, output columns and the code that computes
it), turns a rule's program into a prepared plan once, and runs that plan's steps on one file when asked.

**Where that code is today.** The release has a crate (461 files, about 18,600 lines outside tests) leaning on five
others. The perf branch has none: `finish.rs` (4,388 lines), 41 files beside it and a 1,892-line screening file pick
the operator by its name as text, in five separate lists. The new crate keeps one list of operators, one of functions.



**How it is measured.** Its services take the measuring kit through `new` (`PrepareService::new`, `RunService::new`, `OperatorCatalogService::new`, `CompareService::new`, `KernelsService::new`, `StopsService::new`) and call it at 12 named points (`operators.prepare`, `operators.prepare.<word`, `operators.compare.bind.<function`, `operators.catalog.shape`, ..); never inside a per-cell, per-row, per-element or per-token loop. The product and gate images hand it `InstrumentsOff` (every tool off, the run counters included), so it costs nothing there [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was the gate kit, every tool off but build 139's run counters]. Parts that can be swapped are injected too (3). Everything below the points is measured out of process by crate; its bench drives it through its public `new`. [new: PROFILING 29 Nov] [changed: SIMPLER 29 Nov: owner "simplify it"]

## The public API

Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match. Four concepts,
each a directory with one interface and its service (domain pattern, 28 Nov): `prepare/`, `run/`, `operator_catalog/`,
`compare/`. Everything is re-exported at the root, so callers write `ryo_operators::Prepare`.

Three kinds, shown apart (bead ryo-fmx3.1.13.23.4.115, owner 28 Nov: "the ONLY contracts that we should see are the use cases"): USE CASES is the contract this crate offers; PORTS the contract it needs or implements, with what an implementer must build; FACTORIES is not a contract, only the wiring an edge calls. Everything else is private (api.txt, NO LONGER PUBLIC, gives each reason).

### USE CASES

```rust
// prepare/interface.rs: the first call, once per run when rules load.
pub trait Prepare: Sync {
    fn prepare(&self, program: &LogicalProgram<'_>, words: &mut impl Intern) -> Result<PreparedProgram, OperatorFault>;
}
// Why this shape: programs' load calls it once over the whole program; every literal, pattern and test is bound here;
// a fixture is a two-node `LogicalProgram` and a real `Dictionary`; a second backend that binds no caches gives the
// same plan.
// run/interface.rs: the second call, once per emitted node per file; PlanInputs and Resources are its handles.
pub trait Run<S: Tables>: Sync {   // DI 28 Nov: generic at the trait; the method takes the entity, never a store
    fn run(&self, plan: &PreparedProgram, node: PlanNodeId, buffers: &mut FileBuffers<S>,
           inputs: &mut impl PlanInputs<S>, resources: &mut impl Resources) -> Result<(), OperatorFault>;
}
// operator_catalog/interface.rs: reads that execute nothing.
pub trait OperatorCatalog {
    fn operators(&self) -> &'static [OperatorName];
    fn shape(&self, call: &OperatorCall, inputs: &[&Shape]) -> Result<Shape, OperatorFault>;
    fn name(&self, call: &OperatorCall) -> OperatorName;             // was OperatorCall::name
    fn word(&self, name: OperatorName) -> OperatorWord<'static>;     // was OperatorName::word
    fn find(&self, word: OperatorWord<'_>) -> OperatorLookup;        // was OperatorName::find; Named or Unknown
}
// Why this shape: what ryoql's parser (`find`, `word`), plan's typing (`shape`, `name`), validate and the SDK
// (`operators`) ask (describe is dropped: "crate? delete both."), once per operator use; the fixture is the real service (static tables); a
// second catalog could add operators behind a feature.
// compare/interface.rs: plan's kind check, once per distinct comparison per load.
pub trait Compare { fn bind(&self, function: Function, literal: TextBytes<'_>) -> Result<BoundComparison, OperatorFault>; }
// Why this shape: a pattern is compiled once and tested against every kind word (`BoundComparison::holds`); a fixture
// answering equality only is three lines; a matcher without a regex engine could replace it for a build without
// `regex`.
// kernels/interface.rs: the 34 kernels, one item per operator, injected into PrepareService and RunService so one can be swapped.
pub trait KernelPrepare: Clone + Send + Sync {   // the handle: prepare half, crossed per node per prepare
    fn prepare<C: Compare>(&self, call: &OperatorCall, inputs: &[&Shape], compare: &C, words: &mut impl Intern) -> Result<PreparedStep, OperatorFault>;
}
pub trait Kernels<S: Tables>: KernelPrepare {     // the run half, crossed per step; store-generic at the trait, as Run<S>
    fn kernel<D: Run<S>, P: PlanInputs<S>, R: Resources>(&self, step: &PreparedStep, run: &mut KernelRun<'_, D, S, P, R>) -> Result<(), OperatorFault>;
}
// stops/interface.rs: build 139's file-decided early stop, injected into RunService.
pub trait Stops<S: Tables>: Send + Sync {
    fn stopped<P: PlanInputs<S>>(&self, plan: &PreparedProgram, node: PlanNodeId, buffers: &mut FileBuffers<S>, inputs: &P) -> StopAnswer;  // Proceed or Empty
}
// The points the services enter (run/types.rs): OperatorsPoint, 12 variants (`operators.kernel.<word>` ..), From<OperatorsPoint> for PointName.
// [changed: RECHECK 29 Nov: J3: the dropped `Profile` ledger (PROFILING 29 Nov, O2) is gone from this block; `Kernels<S>`, `KernelPrepare`,
// `Stops<S>` and `OperatorsPoint` are on the listing (api.txt:374-398)]
// values (value.rs, private fields): LogicalProgram, PreparedProgram, FileBuffers<S>, SharedRows, BoundComparison
impl PreparedProgram {  // read by screen, execute and programs, decided once in `prepare`
    fn call(&self, n) -> &OperatorCall;  fn inputs(&self, n) -> &[PlanNodeId];  fn gate(&self, n) -> &Gate;
    fn shape(&self, n) -> &Shape;  fn summary(&self, n) -> &StepSummary;  fn demands(&self) -> &[InputDemand];
    fn rule_demands(&self, rule) -> &[InputDemand];  fn refused(&self) -> &[RuleFault];  fn subject_scope(&self, n) -> SubjectScope;
}
impl<S: Tables> FileBuffers<S> { fn open(stores: &impl StoreFactory<Store = S>, share: WorkerShare) -> Self;  // the worker's store made here
                                 fn rows(&self, n) -> NodeRows<'_, S>; fn counts(&self) -> RunCounts;
                                 fn seed(&mut self, n, S::Table); fn ended(&mut self);   // execute ends each file
                                 // the store's work, done for the buffers' owner: prepare, write, read, answers, pack, population, release
                                 }   // `store` is pub(crate) (operators 5.10, "that should be DI'd in") [changed: RECHECK 29 Nov: J3: was `fn store(&mut self) -> &mut S`, public]
pub enum OperatorCall { Select(SelectArguments), Antijoin(..), Union(..), .. }   // 34 operators, typed arguments
pub struct AntijoinArguments { pub left: StepNumber, pub right: StepNumber, pub left_on: Vec<ColumnName>, pub right_on: Vec<ColumnName> }
// .. every argument struct with the tip's fields (REVIEW 29 Nov, B4), and the expressions plan writes into them:
pub enum PlanExpression { Column(ExpressionColumn), Literal(PlanConstant), Compare(RowComparison), Call(FunctionCall), And(..), .. }
pub enum NodeRows<'b, S> { Materialized(S::Reader<'b>), Empty, Absent }
pub enum SubjectScope { AllRows, AdmittedBy(ColumnNumber) }
pub enum OperatorFault { Unbound, InvalidPattern { .. }, NoSuchColumn { .. }, .. }   // 21 cases, none naming another crate
```

### PORTS

```rust
pub trait PlanInputs<S: Tables> {   // implemented by execute (a file) and project (after the last file)
    type Tree: TreeRead;   // PICKS 29 Nov (D2, owner: sure.): handles, not readers; `run` makes each reader from its store
    fn fill(&mut self, relation: RelationInput, demand: &Demand, buffers: &mut FileBuffers<S>);  // once per relation per file; written through the buffers' store (C2)
    fn facts(&self, relation: RelationInput) -> FactRows<S::Table>;                     // once per input per step
    fn tree(&self) -> &Self::Tree;  fn phase(&self) -> RunPhase<'_>;   // File, or AfterLastFile(AdmittedSubjects)
    fn frontier(..); fn observation(..); fn hosted(..);
}
pub trait Resources { fn source(&self) -> OpenFileBytes<'_>; fn symbols(&mut self) -> &mut Dictionary; fn path(..); fn render(..); }
// Why this shape: crossed once per node per file; store, inputs and resources are generics so the kernels make no
// indirect call (a `dyn` reader cost +0.7% on dagster); a fixture `PlanInputs` over fixture rows is about twenty
// lines; a row-at-a-time reference interpreter could replace it as an oracle without changing a caller.
```

### FACTORIES (not a contract)

```rust
// The types other crates' signatures name (full form in api.txt):
// Each service takes the kit `I: ryo_measure::Instruments` through `new`; the edge hands one kernel set to both Prepare and Run.
pub struct PrepareService<K, C, I>;   // new(kernels: K, compare: C, instruments: I) where K: KernelPrepare, C: Compare + Sync
pub struct RunService<K, T, I>;       // new(kernels: K, stops: T, instruments: I); impl Run<S> where K: Kernels<S>, T: Stops<S>
pub struct OperatorCatalogService<I>; // new(instruments: I)
pub struct CompareService<I>;         // new(instruments: I)
pub struct KernelsService<I>;         // new(instruments: I): the standard 34; .with(OperatorName::Select, other) -> Swapped<Self, X>
pub struct StopsService<I>;           // new(instruments: I): build 139's file-decided stop
```
[changed: RECHECK 29 Nov: J3: was "PrepareService, RunService, OperatorCatalogService, CompareService, ProfileService (each with `new`)";
the listing has the kit, the kernels and the stops in the constructors (api.txt:453-512)]

Private: `PreparedProgram::{node_kind, node_count, empty_when}`, the emptiness types, `SharedRows::arguments` and the two new values' readers. Each is listed with its reason under NO LONGER PUBLIC in api.txt. (REVIEW 29 Nov: `BoundComparison::holds`, `FileBuffers::ended`, `PreparedProgram::summary`, `StepSummary` and the expression types are public again: plan, execute and the screen call them.)

`S: Tables` is the worker's memory pool for tables (the `store` crate), a type parameter so the hot path makes no
indirect calls; no holder ever takes any of the four interfaces as `dyn`.

## The contract: what it promises

1. **Everything is bound once per worker.** Patterns, literals and tests are compiled in `prepare`, which execute calls once
   per worker at `open` with the worker's dictionary, as build 139 binds per visit (M8); one plan shared by every worker is a
   later perf iteration. The prepared plan never changes while files run.
2. **`run` makes only what is read.** It evaluates as build 139's `Exec::eval`: a kernel pulls the producers it reads, the
   keyed antijoin probes by the left's distinct keys (M7), and a node the open file alone empties answers before any set-up;
   a node known empty makes no table.
3. **Each relation is filled at most once per file**, the first time a step reads it, with only what the plan said it
   needs; the fill writes into the worker's store through the buffers.
4. **One definition per operator.** Its name, arguments, columns, screening summary and code live in one item directory
   (`operator_catalog/collections/operators/<name>/`); no operator is ever chosen by matching text.
5. **Memory stays on its worker.** Tables are made in the store `FileBuffers::open` makes, on the worker's thread, from
   the factory the opening service holds (DI 28 Nov); the store ends with the buffers; nothing is read or kept outside the call.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `operators` may depend on exactly 3 crates (`table`, `tree`, `symbols`); any other import fails to build. Thread-safety of the shared plan and the fixed store type are checked too. | every build |
| The listing check | The built crate's generated public API must equal `api.txt` line for line. A new public item or a changed signature fails. | every gate |
| Tastemaker: `crate-operators` and the `domain` spec (`domain-operators`, tm-entries.md section 5) | `domain-dependencies` (only domain crates), `no-hex-folders`, `root-declares`, `io-at-boundary`, `orphan-rust-files`, `no-default-trait-methods`, `no-runtime-fixtures`, `hollow-artifacts`; through concept 0.2.0: one `interface.rs` trait per concept named for its directory (`kind-suffix` 0.2.0, `interface-shape` 0.2.0, handles `PlanInputs`/`Resources` allowed), `service-shape` 0.2.0, values in `<value>/value.rs`; plus `operator-meaning-once` and the workspace rule `static-domain-interfaces` (no `dyn Prepare/Run/OperatorCatalog/Compare` anywhere) | pre-commit and CI |
| Contract tests in the crate | The 2 prepare and 2 run scenarios; 171 run case rows, 70 comparison rows and the surviving physical-plan rows (of 136); the allocation test; 8 `compile_fail` tests that keep each kernel private; the catalog test (34 names); 17 function, rank and words rows. 8 operators still have no test on either side. | the crate's tests |
| The gate against build 139 | Same findings, Ruff, Clippy and Oxlint parity unchanged, and the whole speed and memory table no worse than the kept build-139 images. | once, at the end of the build |

## Your decisions (my pick in bold)

### Decided (owner, 29 Nov: "Accept all picks for now is good"; every pick below is accepted, the earlier made and settled ones as they were)

1. Is `run` generic over the store, with the store living in the worker's buffers? **Yes**: no table type in the
   contract, no indirect call per input, tables freed on the worker that made them. (DI 28 Nov: generic at the trait,
   `Run<S>`, so no method names the store; the buffers open the store from the injected factory.)
   Accepted 29 Nov (owner: accept all picks for now): `run` is generic over the store (`Run<S>`); the store lives in the worker's `FileBuffers`, opened from the injected factory.
2. Are the two calls the whole contract, with shape, gate and screening as reads of the prepared plan? **Yes**, plus
   the catalog and one compare call for plan's kind check, which execute nothing.
   Accepted 29 Nov (owner: accept all picks for now): the two calls are the whole contract; shape, gate and screening are reads of `PreparedProgram`, with `OperatorCatalog` and one compare call beside them.
3. Two "plans" (main's `PlanUseCase::plan` beside the `plan` crate). Made 28 Nov (owner: make it now): **renamed `PrepareUseCase::prepare` and `PreparedProgram`** on every listing.
4. The `derived` crate (ordering and views for three operators). **Fold it into those operators**, carrying its three
   promises as tests; the fault gets two typed cases instead of naming another crate.
   Accepted 29 Nov (owner: accept all picks for now): the `derived` crate is folded into closure, cycles, ordered_dfs and ordered_match, its three promises carried as tests; the fault gets two typed cases.
5. Operators no longer import `relations`. Made 28 Nov (owner: make it now): **the tree's `NodeColumn` moved down to `domain/tree`**, so a tree input names its columns with no catalog import.
6. Main's `PlanInputs::roots` and `Candidates`. Made 28 Nov (owner: make it now): **replaced by the tree input**; both are under NO LONGER PUBLIC with that fate.
7. `RewritesItem` (main's plan-time rewrites), which the domain design does not place: **`prepare/collections/rewrites/`**,
   the concept that runs them.
   Accepted 29 Nov (owner: accept all picks for now): `RewritesItem` lives at `prepare/collections/rewrites/`.

The settled ones keep their numbers (3, 5, 6, made 28 Nov) so every decision has one number, the sheet's; the interface
names, services and catalog methods are settled by the domain pattern and are not on this list.
8. The inputs of a rule's step and the step's own output share one store. **The inputs hand over handles and the run makes
   its readers**, so nothing aliases the store.
   Accepted 29 Nov (owner: sure.): handles, readers made by the run.
   [changed: REVIEW 29 Nov: C2: `fill` takes the buffers that hold the store, not the store]
9. (REVIEW 29 Nov) The step ledger opens and writes its file from this domain crate. **Hand the lines back and let the SDK edge write them** (`flush -> LedgerLines`, `configure` without a path): no I/O in the domain, the ledger otherwise as build 139's. [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
   Accepted 29 Nov (owner: "sure whatever those look fine"): the step ledger hands its lines back: `Profile::open(&self)` with no path and `Profile::flush(&self) -> LedgerLines`; lint returns each round's lines (`LintRound.ledger`) and the SDK edge writes them to the ledger file; no I/O in the domain; the ledger otherwise as build 139's. [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
10. (REVIEW 29 Nov) `FileBuffers::store` lends the worker's store to the buffers' owner (execute's scratch, every fill). **Keep the one lend and exempt it in C2**: forwarding each store call through `FileBuffers` would only rename the store.
   Accepted 29 Nov (owner: "sure whatever those look fine"; then "that should be DI'd in"): no exemption: the worker's store enters operators only through the injected `StoreFactory`; `FileBuffers` owns it privately (`store` is pub(crate), reached by `run` inside the crate), and the callers go through the buffers' calls that do the work (`prepare`, `write`, `read`, `answers`, `pack`, `population`, `release`); no public method takes or returns the store, and check-di.py passes with no exemption.

## Callers to update

REVIEW 29 Nov (review.md, "Needs other crates"): execute's and project's `PlanInputs::fill` take `&mut FileBuffers<S>` and write through `FileBuffers::store`; execute calls `FileBuffers::ended` per file; plan builds every argument struct by its fields and calls `BoundComparison::holds`; the screen reads `PreparedProgram::summary`; programs reads `rule_demands`; execute, project, programs and lint are handed `ProfileService` through their `new` by the edges. [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]

Applied 28 Nov (DI, bead .114): execute's `ScanEnv::Run` is `Run<<Stores as StoreFactory>::Store>`; execute and project open `FileBuffers` from the factory they hold (`FileBuffers::open(&stores, share)`); their `PlanInputs` hold the worker's dictionary layer (no argument to `fill`).

Applied 28 Nov (domain reconcile): `Run`, `Prepare`, `OperatorCatalog`, `Compare` and the four `*Service`s in execute, project, describe (the factory now takes a generic `C: OperatorCatalog`, and its port gains `word`), validate, cli, sdk (re-exports `ryo::operator::{OperatorCatalog, OperatorCatalogService}`), ryoql (the parser reads words through `OperatorCatalogService`) and plan.

**Full detail for a builder:** `sheet.md` (sections 5u and 5t) and `api.txt`. You don't need them to decide.
