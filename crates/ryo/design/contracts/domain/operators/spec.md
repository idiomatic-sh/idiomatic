# operators: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.9 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.8 | the crate's build | open |

## 1. Purpose

operators says what every query operator means: its name, its typed arguments, its output columns, what it needs of its
inputs, and the kernel that computes it, together with the expressions and functions a `where` or `extend` holds. Its
contract is two calls: `Prepare::prepare` turns a rule's logical program into a prepared plan once per worker, and
`Run::run` makes one node of that plan for one file. It is its own crate so that one list of operators (34 items) and one
list of functions (14 items) replace the five text switches of build 139, and so that every kernel can be measured and
swapped in one place.

## 2. Scope

| In | Out |
|---|---|
| `Prepare`: bind every literal, pattern and test once; build the complete `PreparedProgram` | lowering a rule to a logical program: plan's |
| `Run<S>`: make a node for one file, pulling the producers it reads; the file-decided early stop | which rules run on a file (screen's) and the per-file loop (execute's) |
| `OperatorCatalog`: operator names, written words, output shapes (reads that execute nothing) | parsing RyoQL: ryoql's (it reads words through `OperatorCatalog`) |
| `Compare`: bind a function and a literal once into a `BoundComparison` | path globs over files: outbound/corpus |
| the 34 operator items, 14 function items and 4 rewrites, crate-private | the store and its tables: outbound/store, through `ryo_table::Tables` |
| the injected kernel set (`Kernels<S>`, `KernelPrepare`) and stops (`Stops<S>`) | a step ledger or any timing of its own: the measuring kit's points |
| `PlanInputs<S>` and `Resources`, the handles execute and project implement | the relation catalog: no import of relations |
| test fixtures behind the test-only `fixtures` feature | a describe method or operator descriptions: not built |

## 3. Definitions

