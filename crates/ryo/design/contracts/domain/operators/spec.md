# operators: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.9 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.8 | the crate's build | open |

## 1. Purpose

operators says what every query operator means: its name, its typed arguments, its output columns, what it needs of its
inputs, and the kernel that computes it, together with the expressions and functions a `where` or `extend` holds. Its
contract is two calls: `Prepare::prepare` turns a rule's logical program into a prepared plan once per worker and
language, and `Run::run` makes one node of that plan for one file. It is its own crate so that one list of operators (34
items) and one list of functions (14 items) replace the five text switches of build 139, and so that every kernel can be
measured and swapped in one place. Saying what it owns takes "and" (the operators, the expression and function language
of a `where`, and the worker's store buffers that `FileBuffers` holds); the three stay one crate because each is read
only by the run of one node: a function is called only inside a kernel, and a buffer is filled only by `run` and its
inputs. The build does not split them.

## 2. Scope

| In | Out |
|---|---|
| `Prepare`: build the `PreparedProgram` (node graph, shapes, summaries, demands, subject scopes); each node's bound record is made by the driver at its first ask (decision 18) | lowering a rule to a logical program: plan's |
| `Run<S>`: make a node for one file, pulling the producers it reads; the file-decided early stop | which rules run on a file (screen's) and the per-file loop (execute's) |
| `OperatorCatalog`: operator names, written words, output shapes (reads that execute nothing) | parsing RyoQL: ryoql's (it reads words through `OperatorCatalog`) |
| `Compare`: bind a function and a literal once per worker into a `BoundComparison` | path globs over files: outbound/corpus |
| the 34 operator items and 14 function items, crate-private | the store and its tables: outbound/store, through `ryo_table::Tables` |
| the injected kernel set (`Kernels<S>`, `KernelPrepare`) and stops (`Stops<S>`) | a step ledger or any timing of its own: the measuring kit's points |
| `PlanInputs<S>` and `Resources`, the handles execute and project implement | the relation catalog: no import of relations |
| test fixtures behind the test-only `fixtures` feature | a describe method or operator descriptions; main's four plan-time rewrites (decision 17): not built |

## 3. Definitions

| Term | Meaning |
|---|---|
| operator | one step kind of a plan (select, antijoin, closure, ...); `OperatorCall` holds it with typed arguments |
| node | one step of a plan, numbered `PlanNodeId` |
| logical program | `LogicalProgram`: the nodes plan writes, with inputs, emits and holds |
| prepared program | `PreparedProgram`: the node graph, each node's call, shape, gate, summary and subject scope, and the demands, made by `prepare`; each node's bound record and the records build 139 makes at first ask are the driver's (decisions 12, 18) |
| bound record | `PreparedStep`: one node's bound tests, compiled patterns, interned literals, filters and join keys, made by the driver at the node's first ask through `KernelPrepare::prepare` and kept in the worker's `FileBuffers` (decision 18) |
| kernel | the code that makes one operator's output table from its inputs |
| file buffers | `FileBuffers<S>`: one worker's store, the bound records and first-ask records of one `PreparedProgram`, and the per-node tables for the file being run |
| store | the worker's memory pool for tables, `S: ryo_table::Tables`, opened from an injected `StoreFactory` |
| fill | writing a relation's rows for one file, the first time a kernel, a view or a stop leaf reads it (`PlanInputs::fill`) |
| file-decided stop | a node known empty in the open file without making it (kinds absent, a path test failing, an input known empty, no-row and literal leaves; a leaf fills its relation, its one fill of the file) |
| driver | `RunService` with the `KernelRun` it lends a kernel: build 139's `Exec`, whose calls a kernel makes to pull a producer when it reads it |
| keyed read | a select, antijoin or union with one consumer, read by that consumer's keys instead of made whole, with no memo (keyed.rs) |
| view | a node read in place over its relation's index, lent unmade, made whole only when a reader asks it whole |
| gate input | the one input whose empty answer empties a node before its kernel (the tip's frame gate, section 5.1) |
| `Instruments` | the measuring adapter every constructor takes (domain/measure); `InstrumentsOff` in the product and gate images |
| point | a named place where the crate enters and leaves the measuring adapter (`operators.<name>`) |
| per step | a point entered once per node or kernel run per file; each has a landing gate |
| build 139 | the frozen perf baseline, commit 2a207464c |
| M7, M8, M17 | build 139 mechanisms kept (mechanisms.md): `run` evaluates as `Exec::eval`; `PreparedProgram` made per worker and language, at the worker's first file of that language; `FileBuffers::seed` |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| table, tree, symbols, measure | regex =1.13.1, heck =0.5.0, hashbrown =0.17.1, rustc-hash =2.1.3, num-bigint =0.4.8, unicode-width =0.2.2, thiserror =2.0.20 | programs' `Bind` (`Prepare`; execute calls it through `Bind::bind` at the worker's first file of each language), execute (`Run`, `FileBuffers`, `PlanInputs`), project (`FileBuffers`, `PlanInputs`; it runs the cross-file program through `Run::run`), plan (`OperatorCatalog`, `Compare`, the call and expression types), ryoql (`OperatorCatalog`), screen (`PreparedProgram` reads), edges/sdk and edges/cli (factories) | node per file (`run`); worker and language (`prepare`); worker and node (a bound record) |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
/// The first call: turns a rule set's logical program into a prepared plan: the node graph, shapes, summaries,
/// demands and subject scopes. It binds no test: each node's bound record is made at its first ask (decision 18).
/// Lives in prepare/interface.rs; programs' bind holds it.
pub trait Prepare: Sync {
    /// Prepares `program`, interning the summaries' test literals into `words` (the worker's dictionary, lent by
    /// `Bind::bind` down to this call; neither keeps it). Returns the `PreparedProgram`, or `OperatorFault` when the
    /// program cannot be prepared at all; a shape fault of one rule's node is listed in `PreparedProgram::refused`
    /// instead. Called once per worker and language, at the worker's first file of that language (M8).
    fn prepare(&self, program: &LogicalProgram<'_>, words: &mut impl Intern) -> Result<PreparedProgram, OperatorFault>;
}

/// The second call: makes one node of a prepared plan for one file. Generic over the store at the trait, so no
/// method names a store and the hot path makes no indirect call. Lives in run/interface.rs; execute holds it.
pub trait Run<S: Tables>: Sync {
    /// Makes `node` into `buffers` in build 139's order (below, "How `run` evaluates"): its kernel pulls each producer
    /// it reads when it reads it, filling a relation through `inputs` the first time it is read and reading the file
    /// through `resources`. Returns nothing but a fault: the rows are read with `FileBuffers::rows`. Fails with
    /// `OperatorFault` when a kernel cannot run. Called by execute once per emitted node per file and by project in
    /// the cross-file run; a kernel's own pulls go through its `KernelRun`, not through `run`.
    fn run(&self, plan: &PreparedProgram, node: PlanNodeId, buffers: &mut FileBuffers<S>, inputs: &mut impl PlanInputs<S>, resources: &mut impl Resources) -> Result<(), OperatorFault>;
}

/// Reads about the operators that execute nothing: names, written words, output shapes. Lives in
/// operator_catalog/interface.rs; ryoql's parser and plan's typing hold it.
pub trait OperatorCatalog {
    /// Every operator a query can write (34 names, `Join` among them). Static; never fails.
    fn operators(&self) -> &'static [OperatorName];
    /// The output shape of `call` over its inputs' shapes, or `OperatorFault` when the inputs do not fit the call.
    fn shape(&self, call: &OperatorCall, inputs: &[&Shape]) -> Result<Shape, OperatorFault>;
    /// The operator a typed call is; never answers `Join` (a join is lowered into select).
    fn name(&self, call: &OperatorCall) -> OperatorName;
    /// The word a query writes for an operator.
    fn word(&self, name: OperatorName) -> OperatorWord<'static>;
    /// The operator a written word names: `Named`, or `Unknown` for a word no query writes (`base` among them).
    fn find(&self, word: OperatorWord<'_>) -> OperatorLookup;
    /// The steps `call` reads, in the order its sources or step arguments are written, a step read twice named twice
    /// (build 139's `finish_plans::inputs`, moved); plan and `PrepareService` read it. Never fails.
    fn inputs(&self, call: &OperatorCall) -> StepInputs;
}

/// Binds a function to its written literal once, so a pattern is compiled once and tested against every word.
/// Lives in compare/interface.rs; plan's kind check and `KernelsService` hold it.
pub trait Compare {
    /// Binds `function` (one of the eight tests) to `literal`. Returns the bound comparison, or `OperatorFault`
    /// (`InvalidPattern` for a pattern that does not compile, `WrongTest` for a text maker). Called by plan once per
    /// distinct comparison per load, and by a kernel item once per worker in a node's bound record at its first ask.
    fn bind(&self, function: Function, literal: TextBytes<'_>) -> Result<BoundComparison, OperatorFault>;
}

/// The prepare half of the 34 kernels, one item per operator; injected into `RunService` so one kernel can be swapped
/// in the crate's tests. Lives in kernels/interface.rs.
pub trait KernelPrepare: Clone + Send + Sync {
    /// Makes one node's bound record from its call and its inputs' shapes (column positions, bound tests, compiled
    /// patterns, interned literals), binding through the comparisons the kernel set was built with and interning
    /// into `words` (the worker's dictionary, from `Resources::symbols`). Returns the node's `PreparedStep`, or
    /// `OperatorFault`, which is the node's answer in the file that asked. Called by the driver at the node's first
    /// ask, once per worker and node (decision 18); what the plan graph decides is made then too (below).
    fn prepare(&self, call: &OperatorCall, inputs: &[&Shape], words: &mut impl Intern)
        -> Result<PreparedStep, OperatorFault>;
}

/// The run half of the kernels: computes one prepared step's output table. Store-generic at the trait, as `Run<S>`.
pub trait Kernels<S: Tables>: KernelPrepare {
    /// Runs `step` on `run`, the kernel run lent by the driver itself (`RunService<N, T, M>`, build 139's `Exec`):
    /// the kernel pulls each producer it reads through `run`'s crate-private calls, when it reads it (M7). Writes the
    /// output into the buffers; fails with `OperatorFault` (`WrongOperation` for a step another operator prepared).
    /// Called once per node the driver runs a kernel for (step 7 below).
    fn kernel<N: Kernels<S>, T: Stops<S>, M: Instruments, P: PlanInputs<S>, R: Resources>(&self, step: &PreparedStep, run: &mut KernelRun<'_, RunService<N, T, M>, S, P, R>) -> Result<(), OperatorFault>;
}

/// Build 139's file-decided early stop (`known_empty`), injected into `RunService` so an ablation is a swap, not a
/// switch. Lives in stops/interface.rs.
pub trait Stops<S: Tables>: Send + Sync {
    /// Says whether `node` is known empty in the open file without making it, in known.rs's order: kinds absent, a
    /// path test failing, an input known empty, then emptyprop's no-row and literal leaves (a leaf fills its relation
    /// through `inputs`, the relation's one fill of the file), then an input made empty already. `Empty` answers
    /// before any producer is made; `Proceed` lets `run` go on. Called once per node asked per file; `Proceed` in the
    /// cross-file run.
    fn stopped<P: PlanInputs<S>, R: Resources>(&self, plan: &PreparedProgram, node: PlanNodeId, buffers: &mut FileBuffers<S>, inputs: &mut P, resources: &R) -> StopAnswer;
}
```

**How `run` evaluates (M7, decision 11).** `RunService` is build 139's driver (`Exec`, X/finish.rs:1685-1977),
moved as it is. For one node it works in this order (`res_body`, `make_`, finish.rs:1696-1761):

| Step | What answers the node | Build 139 | `RunCounts` |
|---|---|---|---|
| 1 | already in the buffers: its table or lent view (a view whose relation is not filled yet is filled first) | `res_body` :1696-1711 | nothing |
| 2 | the cross-file run's population share, read whole by `full()`, made once | `make_` :1724-1727, population.rs:490-567 | nothing |
| 3 | a view: its relation filled, the view lent unmade | :1728-1731 | nothing |
| 4 | a seeded or constant node (`FileBuffers::seed`, the tip's `run_memo`) | :1732-1734 | nothing |
| 5 | `Stops::stopped` answers `Empty`: `NodeRows::Empty`, no producer made | :1735-1738 | nothing |
| 6 | the gate input, made whole (or its population share read), has no row: `NodeRows::Empty`, no kernel | :1739-1751 | one step run, node made |
| 7 | the node's kernel, through the injected `Kernels<S>` | :1752-1760, `body` :1978 | one step run, node made |

"Node made" sets the node's made mark, kept in the buffers across files (build 139's `exec.made`, never cleared):
`RunCounts.nodes_made` counts the nodes made for the first time in the worker during the file; `step_runs` counts
every counted run.

**The cross-file phase (decision 19).** In `RunPhase::AfterLastFile` the driver makes no node a view, marks every node
constant and keeps file-equality tests in a select (build 139's `closed_inputs`, session.rs:44-56, finish.rs:1316-1319,
:1606-1607), with first-ask records of its own (a `FileBuffers` opened for the cross-file run). `request_ended` clears
the constant memo per request, as build 139's `release_request` (batch.rs:857, closed_workers.rs:304); project calls it
after each request of a job. After `run` answers `OperatorFault` for a rule's node in a file, execute calls
`request_ended` and moves to the next rule, as build 139 drops the file's frame and releases the request
(`frame = None; exec.release_request()`, check_session.rs:1579, :1596); the bound records, made marks and answer
pages stay.

The gate input is one input of the node (frame.rs:56-66), in the frame made at the first ask (decision 12); the
screen's `Gate` (`PreparedProgram::gate`) is a different thing and `run` does not read it:

| Operator | Gate input |
|---|---|
| union | none (a union is empty only when every input is; its kernel reads them) |
| antijoin, intersection, difference, ordered-match, as-of | `left` |
| cycles, closure, follow | `edges` |
| base, select, rows, worklist | none |
| group-count over a counted select | none (it reads the select's band rows) |
| every other operator | `from` |

A kernel pulls through its `KernelRun`, whose calls are crate-private (`pub(crate)`) and are build 139's `Exec` calls.
The table lists the pulls only: a moved kernel also reads the driver's first-ask records and helpers (`view`,
`schema`, `sel`, `is_constant`, `empty_rc`, `file_exclusion`, `edge_input`, `hier`, `dom`, `admit`; e.g.
antijoin_kernel.rs:47-55, :127-133), all crate-private on the same driver:

| Call | Build 139 | What it answers | Point | `RunCounts` | Answered by |
|---|---|---|---|---|---|
| `make` | `eval` :1876-1920 | the node made whole in the order above; a view made whole once per file | `operators.run` | as the order; a view made whole: one step run | the injected set |
| `answer` | `res` :1684-1711 | the made table, or a view lent unmade | `operators.run` | as the order | the injected set |
| `probe` | `probe` :1785-1851 | the rows whose column holds a key: the population share by its pieces where `Tables::reach` allows (`Tables::pieces`), else whole; a keyed read, a view by its index, a closure by its adjacency, else made whole and cut by the per-file index | `operators.run` | as the call that answers | as the call that answers |
| `keyed`, `keyed_size` | keyed.rs:80-209 | a select, antijoin or union with one consumer read by its keys, no memo; the size a join judges by | inside `probe` | `keyed`: one step run | the standard item (decision 13) |
| `adjacency` | `lazy` :1957-1976 | a closure's adjacency, made once per file, never the closure whole | `operators.kernel.closure.adjacency` | nothing | the closure item |
| `known_empty` | `known_empty` known.rs:66-97 | whether a producer is known empty, without making it | `operators.stop` | nothing | the injected `Stops<S>` |
| `fill` | `load_fact` :2438-2467 | a relation filled the first time it is read | `operators.fill` | nothing | `PlanInputs::fill` |

**Records made at first ask (decisions 12 and 18).** Each node's bound record (`PreparedStep`: bound tests, compiled
patterns, interned literals, filters, join keys) is made by the driver at the node's FIRST ASK, once per worker,
through `KernelPrepare::prepare` with the shapes `PreparedProgram::shape` gives and the dictionary
`Resources::symbols` lends, and kept in the worker's `FileBuffers` across files, as build 139's `Exec::sel`,
`ksel_prep` and the union and antijoin `prep` keep it (finish.rs:1279-1310, :1586-1627; select_kernel.rs:341-436;
antijoin_kernel.rs:40-66). A node no file of the worker reaches is never bound. What the plan graph decides is made
at the same moment, as build 139 makes it, and kept where build 139 keeps it for the visit (`Exec`,
finish.rs:1220-1250; `Plan`'s `OnceLock`s, :491-505): the frame and consumers, each node's view form (`views`), the
graph-dependent part of the select, union and antijoin preps (the union leaves, the antijoin view key), the keyed form
(`keyed_forms`), the constant marks, the need records (`needs`, `flat`), the kind word-to-codes set (`kind_codes`,
finish.rs:3507-3515, from `PlanInputs::kind_words`) and the shared empty answers (`empties`). The emitted set is made
when the buffers first see the program (build 139's `Exec::new`, finish.rs:1300). A fault in making a record (a
pattern that does not compile among them) is the node's answer in each file that reaches the node, as in build 139.
`replace`, `source-matches` and `capture` compile their pattern inside the kernel, after `from` is made
(finish.rs:2286-2289, :2304-2320, :3316-3319).

**Who can write a kernel (decision 13).** `PreparedStep` and `KernelRun` have no public constructor, reader or
writer, and a kernel's pulls are crate-private, so only this crate's items are kernels. `KernelsService::with` swaps
one operator's kernel for a set this crate makes, in its tests; an edge composes the standard set. A kernel handed a
step another operator prepared answers `OperatorFault::WrongOperation`.

### 5.2 Ports (what the crate needs or implements)

```rust
/// What `run` reads besides its own nodes: one file's relations and the run's carried rows. Implemented by execute
/// (a file) and project (after the last file). Handles, not readers: `run` makes each reader from its store.
pub trait PlanInputs<S: Tables> {
    /// The file's tree, read through `TreeRead`.
    type Tree: TreeRead;
    /// Fills `relation` for this file with what `demand` says is needed (the relation's entry of
    /// `PreparedProgram::demands`), writing through `buffers` (never the store itself). Called once per relation per
    /// file, the first time a kernel, a view or a stop leaf reads it (the tip's `load_fact`).
    fn fill(&mut self, relation: RelationInput, demand: &Demand, buffers: &mut FileBuffers<S>);
    /// The handle of a relation `fill` already filled in this file. Called once per input per kernel run.
    fn facts(&self, relation: RelationInput) -> FactRows<S::Table>;
    /// The rows carried at a frontier place (what crosses between files).
    fn frontier(&self, place: FrontierPlace) -> HeldRows<S::Table>;
    /// A host relation's rows for this request.
    fn hosted(&self, number: HostedNumber) -> HeldRows<S::Table>;
    /// An observed rule's rows bound to an observation place.
    fn observation(&self, place: BoundObservationPlace) -> HeldRows<S::Table>;
    /// The file's tree.
    fn tree(&self) -> &Self::Tree;
    /// Which phase this run is: `File` (with the file's path word) or `AfterLastFile` (with the admitted subjects).
    fn phase(&self) -> RunPhase<'_>;
    /// The bound language's kind words, indexed by the tree's kind code (build 139's `run.kind_sym`); `&[]` in the
    /// cross-file run.
    fn kind_words(&self) -> &[CellWord];
    /// The bound language's field words, indexed by the tree's field code (build 139's `run.field_sym`); `&[]` in the
    /// cross-file run.
    fn field_words(&self) -> &[CellWord];
}

/// What a kernel borrows besides rows: the file's bytes, the worker's dictionary, paths and rendering.
/// Implemented by execute and project.
pub trait Resources {
    /// The text of a path word, for path tests.
    fn path(&self, word: CellWord) -> TextBytes<'_>;
    /// Renders the requested nodes through the language, or `OperatorFault` when it refuses; the render-syntax
    /// kernel asks one request per row, as build 139 does (decision 15). An `Unsupported(RenderReason)` outcome is
    /// the node's `OperatorFault::UnsupportedRender { context, reason }`, printed as build 139's
    /// "unresolved render in {context}: {reason}" (packet.rs:484).
    fn render(&mut self, requests: RenderRequests<'_>) -> Result<RenderOutcomes, OperatorFault>;
    /// The open file's bytes.
    fn source(&self) -> OpenFileBytes<'_>;
    /// The worker's dictionary, lent per kernel run, for words a kernel makes and for a node's bound record at its
    /// first ask.
    fn symbols(&mut self) -> &mut Dictionary;
}
```

### 5.3 Factories (how an edge builds it)

```rust
impl<I: Instruments> PrepareService<I> {
    /// Builds the prepare with `instruments`, the measuring kit (`InstrumentsOff` in default builds); it binds
    /// nothing, so it holds no kernel set and no comparisons (decision 20). Called once by the edge.
    pub fn new(instruments: I) -> Self;
}
impl<K: KernelPrepare, T: Send + Sync, I: Instruments> RunService<K, T, I> {
    /// Builds the run from `kernels` (`Kernels<S>` for the run and `KernelPrepare` for each node's bound record at its
    /// first ask), `stops` (`Stops<S>`) and `instruments`; it implements `Run<S>` for every store. Called once by the
    /// edge.
    pub fn new(kernels: K, stops: T, instruments: I) -> Self;
}
impl<I: Instruments> OperatorCatalogService<I> {
    /// Builds the catalog over its static tables, with the measuring kit. Called once by the edge.
    pub fn new(instruments: I) -> Self;
}
impl<I: Instruments> CompareService<I> {
    /// Builds the comparisons over the 14 function items, with the measuring kit. Called once by the edge.
    pub fn new(instruments: I) -> Self;
}
impl<C: Compare + Clone + Send + Sync, I: Instruments> KernelsService<C, I> {
    /// Builds the standard 34 kernels over `compare` (the comparisons each item's prepare binds its tests with), with
    /// the measuring kit. Called once by the edge and handed to `RunService` (decision 20).
    pub fn new(compare: C, instruments: I) -> Self;
    /// Swaps the kernel of one operator for `other`, a set this crate makes, keeping the rest; for the crate's tests
    /// (decision 13).
    pub fn with<X: KernelPrepare>(self, name: OperatorName, other: X) -> Swapped<Self, X>;
}
impl<I: Instruments> StopsService<I> {
    /// Builds build 139's file-decided stop, with the measuring kit. Called once by the edge.
    pub fn new(instruments: I) -> Self;
}
```

### 5.4 Key types

```rust
/// The program plan writes: nodes with their calls and inputs, emits and holds. Built by plan, read by `prepare`.
pub struct LogicalProgram<'p>;
impl<'p> LogicalProgram<'p> {
    /// An empty program.
    pub fn new() -> Self;
    /// Adds a node and answers its id.
    pub fn node(&mut self, node: LogicalNode<'p>) -> PlanNodeId;
    /// Declares the shape of an input that is not a node (a relation, the tree, a frontier, an observation, a host
    /// relation) before a node reads it; without it `prepare` cannot compute shapes.
    pub fn input(&mut self, input: PlanInput<'p>, shape: Shape);
    /// Marks `node` as the emit of `rule`.
    pub fn emit(&mut self, rule: RuleOrdinal, node: PlanNodeId);
    /// Keeps `node` made across the file (a node another phase reads).
    pub fn hold(&mut self, node: PlanNodeId);
    /// The nodes, in order.
    pub fn nodes(&self) -> &[LogicalNode<'p>];
}

/// The plan `prepare` makes (node graph, shapes, summaries, demands, subject scopes), then read by screen, execute and
/// programs; `Send + Sync`. Each node's bound record and the records build 139 makes at a node's first ask live in the
/// worker's buffers (decisions 12, 18).
pub struct PreparedProgram;
impl PreparedProgram {
    /// A node's typed call, so the screen derives its tests from the plan's steps.
    pub fn call(&self, node: PlanNodeId) -> &OperatorCall;
    /// A node's producer nodes, in input order; with `call` the whole step graph.
    pub fn inputs(&self, node: PlanNodeId) -> &[PlanNodeId];
    /// The screen's logical gate: which inputs must have a row for the node to answer; `run` reads the frame's one
    /// gate input instead (section 5.1).
    pub fn gate(&self, node: PlanNodeId) -> &Gate;
    /// A node's output shape, computed once in `prepare`.
    pub fn shape(&self, node: PlanNodeId) -> &Shape;
    /// A node's screening summary (lineage, row failures, its typed test), read by the screen.
    pub fn summary(&self, node: PlanNodeId) -> &StepSummary;
    /// Whether a node keeps every row or only rows whose subject column is admitted (the cross-file run).
    pub fn subject_scope(&self, node: PlanNodeId) -> SubjectScope;
    /// What every rule's inputs demand of the file, together.
    pub fn demands(&self) -> &[InputDemand];
    /// What one rule's inputs demand, so execute fills only what the enabled rules read.
    pub fn rule_demands(&self, rule: RuleOrdinal) -> &[InputDemand];
    /// The rules a fault refused; the rest of the pack runs.
    pub fn refused(&self) -> &[RuleFault];
}
impl Default for PreparedProgram {
    /// The empty program: no node, no demand, no refused rule. Programs' bind holds it when `Prepare::prepare`
    /// faulted (ledger L63, L72), so every read answers empty and no node is asked.
    fn default() -> Self;
}

/// One worker's store, the bound and first-ask records of one `PreparedProgram`, and per-node tables for the file being
/// run; the store is opened here from the injected factory and ends with the buffers, on that worker. A worker opens
/// one per language it scans (and one for the unclaimed set), beside that language's bound programs, as build 139
/// makes a fresh `Exec::new(&plan)` per reader visit (check_session.rs:990); the cross-file run opens its own.
pub struct FileBuffers<S: Tables>;
impl<S: Tables> FileBuffers<S> {
    /// Opens the worker's store from `stores` with the worker's memory share. Called once per worker and program.
    pub fn open(stores: &impl StoreFactory<Store = S>, share: WorkerShare) -> Self;
    /// A node's rows: `Materialized`, `Empty` or `Absent`; the reader is made once per call and held for a loop.
    pub fn rows(&self, node: PlanNodeId) -> NodeRows<'_, S>;
    /// The open file's run and made counts, read by execute before `ended()`.
    pub fn counts(&self) -> RunCounts;
    /// Seeds a node's result from a reuse memo, so the node is not made again (M17).
    pub fn seed(&mut self, node: PlanNodeId, table: S::Table);
    /// Ends the file: releases its tables and resets its per-file state. Called by execute once per file.
    pub fn ended(&mut self);
    /// Prepares a fill's shape in the worker's store.
    pub fn prepare(&mut self, shape: &Shape) -> S::Prepared;
    /// A fill's writer in the worker's store, finished by the caller.
    pub fn write(&mut self, prepared: &S::Prepared, rows: RowCount) -> S::Writer;
    /// A table kept past the file, written at exactly its room (build 139's `Table::retained`).
    pub fn write_retained(&mut self, prepared: &S::Prepared, rows: RowCount) -> S::Writer;
    /// Opens a language fill's `Filler`, handed to the language; the word map is read when the fill ends.
    pub fn write_filled(&mut self, prepared: &S::Prepared, rows: RowCount) -> S::Filler;
    /// Ends a language fill, translating its lent words with the word map as it stands after the fill; a
    /// `TableError` is the fill implementer's to answer.
    pub fn filled(&mut self, filler: S::Filler, words: &WordMap) -> Result<S::Table, TableError>;
    /// A reader of a filled table, borrowing the table and not the buffers.
    pub fn read<'t>(&mut self, table: &'t S::Table) -> S::Reader<'t> where S: 't;
    /// A rule's answer rows, written once by execute, typed, straight into the packed rows (M1; build 139's `typed`).
    pub fn write_answers(&mut self, prepared: &S::Prepared, rows: RowCount) -> S::AnswerWriter;
    /// What crosses, packed once per file per crossing (M3), handed what build 139's `World::carry` reads: the
    /// file, the columns the cut reads and the caller's `CarryNumbers`; a `TableError` is the caller's to answer.
    pub fn pack<N: CarryNumbers>(&mut self, table: &S::Table, file: CellWord, columns: &[ColumnNumber], numbers: &mut N) -> Result<S::Packed, TableError>;
    /// A file's share of the project population, or the cross-file run's joined blocks, as a table of the step's
    /// prepared shape (M5); a piece of another shape is `TableError::ShapesDiffer`, zero pieces an empty table; a
    /// `TableError` is project's to answer.
    pub fn population(&mut self, prepared: &S::Prepared, packed: &[&S::Packed]) -> Result<S::Table, TableError>;
    /// Gives a table's columns back to the worker's pool.
    pub fn release(&mut self, table: S::Table);
    /// Clears the constant memo at the end of a request (build 139's `release_request`); called by project after each
    /// request of a job and by execute after a rule's fault in a file. The bound records stay.
    pub fn request_ended(&mut self);
}

/// A bound comparison: a pattern or literal compiled once in `bind`.
pub struct BoundComparison;
impl BoundComparison {
    /// Tests one word and keeps no answer (the kernels' answers per `TextId` are the answer pages in `FileBuffers`).
    pub fn holds(&self, text: TextBytes<'_>) -> PredicateOutcome;
}

/// The steps a call reads, in written order, as `OperatorCatalog::inputs` answers them (build 139's `Vec<StepNumber>`).
pub struct StepInputs(pub Vec<StepNumber>);

/// One operator call with typed arguments; the one list of the 34 operators, generated with `OperatorName`.
pub enum OperatorCall {
    /// A select: sources, columns and a condition per source.
    Select(SelectArguments),
    /// An antijoin: left rows with no partner on the right.
    Antijoin(AntijoinArguments),
    /// A union of input steps.
    Union(UnionArguments),
    // .. the other 31 operators, each with its argument struct as listed in api.txt.
}

/// An antijoin's arguments, the tip's fields: plan writes each input by step number and each column by name.
pub struct AntijoinArguments {
    /// The step whose rows are kept.
    pub left: StepNumber,
    /// The step whose rows knock left rows out.
    pub right: StepNumber,
    /// The left key columns.
    pub left_on: Vec<ColumnName>,
    /// The right key columns, matched in order.
    pub right_on: Vec<ColumnName>,
}

/// What a `where` or `extend` holds; plan writes it, the kernels evaluate it.
pub enum PlanExpression {
    /// A column of the step's input.
    Column(ExpressionColumn),
    /// A constant.
    Literal(PlanConstant),
    /// A comparison of two expressions.
    Compare(RowComparison),
    /// A function call, naming a `Function`, never a text.
    Call(FunctionCall),
    // And, Or, Not and the rest, as listed in api.txt.
}

/// A node's rows as the buffers hold them.
pub enum NodeRows<'b, S: Tables + 'b> {
    /// The node made a table; this is the store's reader of it.
    Materialized(S::Reader<'b>),
    /// The node ran, or its gate emptied it, and answered no row; no table was made.
    Empty,
    /// The node was not run in this file.
    Absent,
}

/// Which rows a node keeps in the cross-file run; two cases instead of an `Option`.
pub enum SubjectScope {
    /// Every row.
    AllRows,
    /// Only rows whose subject in this column is admitted.
    AdmittedBy(ColumnNumber),
}

/// Why an operator call cannot be prepared or run; 22 cases, none naming another crate's fault.
pub enum OperatorFault {
    /// A parameter or literal the call needs was not bound.
    Unbound,
    /// A pattern that does not compile, with the regex crate's reason.
    InvalidPattern {
        /// The pattern as written.
        pattern: LiteralText,
        /// Why it does not compile.
        reason: RegexReason,
    },
    // NoSuchColumn and the other cases, as listed in api.txt.
}
```

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-OPERATORS-1 | Each node's bound record (bound tests, compiled patterns, interned literals, filters, join keys) MUST be made by the driver at the node's FIRST ASK, once per worker, and kept in the worker's `FileBuffers` across files, as build 139's `Exec::sel`/`ksel_prep`/`prep` keep it; `Prepare::prepare` MUST make only the node graph, shapes, summaries, demands and subject scopes, once per worker and language, at the worker's first file of that language; a bad pattern MUST fault in the files that reach the node, as today; the prepared plan MUST NOT change while files run. | tests `binds_once_per_worker_at_first_ask`, `bad_pattern_faults_in_the_files_that_reach_the_node`, `prepared_program_is_send_sync` |
| REQ-OPERATORS-2 | `run` MUST make only what is read, as build 139's `Exec::eval`: a kernel pulls each producer it reads when it reads it, a producer no kernel reads stays `Absent`, the keyed antijoin probes its right side by the left's distinct keys without making it whole, and a node `Stops` empties MUST answer before any producer is made and make no table; in the cross-file phase it MUST make no node a view and mark every node constant (build 139's `closed_inputs`), `FileBuffers::request_ended` MUST clear the constant memo, and the tree's kind and field codes MUST be read as words through `PlanInputs::kind_words`/`field_words`. | tests `stop_and_gate_answer_before_the_kernel`, `producer_not_read_is_absent`, `keyed_antijoin_does_not_make_its_right_whole`, `stops_kinds_absent`, `stops_file_test_fails`, `stops_no_rows_leaf`, `stops_literal_absent_leaf`, `one_path`, `proceeding_stops_keep_findings`, `cross_file_phase_makes_no_view_and_marks_constants`, `request_ended_clears_the_constant_memo`, `kind_and_field_words_come_from_plan_inputs` |
| REQ-OPERATORS-3 | Each relation MUST be filled at most once per file, the first time a kernel, a view or a stop leaf reads it, with the plan's demand for it, written into the worker's store through the buffers. | tests `fill_once_per_relation_per_file`, `stops_no_rows_leaf`, `stops_leaf_order` |
| REQ-OPERATORS-4 | Each operator MUST have one definition (name, arguments, columns, screening summary, code) in one item directory (`operator_catalog/collections/operators/<name>/`); no operator MUST ever be chosen by matching text. | tests `every_name_round_trips`, `shape_from_inputs_only`, `text_maker_refused_as_a_test`; Tastemaker `operator-meaning-once` |
| REQ-OPERATORS-5 | Tables MUST be made in the store `FileBuffers::open` makes, on the worker's thread, from the injected factory; the store ends with the buffers; nothing MUST be read or kept outside the call. | tests `file_buffers_keep_their_tables_on_the_worker`, `allocations_independent_of_cell_count` |

## 7. Behaviour

```gherkin
Feature: prepare a program once per worker and language; bind a node at its first ask

  Scenario: literals and patterns are bound once per worker, at the node's first ask
    Given a logical program with a glob test on one column, prepared with the worker's dictionary
    When run asks the node in the worker's first file that reaches it
    Then the glob is compiled once into the node's bound record in the worker's buffers
    And running the node on many more files compiles nothing again

  Scenario: a bad pattern faults in the files that reach the node
    Given a select whose regex does not compile
    When prepare is called
    Then it answers the prepared program
    And run answers OperatorFault::InvalidPattern for that node in each file that reaches it
    And a file whose run never asks the node answers as build 139

  Scenario: a text maker is refused as a test
    Given Compare::bind asked to bind the text maker pascal as a test
    When bind is called
    Then it answers OperatorFault::WrongTest, and Function names no other function

  Scenario: a rule's fault refuses only that rule
    Given a program whose node for one rule faults
    When prepare is called
    Then refused names that rule and every other rule's nodes are prepared

Feature: run a node for one file

  Scenario: a node the file alone empties
    Given a node whose kinds are absent from the open file
    When run is asked for the node
    Then Stops answers Empty before any producer is made
    And the node's rows are NodeRows::Empty and no table is made

  Scenario: an empty gate input ends the node before its kernel
    Given an antijoin whose left is made with no row in the file
    When run is asked for the antijoin
    Then it answers NodeRows::Empty, adds one step run and enters no kernel
    And its right side is NodeRows::Absent

  Scenario: producers are pulled
    Given an emitted node that reads two producers
    When run is asked for the emitted node
    Then each producer is made at most once, when its reader's kernel asks for it
    And a producer the kernel does not read stays NodeRows::Absent

  Scenario: the keyed antijoin probes its right side
    Given an antijoin whose right side is a select with one consumer
    When run is asked for the antijoin
    Then the right side is read by the left's distinct keys and is not made whole
    And the rows equal those of the run with the right side made whole

  Scenario: the cross-file phase makes no view
    Given a FileBuffers opened for the cross-file run and inputs answering RunPhase::AfterLastFile
    When run is asked for a select over a view-able relation with a file-equality test
    Then no node is made a view, every node is constant, and the file-equality test is kept
    And request_ended clears the constant nodes before the next request

  Scenario: after a fault the next rule runs
    Given a rule whose node faults in a file
    When execute calls request_ended and asks the next rule's node
    Then the next rule's rows equal build 139's and the faulted node's bound record is kept

  Scenario: a relation is filled once
    Given two steps that read the same relation in one file
    When both are run
    Then PlanInputs::fill is called once for that relation

  Scenario: a stop leaf's fill is the relation's one fill
    Given a node over a relation with rows, whose no-row leaf Stops checks
    When run is asked for the node
    Then the leaf fills the relation and the kernel reads it filled, with no second fill

  Scenario: a swapped kernel
    Given KernelsService::new(C, I).with(OperatorName::Select, other), handed to RunService::new
    When a select node is run
    Then other answers it and every other operator runs the standard kernel

  Scenario: stops that always proceed
    Given a stops value that always answers Proceed
    When the crate's fixture programs run
    Then the findings are the same as with StopsService

Feature: the catalog and comparisons

  Scenario: every name round-trips
    Given OperatorCatalogService
    When word and then find are called for each of the 34 written names
    Then find answers Named with the same name; base and an unknown word answer Unknown

  Scenario: a call's input steps
    Given a select over steps 2 and 0 and a union of step 1 with itself
    When inputs is asked of each
    Then it answers 2, 0 for the select and 1, 1 for the union

  Scenario: a comparison holds
    Given Compare::bind(glob_any, "*.src") answering a BoundComparison
    When holds is asked of a matching and a non-matching word
    Then it answers the two outcomes

Feature: measuring points

  Scenario: every point entered and left
    Given every service built with RecordingInstruments
    When the crate's fixture programs run
    Then each of the 12 operators points is entered and left

  Scenario: zero cost off
    Given every constructor handed InstrumentsOff
    When the contract runs
    Then every contract row still passes
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| perf row 16: scalar test pushed into the scan | select item | `SelectArguments` keeps a condition per source; bound at the node's first ask |
| row 21: literal glob compiled once per worker, answer reused per interned subject (57.226 to 36.237) | compare/bound_comparison in the node's bound record; the answer pages in `FileBuffers`, kept by `ended()` | `KernelPrepare::prepare(.., &mut impl Intern)` at first ask, `TextId` |
| row 22: columns and indexes set up once per file version; symbol tests bound once | `FileBuffers` per-file indexes, reset by `ended()` | `PlanInputs::facts -> FactRows<S::Table>`, `tree()` |
| row 30: equijoin bound once per worker, at the node's first ask; joins read base views | select item | `KernelPrepare::prepare` at first ask; `PlanInputs` readers in place |
| row 32: filters compiled once per worker, at the node's first ask; row-id lists borrow the provider's index | select item | `KernelPrepare::prepare` at first ask; the table's `TableRead::rows_of` (a borrow) |
| row 36: every step made whole once per file, except a step its one consumer reads by key (keyed.rs:3-10) | `run/service.rs` and `KernelRun`, `FileBuffers` until `ended()` | `Run::run`; `fill` once per relation per file |
| row 41: known-empty before the step bracket; flat per-node data | the frame and need records, made at first ask and kept in `FileBuffers`; `StopsService` | the frame's gate input, `empty_when`, `Stops<S>` |
| row 42: union and antijoin kernels; no system call per step | union, antijoin items; scratch in `FileBuffers` | `KernelPrepare::prepare`, `Kernels::kernel` |
| row 43: two select kernels | select item | `PreparedStep` per node, made at its first ask |
| row 23: subject scope | `PreparedProgram::subject_scope` | `subject_scope`, `AdmittedSubjects` |
| row 3 (shared with languages and language): general relation forms in place of language-only ones | the fill's demand | `Demand`, `PlanInputs::fill` |
| row 35 (shared with screen and plan): step summaries decide pairs | `PreparedProgram::call`, `summary`; `OperatorCatalog::inputs` | `call`, `inputs`, `StepSummary` |
| rows 12, 20, 25, 37, 38 (shared with execute, plan, programs, store, screen): fill on first use, one shared plan, typed plan, pools, empty-run propagation | `PlanInputs::fill` is a pull; constant nodes kept in `FileBuffers`; typed `LogicalProgram`; store opened in `FileBuffers`, released at `ended()`; `Gate` per node | `PlanInputs::fill`, `FileBuffers::seed`, `LogicalProgram`, `NodeRows::Empty` |
| row 13 (parked, a later perf iteration): frozen prepared set shared by every worker | `PreparedProgram: Send + Sync` | `PreparedProgram` |
| row 47 (room only): release after last reader | released at `ended()` as build 139 does | `FileBuffers::ended` |

| Mechanism it must not change | Why |
|---|---|
| M7: `run` evaluates as `Exec::eval`: producers pulled inside a kernel when read, keyed probes, `make_`'s order of stop and gate | build 139's evaluation order and its measured cost (sheet 7a) |
| M8: `PreparedProgram` made per worker and language, at the worker's first file of that language; each node's bound record at its first ask (owner D1) | as build 139 binds per visit of a reader that has files and makes a node's records at its first ask; one shared plan is a later perf iteration |
| M17: `FileBuffers::seed` | constant nodes kept for the file |
| M6 is removed: no `column_into` | the keyed antijoin reads its probe keys through the store's `Copy` cursor and dedups through `distinct`; no cell is copied out |
| M25 (KEEP): variant C readers, cursors, prepared shapes and `distinct` on the hot path | measured -0.068% fastapi, -0.294% dagster instructions, findings equal |
| M39 (RELOCATE): each operator's screening meaning | operators' `Gate` and `StepSummary` carry the operator's part; the screen keeps its witness algebra |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| instructions in `ryo_operators` and the program total (Callgrind exclusive Ir, median of 3) | fastapi, dagster, hono, ripgrep, root | +0.2% or less |
| allocator calls | same five workloads | +0.5% or less per workload |
| every per-step point (`operators.kernel.<word>`, `operators.run`, `operators.stop`, `operators.fill`, `operators.kernel.antijoin.probe`, `operators.kernel.select.band`, `operators.kernel.closure.adjacency`, `operators.render`) | fastapi, dagster | +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff |
| one-worker CPU: fastapi 1.990 CPU-s (NF 1.67%), Django 8.195 (1.30%), pandas 10.260 (1.85%), dagster 18.167 (0.75%), hono 0.749 (1.55%), vite 1.327 (0.49%), ripgrep 0.394 (1.64%), clap 0.462 (2.34%) | build 139 median, re-measured in the same window | `median(new) <= median(build 139) x (1 + NF)` |
| ten-worker wall: fastapi 807.1 ms (3.95%), Django 1,898.9 (1.90%), pandas 2,141.9 (2.58%), dagster 4,385.3 (1.15%), hono 189.6 (5.32%), vite 328.7 (10.55%), ripgrep 117.7 (8.84%), clap 129.2 (16.36%) | same | same rule |
| peak heap, one worker: fastapi 240.0 MiB, Django 386.1, pandas 361.3, dagster 419.3, hono 94.2, vite 97.6, ripgrep 95.5, clap 67.9 (NF 0.00% each) | same | same rule |
| peak heap, ten workers: fastapi 704.8 MiB (0.52%), Django 1,411.6 (1.18%), pandas 1,337.6 (0.07%), dagster 1,492.5 (0.19%), hono 305.9 (1.98%), vite 330.8 (1.24%), ripgrep 285.4 (1.50%), clap 249.5 (0.20%) | same | same rule |
| warm rerun and one edit (brief.md section 2 lists each cell and floor) | same | same rule |
| findings | the twelve workloads; the reference linters' parity: cases 12,770 of 13,167, 2,644 of 2,687, 1,015 of 1,015 | unchanged |
| test-only symbols in the release images | 0 | 0 `Crossings`, `CountingStore`, `CountingAllocator`, `profile_tools`, `RecordingInstruments` symbols |

Expected improvements: variant C's table reads (-0.068% fastapi, -0.294% dagster instructions, inside the window's
noise, so shown in G1 only); no column copies at the antijoin's keyed read (119,471 `owned_column_into` calls and
2,007,200 copied cells on dagster go). The frozen prepared set (row 13) is not delivered by this build (M8): the
ten-worker targets 0.276 / 0.842 / 1.090 / 1.668 s (fastapi / Django / pandas / dagster) are owed to the later perf
iteration.

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `PrepareService::new` | `I: Instruments` (it binds nothing: decision 20) | edges (`Linter::new`, `query::run`, the command line's `resources::run`); programs' `Bind` holds `Prepare` (execute calls it through `Bind`) |
| `RunService::new` | `K` (`Kernels<S>` for the run, `KernelPrepare` for each first-ask bound record), `T` (`Stops<S>`), `I: Instruments` | the edges; execute holds `Run<S>`; project runs the cross-file program through `Run::run` |
| `OperatorCatalogService::new` | `I: Instruments` | the edges; ryoql and plan hold `OperatorCatalog` |
| `CompareService::new` | `I: Instruments` | the edges; plan holds `Compare`; handed to `KernelsService::new` |
| `KernelsService::new` | `C: Compare + Clone + Send + Sync` (the comparisons), `I: Instruments` | the edges; handed to `RunService::new` |
| `KernelsService::with`, `Swapped::with` | the operator and the kernel set that answers it, a set this crate makes | the crate's tests (decision 13) |
| `StopsService::new` | `I: Instruments` | the edges; handed to `RunService::new` |

Every collaborator is a generic parameter, never `dyn` (only `&mut dyn TableFill`, the fill sink, is allowed).

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a store | opened in `FileBuffers` from the injected `StoreFactory`; `FileBuffers::store` is `pub(crate)` |
| the kernel set, the comparisons, the stops | `K`, `T` through `RunService::new`, `C` through `KernelsService::new` |
| a clock, a scheduler, another crate's service, a global or `static` mutable, a `OnceLock`, a file | none needed |
| a measuring kit, a tool, `ryo_profile`, a step ledger | `I: Instruments` through every constructor |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| the `sw!` macro, `VEC_OLD_UNION`, `VEC_OLD_ANTIJOIN`, `VEC_OLD_SELECT` | one path |
| `VEC_STEP_TIME` (`step_clock`) | the kit at `operators.kernel.<word>` |
| `VEC_EMPTY_WHY` | dead at build 139 (`timed_body` reads it under `if false`, finish.rs:1768): not carried |
| `VEC_NO_KNOWN`, `VEC_NO_EMPTYPROP`, `VEC_NO_FILECONST` at the file-decided stop | the injected `Stops`: a stops value that always answers `Proceed` reproduces that ablation by swap; their reads inside kernels (keyed.rs:99, :174, :179; `VEC_NO_FILECONST` at filter_order.rs:44, through `filter_order::file_fails`, which select_kernel.rs:454, :504, :588 call) take the unset side |
| `VEC_NO_SEMI`, `VEC_NO_KEYED_READ`, `VEC_NO_KEYED_JOIN`, `VEC_NO_AXISWALK`, `VEC_ESEL_NO_ZERO`, `VEC_ESEL_NODES` (select_kernel.rs:595), `VEC_EAGER_VIEW`, `VEC_NO_FACTVIEW` | one path: the unset side |
| text dispatch on an operator's name (`Exec::step`, `visit_slots`, `frame::Op`) | the generated match over `OperatorCall` in `KernelsService` |

The only cargo feature is the test-only `fixtures` (listed in `test-only-features`). Build 139 has no `profile` feature
(its executor features are `fixtures` and `pair-diagnostics`); main's `take_counters` is not carried.

| Measuring point | Where | Rows in / out |
|---|---|---|
| `operators.prepare` (`Prepare`) | around one `prepare` call | yes: logical nodes in, prepared nodes out |
| `operators.prepare.<word>` (`PrepareStep`) | the run driver (`RunService`), around `KernelPrepare::prepare` at a node's first ask | no |
| `operators.compare.bind.<function>` (`Bind`) | `CompareService::bind` | no |
| `operators.catalog.shape` (`Shape`) | `OperatorCatalogService::shape` | no |
| `operators.run` (`Run`), per step | around a node asked of `run`, and around each node a kernel makes, answers or probes through `KernelRun` (build 139's ledger entered `res`, `eval`, `probe`) | yes: the node's rows out (a probe's rows) |
| `operators.stop` (`Stop`), per step | around one `Stops::stopped` | no; `StopsService` reports each `Empty` through `Instruments::outcome` at `operators.stop` |
| `operators.fill` (`Fill`), per step | around `PlanInputs::fill` | yes: the filled relation's rows out |
| `operators.kernel.<word>` (`Kernel`), per step | around `Kernels::kernel` in the run driver | yes: rows in are the rows of each input the kernel read whole or by key (a view read in place and an adjacency count none), the node's rows out |
| `operators.kernel.antijoin.probe` (`Probe`), per step | inside the antijoin item, with the kit `KernelsService` hands it, per antijoin run | no |
| `operators.kernel.select.band` (`Band`), per step | inside the select item, with the same kit, per select run with a probed side | no |
| `operators.kernel.closure.adjacency` (`Adjacency`), per step | inside the closure item, with the same kit, per closure node per file | no |
| `operators.render` (`Render`), per step | inside the render-syntax item, with the same kit, per render-syntax run | no |

The points are one enum, `OperatorsPoint` (`run/types.rs`), with `From<OperatorsPoint> for PointName`.

Places with deliberately no point: operator word lookup (`find`, `word`; per token); expression evaluation (per row);
function calls (14 functions; per row); a bound test's answer page in `FileBuffers` (per element); the select row
filter (per row); the antijoin knock-out (per row); interning a word inside a kernel (per token). All are measured out of
process, by crate.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | is `run` generic over the store, with the store in the worker's buffers | `Run<S>`, generic at the trait; the store lives in the worker's `FileBuffers`, opened from the injected factory | Accepted | no table type in the contract, no indirect call per input, tables freed on the worker that made them |
| 2 | are the two calls the whole contract | yes: shape, gate and screening are reads of `PreparedProgram`, with `OperatorCatalog` and one compare call beside them | Accepted | the other reads execute nothing |
| 3 | two "plans" (main's `PlanUseCase::plan` beside the `plan` crate) | renamed `Prepare::prepare` and `PreparedProgram` on every listing | Made | one name per concept |
| 4 | the `derived` crate (ordering and views for three operators) | folded into closure, cycles, ordered_dfs and ordered_match, its three promises carried as tests; the fault gets two typed cases | Accepted | it served only those operators; the fault names no other crate |
| 5 | operators importing `relations` | no import: the tree's `NodeColumn` is in domain/tree, so a tree input names its columns with no catalog import | Made | operators sits below relations |
| 6 | main's `PlanInputs::roots` and `Candidates` | replaced by the tree input (`PlanInput::Tree` read through `TreeRead`) | Made | one way to read the tree |
| 7 | where `RewritesItem` (main's plan-time rewrites) lives | `prepare/collections/rewrites/`, the concept that runs them, when they are built (not in this build: decision 17) | Accepted | the domain design places a collection with the concept that runs it |
| 8 | a step's inputs and its output share one store | the inputs hand over handles and the run makes its readers; `fill` takes the buffers that hold the store | Accepted | nothing aliases the store |
| 9 | the step ledger writing a file from this domain crate | moot: the ledger is dropped; the measuring kit's points replace it (profiling.md section 7) | Accepted | no I/O in the domain |
| 10 | `FileBuffers::store` lending the worker's store to its owner | no lend: the store enters only through the injected `StoreFactory`; `store` is `pub(crate)`; callers use the buffers' `prepare`, `write`, `read`, `write_answers`, `pack`, `population`, `release` | Accepted | owner: "that should be DI'd in"; check-di.py passes with no way around it |
| 11 | how `run` evaluates and what a kernel pulls through (S6) | build 139's driver moved as it is: `make_`'s order (made, population, view, seed, `Stops`, the one gate input, the kernel); a kernel pulls each producer when it reads it through `KernelRun`'s crate-private calls on the driver (`RunService<K, T, I>`): make, answer, probe, keyed, adjacency, known-empty, fill; `Stops::stopped` takes `&mut` inputs and the resources, since a leaf fills and a path test reads the path | Made | M7 (REVERT): build 139's evaluation order and early exits, with no mechanism invented |
| 12 | when the graph-dependent records are made (frame, consumers, view, keyed and union forms, antijoin view key, need records, empty answers) | at the node's first ask, by the driver, kept in the worker's `FileBuffers` across files, as build 139's `Exec` and `Plan` keep them (finish.rs:491-505, :1220-1250); the emitted set when the buffers first see the program (finish.rs:1300); a fault is met in the file that reaches the node | Made | build 139's first-ask preparation moved as it is (mechanisms.md M8, REVERT); `RunService` is shared (`Run<S>: Sync`, `run(&self, ..)`), so the worker's state is its buffers |
| 13 | who can write a kernel, and who answers a keyed read | only this crate's items: `PreparedStep` and `KernelRun` stay opaque, `with` swaps in the crate's tests; a keyed read runs the standard item, as build 139's `keyed` calls the select, antijoin and union forms directly; a step another operator prepared answers `WrongOperation` | Made | the kernels' pulls are crate-private; no public surface for them in this build |
| 14 | the meaning of the 14 functions | build 139's arms of `call` (finish.rs:4180-4278; `numeric_gte` and `float_text_gte` compare as f64); main's family items give the shape, and a main case row on which build 139 answers otherwise is restated to build 139's answer | Made | answers equal build 139's on every workload by construction; main's exact integer ordering is a later change |
| 15 | how the render-syntax kernel calls `Resources::render` | once per row with one request, as build 139 calls `Provider::render` (finish.rs:2359); the call keeps main's list shape | Made | a batch per set is a mechanism build 139 does not have |
| 16 | how plan reads a call's input steps (S7) | `OperatorCatalog::inputs(&OperatorCall) -> StepInputs`, build 139's `finish_plans::inputs` moved: written order, a step read twice named twice | Made | one definition, read by plan and by prepare; build 139 has no renumbering of a call's steps here |
| 17 | main's four plan-time rewrites (existence_probe, keyed_select, ordered_existence, tree_probe) | not built in this build; their files stay on main | Made | build 139 rewrites nothing at prepare (its equivalents are plan's existence marks and the run-time keyed read); main's rewrites read the left-behind `Lowering` |
| 18 | when each node's bound record (bound tests, compiled patterns, interned literals, filters, join keys) is made | by the driver at the node's FIRST ASK, once per worker, and kept in the worker's `FileBuffers` across files, as build 139's `Exec::sel`/`ksel_prep`/`prep` keep it (finish.rs:1279-1310, :1586-1627); `Prepare::prepare` makes only the node graph, shapes, summaries, demands and subject scopes, once per worker and language at the worker's first file of that language (M8; execute decision 2); a bad pattern faults in the files that reach the node, as today | Made | the code's way (owner D1: "1. im not folowing"; an unagreed mechanism goes back to the code) |
| 19 | the cross-file phase and the end of a request | in `RunPhase::AfterLastFile` the driver makes no node a view, marks every node constant and keeps a select's file-equality tests, with first-ask records in a `FileBuffers` opened for the cross-file run; `FileBuffers::request_ended` clears the constant memo per request and after a rule's fault in a file | Made | a reading of the code: build 139's `closed_inputs` (session.rs:44-56, finish.rs:1316-1319, :1606-1607) and `release_request` (batch.rs:857, closed_workers.rs:304, check_session.rs:1579, :1596) |
| 20 | who holds the comparisons once binding is at first ask | `KernelsService::new(C, I)` holds `C` and each item's prepare binds through it; `KernelPrepare::prepare` takes no comparison; `PrepareService::new(I)` holds no kernel set and no comparisons; `RunService::new(K, T, I)` is unchanged | Made | structure: the driver that binds at first ask (decision 18) reaches the comparisons through the kernel set it holds, handed in through `new` |
| 21 | how the driver turns the tree's kind and field codes into words | `PlanInputs::kind_words` and `field_words`, each indexed by the tree's code; the reverse word-to-codes set made by the driver at first ask; File's native reads (finish.rs:805-1058, 1069-1117) move into `run/file_buffers/value.rs` over `PlanInputs::tree()` | Made | a reading of the code: build 139's `run.kind_sym`/`run.field_sym` and `kind_codes` (check_session.rs:891, finish.rs:924, :3507-3515) |
| 22 | the type of a render refusal's reason | `RenderOutcome::Unsupported(RenderReason)` and `OperatorFault::UnsupportedRender { context: RenderContext, reason: RenderReason }`, printed `unresolved render in {context}: {reason}`; `RenderReason(pub u8)` is this crate's type, which the language fills from relations' `UnknownReason(u8)` | Made | structure: build 139's text and code kept (packet.rs:484; language semantics/types.rs:88; ledger L81); operators imports no relations (decision 5), so the ledger's `ryo_relations::UnknownReason` cannot be named here |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| 8 operators still have no test on either side | builder (tests.tsv new case tables) | to be written by the builder from build 139's kernels (one tests.tsv row names them) |
| whether a per-step enter and leave on `InstrumentsOff` is free inside the kernels | integrator | the landing-gate lines measure it |
| whether `prepare` over a whole load's logical program stays within the start-up bar | integrator | the gate's start-up and ten-worker cells measure it; `PreparedProgram` makes only the graph, shapes and summaries per worker and language (M8), and binding is at first ask as build 139 (decision 18) |
| lines naming a `ryo_table` type | domain/table spike | unproven until the table spike (gate-outcome.md section 8.9, S1) records a pass |
| the driver's recursion through `KernelRun` | builder | only the stubs compile it: no build has proved that `KernelRun` lends `&mut FileBuffers<S>` to a pull and gets it back while a kernel holds a reader of another table (the table listing makes a reader borrow only its table) |
| rows in at `operators.kernel.<word>` | builder | if counting rows in does not compile away under `InstrumentsOff`, it moves to `operators.run` |
| `RunCounts` | builder | it is a run counter kept as build 139 keeps `total_runs`, not profiling code |
| M39: whether every `Need` and `Domain` of build 139's summary maps onto `StepSummary` | application/screen | the screen sheet's open claim (screen/sheet.md section 11) |
| main's comparison case rows against build 139's arms (decision 14) | builder | not run: which rows build 139's f64 arms answer otherwise is found when they are restated |