| Term | Meaning |
|---|---|
| operator | one step kind of a plan (select, antijoin, closure, ...); `OperatorCall` holds it with typed arguments |
| node | one step of a plan, numbered `PlanNodeId` |
| logical program | `LogicalProgram`: the nodes plan writes, with inputs, emits and holds |
| prepared program | `PreparedProgram`: the plan with every literal, pattern and test bound, built complete in `prepare` |
| kernel | the code that makes one operator's output table from its inputs |
| file buffers | `FileBuffers<S>`: one worker's store and per-node tables for the file being run |
| store | the worker's memory pool for tables, `S: ryo_table::Tables`, opened from an injected `StoreFactory` |
| fill | writing a relation's rows for one file, the first time a step reads it (`PlanInputs::fill`) |
| file-decided stop | a node known empty from the open file alone (kinds absent, a path test failing, no-row and literal leaves) |
| `Instruments` | the measuring adapter every constructor takes (domain/measure); `InstrumentsOff` in the product and gate images |
| point | a named place where the crate enters and leaves the measuring adapter (`operators.<name>`) |
| per step | a point entered once per node or kernel run per file; each has a landing gate |
| build 139 | the frozen perf baseline, commit 2a207464c |
| M7, M8, M17 | build 139 mechanisms kept (mechanisms.md): `run` evaluates as `Exec::eval`; `PreparedProgram` made per worker; `FileBuffers::seed` |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| table, tree, symbols, measure | regex =1.13.1, heck =0.5.0, hashbrown =0.17.1, rustc-hash =2.1.3, num-bigint =0.4.8, unicode-width =0.2.2, thiserror =2.0.20 | programs (`Prepare`), execute and project (`Run`, `FileBuffers`, `PlanInputs`), plan (`OperatorCatalog`, `Compare`, the call and expression types), ryoql (`OperatorCatalog`), screen (`PreparedProgram` reads), edges/sdk and edges/cli (factories) | node per file (`run`); worker (`prepare`) |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
/// The first call: turns a rule set's logical program into a prepared plan, binding every literal, pattern and test
/// once. Lives in prepare/interface.rs; programs' bind holds it.
pub trait Prepare: Sync {
    /// Prepares `program`, interning words into `words` (the worker's dictionary, lent for this call). Returns the
    /// complete `PreparedProgram`, or `OperatorFault` when the program cannot be prepared at all; a fault of one rule's
    /// node is listed in `PreparedProgram::refused` instead. Called once per worker at execute's `open`.
    fn prepare(&self, program: &LogicalProgram<'_>, words: &mut impl Intern) -> Result<PreparedProgram, OperatorFault>;
}

/// The second call: makes one node of a prepared plan for one file. Generic over the store at the trait, so no
/// method names a store and the hot path makes no indirect call. Lives in run/interface.rs; execute holds it.
pub trait Run<S: Tables>: Sync {
    /// Makes `node` (and the producers it reads) into `buffers`, filling relations through `inputs` the first time a
    /// kernel reads them and reading the file through `resources`. Returns nothing but a fault: the rows are read with
    /// `FileBuffers::rows`. Fails with `OperatorFault` when a kernel cannot run. Called once per emitted node per file.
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
    /// The operator a written word names: `Named`, or `Unknown` for a word no operator has.
    fn find(&self, word: OperatorWord<'_>) -> OperatorLookup;
}

/// Binds a function to its written literal once, so a pattern is compiled once and tested against every word.
/// Lives in compare/interface.rs; plan's kind check and `PrepareService` hold it.
pub trait Compare {
    /// Binds `function` (one of the eight tests) to `literal`. Returns the bound comparison, or `OperatorFault`
    /// (`InvalidPattern` for a pattern that does not compile, `WrongTest` for a text maker). Called once per distinct
    /// comparison per load.
    fn bind(&self, function: Function, literal: TextBytes<'_>) -> Result<BoundComparison, OperatorFault>;
}

/// The prepare half of the 34 kernels, one item per operator; injected into `PrepareService` and `RunService` so one
/// kernel can be swapped. Lives in kernels/interface.rs.
pub trait KernelPrepare: Clone + Send + Sync {
    /// Prepares one node's call over its inputs' shapes, binding its tests through `compare` and interning its words
    /// into `words`. Returns the node's `PreparedStep`, or `OperatorFault`. Called once per node per prepare.
    fn prepare<C: Compare>(&self, call: &OperatorCall, inputs: &[&Shape], compare: &C, words: &mut impl Intern)
        -> Result<PreparedStep, OperatorFault>;
}

/// The run half of the kernels: computes one prepared step's output table. Store-generic at the trait, as `Run<S>`.
pub trait Kernels<S: Tables>: KernelPrepare {
    /// Runs `step` with `run` (its made inputs, the store, the inputs and resources, and the driver it pulls producers
    /// through). Writes the output into the buffers; fails with `OperatorFault`. Called once per step per file.
    fn kernel<D: Run<S>, P: PlanInputs<S>, R: Resources>(&self, step: &PreparedStep, run: &mut KernelRun<'_, D, S, P, R>)
        -> Result<(), OperatorFault>;
}

/// Build 139's file-decided early stop, injected into `RunService` so an ablation is a swap, not a switch.
/// Lives in stops/interface.rs.
pub trait Stops<S: Tables>: Send + Sync {
    /// Says whether `node` is known empty from the open file alone (kinds absent, a path test failing, no-row and
    /// literal leaves): `Empty` answers before any set-up; `Proceed` lets `run` make it. Called once per node per file.
    fn stopped<P: PlanInputs<S>>(&self, plan: &PreparedProgram, node: PlanNodeId, buffers: &mut FileBuffers<S>, inputs: &P)
        -> StopAnswer;
}
```

### 5.2 Ports (what the crate needs or implements)

```rust
/// What `run` reads besides its own nodes: one file's relations and the run's carried rows. Implemented by execute
/// (a file) and project (after the last file). Handles, not readers: `run` makes each reader from its store.
pub trait PlanInputs<S: Tables> {
    /// The file's tree, read through `TreeRead`.
    type Tree: TreeRead;
    /// Fills `relation` for this file with what `demand` says is needed, writing through `buffers` (never the store
    /// itself). Called once per relation per file, the first time a kernel reads it.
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
}

/// What a kernel borrows besides rows: the file's bytes, the worker's dictionary, paths and rendering.
/// Implemented by execute and project.
pub trait Resources {
    /// The text of a path word, for path tests.
    fn path(&self, word: CellWord) -> TextBytes<'_>;
    /// Renders the requested nodes through the language, or `OperatorFault` when it refuses.
    fn render(&mut self, requests: RenderRequests<'_>) -> Result<RenderOutcomes, OperatorFault>;
    /// The open file's bytes.
    fn source(&self) -> OpenFileBytes<'_>;
    /// The worker's dictionary, lent per kernel run, for words a kernel makes.
    fn symbols(&mut self) -> &mut Dictionary;
}
```

### 5.3 Factories (how an edge builds it)

```rust
impl<K: KernelPrepare, C: Compare + Sync, I: Instruments> PrepareService<K, C, I> {
    /// Builds the prepare from `kernels` (the kernel set), `compare` (the comparisons) and `instruments`, the measuring
    /// kit (`InstrumentsOff` in default builds). Called once by the edge.
    pub fn new(kernels: K, compare: C, instruments: I) -> Self;
}
impl<K: KernelPrepare, T: Send + Sync, I: Instruments> RunService<K, T, I> {
    /// Builds the run from `kernels` (`Kernels<S>` for the run), `stops` (`Stops<S>`) and `instruments`; it implements
    /// `Run<S>` for every store. Called once by the edge.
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
impl<I: Instruments> KernelsService<I> {
    /// Builds the standard 34 kernels, with the measuring kit. Called once by the edge; one clone each goes to
    /// `PrepareService` and `RunService`.
    pub fn new(instruments: I) -> Self;
    /// Swaps the kernel of one operator for `other`, keeping the rest; for a test or an edge that replaces one kernel.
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

/// The plan with every literal, pattern and test bound; built complete in `prepare` (nothing filled later), then read
/// by screen, execute and programs. `Send + Sync`.
pub struct PreparedProgram;
impl PreparedProgram {
    /// A node's typed call, so the screen derives its tests from the plan's steps.
    pub fn call(&self, node: PlanNodeId) -> &OperatorCall;
    /// A node's producer nodes, in input order; with `call` the whole step graph.
    pub fn inputs(&self, node: PlanNodeId) -> &[PlanNodeId];
    /// Which inputs must have a row for the node to answer.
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

/// One worker's store and per-node tables for the file being run; the store is opened here from the injected factory
/// and ends with the buffers, on that worker.
pub struct FileBuffers<S: Tables>;
impl<S: Tables> FileBuffers<S> {
    /// Opens the worker's store from `stores` with the worker's memory share. Called once per worker.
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
    /// A language fill's writer with the file's word map.
    pub fn write_filled(&mut self, prepared: &S::Prepared, rows: RowCount, words: &WordMap) -> S::Writer;
    /// A reader of a filled table, borrowing the table and not the buffers.
    pub fn read<'t>(&mut self, table: &'t S::Table) -> S::Reader<'t> where S: 't;
    /// A rule's answer rows packed once per rule per file (M1).
    pub fn answers(&mut self, table: &S::Table) -> S::Answers;
    /// What crosses, packed once per file per crossing (M3).
    pub fn pack(&mut self, table: &S::Table) -> S::Packed;
    /// A file's share of the project population, or the cross-file run's joined blocks, as a table (M5).
    pub fn population(&mut self, packed: &[&S::Packed]) -> S::Table;
    /// Gives a table's columns back to the worker's pool.
    pub fn release(&mut self, table: S::Table);
}

/// A bound comparison: a pattern or literal compiled once in `bind`.
pub struct BoundComparison;
impl BoundComparison {
    /// Tests one word; the answer is cached per interned word.
    pub fn holds(&self, text: TextBytes<'_>) -> PredicateOutcome;
}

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
pub enum NodeRows<'b, S: Tables> {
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

/// Why an operator call cannot be prepared or run; 21 cases, none naming another crate.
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
| REQ-OPERATORS-1 | Patterns, literals and tests MUST be bound in `prepare`, once per worker at execute's `open` with the worker's dictionary; the prepared plan MUST NOT change while files run. | tests `binds_once_at_prepare`, `unknown_function_refused_at_prepare`, `prepared_program_is_send_sync` |
| REQ-OPERATORS-2 | `run` MUST make only what is read, as build 139's `Exec::eval`: a kernel pulls the producers it reads, the keyed antijoin probes by the left's distinct keys, and a node the open file alone empties MUST answer before any set-up and make no table. | tests `gate_answers_before_any_set_up`, `one_path`, `proceeding_stops_keep_findings` |
| REQ-OPERATORS-3 | Each relation MUST be filled at most once per file, the first time a step reads it, with only what the plan says it needs, written into the worker's store through the buffers. | test `fill_once_per_relation_per_file` |
| REQ-OPERATORS-4 | Each operator MUST have one definition (name, arguments, columns, screening summary, code) in one item directory (`operator_catalog/collections/operators/<name>/`); no operator MUST ever be chosen by matching text. | tests `every_name_round_trips`, `shape_from_inputs_only`; Tastemaker `operator-meaning-once` |
| REQ-OPERATORS-5 | Tables MUST be made in the store `FileBuffers::open` makes, on the worker's thread, from the injected factory; the store ends with the buffers; nothing MUST be read or kept outside the call. | tests `file_buffers_keep_their_tables_on_the_worker`, `allocations_independent_of_cell_count` |

## 7. Behaviour

```gherkin
Feature: prepare a program once per worker

  Scenario: literals and patterns are bound once
    Given a logical program with a glob test on one column
    When prepare is called with the worker's dictionary
    Then the glob is compiled once into the prepared program
    And running the node on many files compiles nothing again

  Scenario: an unknown function is refused at prepare
    Given a logical program calling a function no item answers
    When prepare is called
    Then it answers an OperatorFault and no file is run

  Scenario: a rule's fault refuses only that rule
    Given a program whose node for one rule faults
    When prepare is called
    Then refused names that rule and every other rule's nodes are prepared

Feature: run a node for one file

  Scenario: a node the file alone empties
    Given a node whose kinds are absent from the open file
    When run is asked for the node
    Then Stops answers Empty before any set-up
    And the node's rows are NodeRows::Empty and no table is made

  Scenario: producers are pulled
    Given an emitted node that reads two producers
    When run is asked for the emitted node
    Then each producer is made once, before its reader, and only if read

  Scenario: a relation is filled once
    Given two steps that read the same relation in one file
    When both are run
    Then PlanInputs::fill is called once for that relation

  Scenario: a swapped kernel
    Given KernelsService::new(I).with(OperatorName::Select, other)
    When a select node is run
    Then other answers it and every other operator runs the standard kernel

  Scenario: stops that always proceed
    Given a stops value that always answers Proceed
    When the benchmark pack runs
    Then the findings are the same as with StopsService

Feature: the catalog and comparisons

  Scenario: every name round-trips
    Given OperatorCatalogService
    When word and then find are called for every operator name
    Then find answers Named with the same name, and an unknown word answers Unknown

  Scenario: a comparison holds
    Given Compare::bind(glob_any, "*.py") answering a BoundComparison
    When holds is asked of a matching and a non-matching word
    Then it answers the two outcomes, and the answer is cached per interned word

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
| perf row 16: scalar test pushed into the scan | select item | `SelectArguments` keeps a condition per source; `prepare` binds it |
| row 21: literal glob compiled once, answer reused per interned subject (57.226 to 36.237) | compare/bound_comparison; the answer pages in `FileBuffers`, kept by `ended()` | `Prepare::prepare(.., &mut impl Intern)`, `TextId` |
| row 22: columns and indexes set up once per file version; symbol tests bound once | `FileBuffers` per-file indexes, reset by `ended()` | `PlanInputs::facts -> FactRows<S::Table>`, `tree()` |
| row 30: equijoin bound at plan load; joins read base views | select item | `prepare`; `PlanInputs` readers in place |
| row 32: filters compiled at plan load; row-id lists borrow the provider's index | select item | `prepare`; the table's `TableRead::matching` |
| row 36: every step made whole once per file | `run/service.rs`, `FileBuffers` until `ended()` | `Run::run`; `fill` once per relation per file |
| row 41: known-empty before the step bracket; flat per-node data | `Gate` in `PreparedProgram`; `StopsService` | `PreparedProgram::gate`, `empty_when`, `Stops<S>` |
| row 42: union and antijoin kernels; no system call per step | union, antijoin items; scratch in `FileBuffers` | `KernelPrepare::prepare`, `Kernels::kernel` |
| row 43: two select kernels | select item | `Prepared` per node at prepare |
| row 23: subject scope | `PreparedProgram::subject_scope` | `subject_scope`, `AdmittedSubjects` |
| rows 12, 20, 25, 37, 38 (shared with execute, plan, programs, store, screen): fill on first use, one shared plan, typed plan, pools, empty-run propagation | `PlanInputs::fill` is a pull; constant nodes kept in `FileBuffers`; typed `LogicalProgram`; store opened in `FileBuffers`, released at `ended()`; `Gate` per node | `PlanInputs::fill`, `FileBuffers::seed`, `LogicalProgram`, `NodeRows::Empty` |
| row 13 (parked, a later perf iteration): frozen prepared set shared by every worker | `PreparedProgram: Send + Sync` | `PreparedProgram` |
| row 47 (room only): release after last reader | released at `ended()` as the tip | `FileBuffers::ended` |

| Mechanism it must not change | Why |
|---|---|
| M7: `run` evaluates as `Exec::eval`: producers pulled inside a kernel, keyed probes | build 139's evaluation order and its measured cost |
| M8: `PreparedProgram` made per worker, at execute's `open` | as build 139 binds per visit; one shared plan is a later perf iteration |
| M17: `FileBuffers::seed` | constant nodes kept for the file |
| M6 is removed: no `column_into` | the keyed antijoin reads its probe keys through the store's `Copy` cursor and dedups through `distinct`; no cell is copied out |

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
| `PrepareService::new` | `K: KernelPrepare` (the kernel set), `C: Compare + Sync`, `I: Instruments` | edges (`Linter::new`, `query::run`, the command line's `resources::run`); programs and execute hold `Prepare` |
| `RunService::new` | `K` (`Kernels<S>` for the run), `T` (`Stops<S>`), `I: Instruments` | the edges; execute holds `Run<S>` |
| `OperatorCatalogService::new` | `I: Instruments` | the edges; ryoql and plan hold `OperatorCatalog` |
| `CompareService::new` | `I: Instruments` | the edges; ryoql and plan hold `Compare`; handed to `PrepareService::new` |
| `KernelsService::new` | `I: Instruments` | the edges; one clone each to `PrepareService` and `RunService` |
| `KernelsService::with`, `Swapped::with` | the operator and the kernel set that answers it | a test or an edge that swaps one kernel |
| `StopsService::new` | `I: Instruments` | the edges; handed to `RunService::new` |

Every collaborator is a generic parameter, never `dyn` (only `&mut dyn TableFill`, the fill sink, is allowed).

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a store | opened in `FileBuffers` from the injected `StoreFactory`; `FileBuffers::store` is `pub(crate)` |
| the kernel set, the comparisons, the stops | `K`, `C`, `T` through `new` |
| a clock, a scheduler, another crate's service, a global or `static` mutable, a `OnceLock`, a file | none needed |
| a measuring kit, a tool, `ryo_profile`, a step ledger | `I: Instruments` through every constructor |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| the `sw!` macro, `VEC_OLD_UNION`, `VEC_OLD_ANTIJOIN`, `VEC_OLD_SELECT` | one path |
| `VEC_STEP_TIME` (`step_clock`) | the kit at `operators.kernel.<word>` |
| `VEC_EMPTY_WHY` | removed |
| `VEC_NO_KNOWN` and the other run-time ablation switches | the injected `Stops`: a stops value that always answers `Proceed` reproduces the ablation by swap |
| the `profile` cargo feature (`take_counters`) | `operators.kernel.<word>` at the injected kit |
| text dispatch on an operator's name (`Exec::step`, `visit_slots`, `frame::Op`) | the generated match over `OperatorCall` in `KernelsService` |

The only cargo feature is the test-only `fixtures` (F15; listed in `test-only-features`).

| Measuring point | Where | Rows in / out |
|---|---|---|
| `operators.prepare` (`Prepare`) | around one `prepare` call | yes: logical nodes in, prepared nodes out |
| `operators.prepare.<word>` (`PrepareStep`) | `PrepareService`, around `KernelPrepare::prepare` per node | no |
| `operators.compare.bind.<function>` (`Bind`) | `CompareService::bind` | no |
| `operators.catalog.shape` (`Shape`) | `OperatorCatalogService::shape` | no |
| `operators.run` (`Run`), per step | around a node asked of `run` | yes: the node's rows out |
| `operators.stop` (`Stop`), per step | around one `Stops::stopped` | no (stops fired = `operators.run` calls less `operators.kernel.*` calls) |
| `operators.fill` (`Fill`), per step | around `PlanInputs::fill` | yes: the filled relation's rows out |
| `operators.kernel.<word>` (`Kernel`), per step | around `Kernels::kernel` in the run driver | yes: each input's rows in (read once per input per run), the node's rows out |
| `operators.kernel.antijoin.probe` (`Probe`), per step | inside `KernelsService`, per antijoin run | no |
| `operators.kernel.select.band` (`Band`), per step | inside `KernelsService`, per select run with a probed side | no |
| `operators.kernel.closure.adjacency` (`Adjacency`), per step | inside `KernelsService`, per closure node per file | no |
| `operators.render` (`Render`), per step | inside `KernelsService`, per render-syntax run | no |

The points are one enum, `OperatorsPoint` (`run/types.rs`), with `From<OperatorsPoint> for PointName`.

Places with deliberately no point: operator word lookup (`find`, `word`; per token); expression evaluation (per row);
function calls (14 functions; per row); a bound test's answer, cached per interned word (per element); the select row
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
| 7 | where `RewritesItem` (main's plan-time rewrites) lives | `prepare/collections/rewrites/`, the concept that runs them | Accepted | the domain design places a collection with the concept that runs it |
| 8 | a step's inputs and its output share one store | the inputs hand over handles and the run makes its readers; `fill` takes the buffers that hold the store | Accepted | nothing aliases the store |
| 9 | the step ledger writing a file from this domain crate | moot: the ledger is dropped; the measuring kit's points replace it (profiling.md section 7) | Accepted | no I/O in the domain |
| 10 | `FileBuffers::store` lending the worker's store to its owner | no lend: the store enters only through the injected `StoreFactory`; `store` is `pub(crate)`; callers use the buffers' `prepare`, `write`, `read`, `answers`, `pack`, `population`, `release` | Accepted | owner: "that should be DI'd in"; check-di.py passes with no way around it |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| 8 operators still have no test on either side | builder (tests.tsv new case tables) | one case table each is drafted |
| whether a per-step enter and leave on `InstrumentsOff` is free inside the kernels | integrator | the landing-gate lines measure it |
| whether `prepare` over a whole load's logical program stays within the start-up bar | integrator | not measured; `PreparedProgram` is made per worker in this build (M8) |
| lines naming a `ryo_table` type | domain/table spike | unproven until the table spike (gate-outcome.md section 8.9, S1) records a pass |
