# domain/plan: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.11 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.10 | the crate's build | open |

## 1. Purpose

`domain/plan` (package `idiomatic-sh-ryo-plan`, library `ryo_plan`) owns the plan: each pack's checked rule programs
lowered once and split into one plan per rule, with everything each rule's plan decides before the first file is read
(the passes' marks, the file and cross-file cut, the kind words it asks of the languages). It is its own crate because
the plan is one value computed once when rules load, and today it is spread over four places with no crate of its own:
the lowering and its passes in the query language (2,951 lines), the kind check beside it (197), the plan's types inside
`values` (about 125 lines of a 1,901-line module) and the executor's driver, late cut and kind refusal (806 lines, the cut
with no tests), about 5,900 lines in all. The crate moves build 139's mechanisms behind one interface, `Lower`, without
redesigning them (mechanisms.md M9, M11).

## 2. Scope

| In | Out |
|---|---|
| lowering each pack of a load once, alone, and splitting it into one plan per rule (`Lower::lower`) | parsing RyoQL and its checks (domain/ryoql) |
| the typed checks that need an input's columns, answered as ryoql's `CheckError` | what an operator means, which inputs and columns it reads, its output shape (domain/operators) |
| the marking passes (semijoins, counts, axes with pushdown), injected as `Passes` | binding and freezing a request's programs for the workers (domain/programs) |
| each rule's cut (`RuleCut`, `Cut`, `Crossing`) and file slice (`RuleSlice`), injected as `Partition` | the admission flags that read the request and the languages (`file_cells`, `sliced_host`, `file_inventory`, `layout`: programs and project) |
| the kind check: each rule's first unknown kind word | knowing any language; kinds come in as `KindVocabularies` |
| merging a worker's rule plans into one program, equal steps one node (`Lower::logical`, `StepNodes`) | holding the merged program per worker (application/execute) |
| one query's steps and headings, or why it cannot be planned (`Lower::judge`) | assembling the `query validate` report (inbound/validate) |
| `RuleId`, `PlanError`, the plan's value types and `PlanPoint` | interning the cut's keys (programs, through symbols) |

## 3. Definitions

| Term | Meaning |
|---|---|
| pack | the rules lowered together: a module catalog's queries, or one observing rule with its producers (M11). |
| lower | turn checked rule programs into numbered, hash-consed operator steps (`OperatorCall`) and mark them. |
| plan | `Plan`: the relation names, one `PlannedRule` per planned rule and one `UnplannedRule` per refused rule. |
| split | a pack of several emitting rules gives each rule the steps its emit reaches, renumbered from 0; a pack of one keeps its whole plan. |
| merge | `logical`: append each given rule's steps into one program, so equal steps (with equal scope) are one node. |
| `StepNodes` | the map from (rule, step) to the merged program's node, build 139's `Bound.slots`. |
| cut | which steps of a rule run per file, which only in the cross-file phase, and what crosses between them (`RuleCut`). |
| crossing | one relation a cross-file reader reads: its columns, its key filters, its node bound, its subject scope (`Crossing`). |
| kind word | a word a rule compares against node kinds; unknown when no linked language names it. |
| typed refusal | a refusal that needs an input's columns, answered as ryoql's located `CheckError` through `From<LocatedFault> for CheckError`, so validate and `query run` print the same bytes. |
| judge | the plan half of `query validate` and `query run`: lower one checked query and answer `JudgedQuery` or `PlanError`. |
| `Observed` | `RuleRole::Observed`: a rule lowered only because another rule observes it; never reported, left out of the marks. |
| the kit | the injected measuring adapter `I: ryo_measure::instruments::interface::Instruments`; `InstrumentsOff` in the product. |
| form B | PATTERN.md section 7: a service holding several other crates' services takes one environment trait (`LowerEnv`). |
| build 139 | the perf branch tip, commit 2a207464c, the reference the gate compares against. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| table, symbols, relations, operators, ryoql, measure | rustc-hash =2.1.3, hashbrown =0.17.1, thiserror =2.0.20 | domain/programs (`lower` at load, `logical` per worker at execute's `open`); inbound/validate and the SDK's `query run` (`judge`) | request |

symbols is imported because operators' `Compare::holds` takes `ryo_symbols::TextBytes`, the type the kind check hands it.

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
// ryo_plan::lower::interface (src/lower/interface.rs)
/// The one plan interface: lower a load's packs, merge a worker's rule plans, judge one query.
/// Why one trait: `lower` and `judge` must run the same typed checks on the one lowering (REQ-PLAN-4).
pub trait Lower: Send + Sync {
    /// Lowers every pack of one load, each alone, into one plan per rule, with typed checks, passes, kind check and cut.
    /// In: the load's packs, hosted relations, declared shapes and kinds. Out: `Plan`; a refused rule is in `unplanned`.
    fn lower(&self, request: LowerRequest<'_>) -> Plan;
    /// Merges the given rules' plans into one program (equal steps with equal scope one node), once per worker at `open`.
    /// In: the plan and the worker's rules. Out: whatever `then` returns, given the program and each rule step's node.
    fn logical<T>(&self, plan: &Plan, rules: &[RuleOrdinal], then: impl FnOnce(&LogicalProgram<'_>, &StepNodes) -> T) -> T;
    /// Lowers one checked query with placeholder parameters and checks its kinds when kinds are given.
    /// In: the checked query and the kind vocabularies. Out: its steps and headings, or the `PlanError` that refuses it.
    fn judge(&self, query: &CheckedQuery, kinds: &KindVocabularies) -> Result<JudgedQuery, PlanError>;
}
```

`logical` takes a continuation because a `LogicalProgram<'p>` borrows input lists that `Plan` does not own; the lists
are built in `logical`'s frame and programs calls operators' `plan` inside `then`. Every caller holds the service as a
generic, so the generic method costs no `dyn`.

A typed refusal is always `CheckError::Located { origin, error: Type | Invalid }`, built by
`From<LocatedFault> for CheckError`, so validate and `query run` print the bytes they print today.

### 5.2 Ports (what the crate needs or implements)

```rust
// No port: the crate needs none. Its two injected seams are its own interfaces.
/// The marking passes (semijoins, counts, axes with pushdown), swappable so an edge or a test can replace them.
/// Crossed once per pack per load.
pub trait Passes: Send + Sync {
    /// Marks one pack's expanded steps in place, as build 139's `mark_through` does. In: the steps. Out: nothing.
    fn mark(&self, steps: &mut Steps);
}
/// The cut, swappable so an edge or a test can replace it. Crossed once per rule per load.
pub trait Partition: Send + Sync {
    /// Decides one rule's cut and file slice from its own steps. In: the pack's steps, the rule. Out: `PartitionedRule`.
    fn cut(&self, steps: &Steps, rule: RuleOrdinal) -> PartitionedRule;
}
/// The expanded, typed steps of one pack. Fields private; public only so the two seams can name it.
pub struct Steps { /* private */ }
/// One rule's `RuleCut` and `RuleSlice` as the cut answers them. Fields private, read by `lower`.
pub struct PartitionedRule { /* private */ }
```

### 5.3 Factories (how an edge builds it)

```rust
/// The environment `LowerService` is built over (form B): the types of its six collaborators.
pub trait LowerEnv: Send + Sync {
    /// Operators' comparisons, asked by the kind check (prefix, suffix, glob, regex).
    type Compare: ryo_operators::Compare + Send + Sync;
    /// Relations' catalog: a relation's scope, kinds and shape, read by typing and the cut.
    type Catalog: ryo_relations::Catalog + Send + Sync;
    /// Operators' catalog: a call's output shape from its inputs' shapes, so the cut needs no run.
    type Operators: ryo_operators::OperatorCatalog + Send + Sync;
    /// The marking passes; build 139's are `PassesService`.
    type Passes: Passes;
    /// The cut; build 139's is `PartitionService`.
    type Partition: Partition;
    /// The measuring adapter; `InstrumentsOff` in the product and gate images.
    type Instruments: ryo_measure::instruments::interface::Instruments;
}
impl<E: LowerEnv> LowerService<E> {
    /// Builds the plan service once, at an edge. In: the six collaborators. Out: the service; never fails.
    pub fn new(compare: E::Compare, catalog: E::Catalog, operators: E::Operators, passes: E::Passes, partition: E::Partition, instruments: E::Instruments) -> Self;
}
impl<E: LowerEnv> Lower for LowerService<E> {}
impl<I: Instruments> PassesService<I> {
    /// Builds build 139's marking passes. In: the kit. Out: the passes, handed to `LowerService::new` as `E::Passes`.
    pub fn new(instruments: I) -> Self;
}
impl<I: Instruments> PartitionService<I> {
    /// Builds build 139's cut. In: the kit. Out: the cut, handed to `LowerService::new` as `E::Partition`.
    pub fn new(instruments: I) -> Self;
}
```

### 5.4 Key types

```rust
// src/lower/types.rs: what goes in
/// What one load hands `lower`.
pub struct LowerRequest<'a> {
    /// Every pack of the load; each is lowered alone.
    pub packs: &'a [PackPrograms],
    /// The caller's hosted relations; the cut reads which hold file cells.
    pub hosted: &'a [HostedRelation],
    /// The shape of every relation a linked language declares; typing and the cut read it.
    pub declared: &'a [DeclaredShape],
    /// The linked languages' kinds, for the kind check.
    pub kinds: &'a KindVocabularies,
}
/// One pack: the rules lowered together and what they share.
pub struct PackPrograms {
    /// The pack's rules, in ordinal order.
    pub rules: Vec<PackRule>,
    /// The parsed fragments the rules import.
    pub fragments: ParsedModules,
    /// The caller's values for the pack.
    pub context: RuleContext,
}
/// One rule of a pack.
pub struct PackRule {
    /// The rule's id, key of its parameters.
    pub rule: RuleId,
    /// The rule's root source, the frame a typed refusal on the lint path is placed in.
    pub source: QuerySourceId,
    /// The checked program ryoql made.
    pub program: RuleProgram,
    /// Whether the rule is reported or only observed.
    pub role: RuleRole,
}
/// Whether a rule is reported.
pub enum RuleRole {
    /// Reported; its emit counts in the marks.
    Emits,
    /// Lowered only because another rule observes it; never reported, left out of the marks.
    Observed,
}
/// The caller's values for a pack.
pub struct RuleContext {
    /// Each rule's parameter values, by rule and parameter name.
    pub parameters: BTreeMap<RuleId, BTreeMap<ParameterName, PlanConstant>>,
    /// The caller tables the rules read.
    pub tables: Vec<ContextTable>,
    /// The observations the rules read.
    pub observations: Vec<ContextObservation>,
}
/// A caller table, load-time data.
pub struct ContextTable {
    /// The relation it fills.
    pub relation: RelationName,
    /// Its column names, in order.
    pub columns: Vec<ColumnName>,
    /// Its entries.
    pub entries: Vec<ContextEntry>,
}
/// One entry of a context table: its values in column order.
pub struct ContextEntry(
    /// The values.
    pub Vec<ContextValue>,
);
/// One value of a context entry, as text.
pub struct ContextValue(
    /// The text.
    pub Box<str>,
);
/// An observation a rule reads.
pub struct ContextObservation {
    /// Its name.
    pub name: ObservationName,
    /// Its columns, in order; typing reads them as a bound input's columns.
    pub columns: Vec<ColumnName>,
    /// The rules producing it.
    pub producers: Vec<ObservationProducer>,
}
/// One producer of an observation.
pub struct ObservationProducer {
    /// The producing rule, by ordinal.
    pub rule: RuleOrdinal,
    /// The output it produces.
    pub output: ObservationName,
}
/// The shape of a relation a linked language declares.
pub struct DeclaredShape {
    /// The relation.
    pub name: RelationName,
    /// Its columns and kinds.
    pub shape: Shape,
}

// what comes out
/// What `lower` answers for one load.
pub struct Plan {
    /// The name of each relation input: input n reads `relations[n]`.
    pub relations: Vec<RelationName>,
    /// One plan per planned rule.
    pub rules: Vec<PlannedRule>,
    /// Every rule that could not be planned, with its reason.
    pub unplanned: Vec<UnplannedRule>,
}
/// One rule's own plan, decided before the first file.
pub struct PlannedRule {
    /// The rule, by ordinal across the load's packs.
    pub rule: RuleOrdinal,
    /// Its steps, numbered from 0: the steps its emit reaches, or the whole pack's plan for a pack of one.
    pub steps: Vec<OperatorCall>,
    /// Its findings step.
    pub emit: RuleEmit,
    /// Where it runs and what crosses.
    pub cut: RuleCut,
    /// Whether its held relations are read as each file's own rows.
    pub slice: RuleSlice,
}
/// Whether a rule writes an emit.
pub enum RuleEmit {
    /// No emit; the caller refuses the rule with `PlanError::MissingEmit`.
    Unwritten,
    /// The emit it writes.
    Written(PlanEmit),
}
/// A rule's findings step.
pub struct PlanEmit {
    /// The step that emits.
    pub step: StepNumber,
    /// The subject it names.
    pub subject: EmitSubject,
    /// Its key columns.
    pub key: Vec<ColumnName>,
}
/// A rule `lower` could not plan.
pub struct UnplannedRule {
    /// The rule, by ordinal.
    pub rule: RuleOrdinal,
    /// Why; its text equals build 139's.
    pub reason: PlanError,
}
/// What `judge` answers for one query.
pub struct JudgedQuery {
    /// The step count of the plan that runs.
    pub steps: StepCount,
    /// The emit step's typed columns, in order.
    pub headings: Vec<ColumnName>,
}
/// The map from (rule, step) to the merged program's node; fields private.
pub struct StepNodes { /* private */ }
impl StepNodes {
    /// Answers the node a rule's step became in the merged program. In: the rule and its step. Out: the node.
    pub fn node(&self, rule: RuleOrdinal, step: StepNumber) -> PlanNodeId;
}

// src/partition/types.rs: each rule's cut, decided at load
/// Where a rule runs.
pub enum RuleCut {
    /// Only within each file; the rule never enters the cross-file phase.
    FileLocal,
    /// Only in the cross-file phase: every base is project-held, hosted or the file relation.
    ProjectOnly,
    /// Within each file and again across files, with what crosses.
    Split(Cut),
}
/// A split rule's cut.
pub struct Cut {
    /// Each step's scope, indexed by step number.
    pub steps: Vec<StepScope>,
    /// What crosses between files, sorted by step (a lookup is a binary search); the hand-over key's input order:
    /// execute's `CutFrontier::Rows.inputs[i]` and operators' `FrontierPlace.input` i both name `crossing[i]`.
    pub crossing: Vec<Crossing>,
    /// The emit's scope.
    pub emit: StepScope,
}
/// One relation a cross-file reader reads.
pub struct Crossing {
    /// The step whose output crosses.
    pub step: StepNumber,
    /// The columns cross-file readers read.
    pub columns: ColumnSet,
    /// The literal equalities one of which a crossing row must satisfy.
    pub keys: Vec<CrossingKey>,
    /// Which rows can be needed.
    pub bound: CrossingBound,
    /// The file-subject column, read by operators' `PreparedProgram::subject_scope`.
    pub subject: SubjectScope,
}
/// Which rows of a crossing can be needed; at most one bound holds per input.
pub enum CrossingBound {
    /// No bound proved: every row crosses.
    All,
    /// Rows keyed by a column, within the nodes it can need.
    KeyedBy {
        /// The input column carrying the key.
        column: ColumnNumber,
        /// The nodes it can need.
        nodes: NodeDemand,
    },
    /// Rows at nodes reachable from the demand.
    Reachable(NodeDemand),
    /// Rows below an ancestor axis's domain step.
    BelowAncestorDomain(StepNumber),
}
/// The nodes a crossing can need, numbered by plan steps.
pub enum NodeDemand {
    /// The nodes a step's column holds, narrowed by key tests.
    Column {
        /// The step.
        step: StepNumber,
        /// Its column.
        column: ColumnNumber,
        /// The literal tests on it.
        keys: Vec<CrossingKey>,
    },
    /// The children of the demanded nodes, within an extent.
    Children(Box<NodeDemand>, NodeExtent),
    /// The nodes below the demanded nodes, within an extent.
    Below(Box<NodeDemand>, NodeExtent),
    /// The nodes above the demanded nodes, within an extent.
    Above(Box<NodeDemand>, NodeExtent),
    /// Any of several demands.
    Union(Vec<NodeDemand>),
}
/// One literal equality a crossing row must satisfy.
pub struct CrossingKey {
    /// The column tested.
    pub column: ColumnNumber,
    /// The key's bytes.
    pub text: KeyBytes,
}
/// A crossing key's bytes; programs interns them once at load.
pub struct KeyBytes(
    /// The bytes.
    pub Box<[u8]>,
);
/// Whether a rule's held relations can be read as each file's own rows.
pub enum RuleSlice {
    /// They can, with the slice.
    Sliced(FileSlice),
    /// They cannot.
    Unsliced,
}
/// The relations read as each file's own rows and the steps that are then per file.
pub struct FileSlice {
    /// The project-held relations read per file.
    pub relations: Vec<Relation>,
    /// Each step's scope under the slice.
    pub steps: Vec<StepScope>,
}

// src/lower/errors.rs, the rule id and the points
/// Why a rule or a query cannot be planned; each message equals build 139's.
pub enum PlanError {
    /// The rule writes no emit ("missing query emit").
    MissingEmit,
    /// A kind word no linked language names.
    UnknownKind(UnknownKind),
    /// The lowering refused the rule ("unplanned query {reason}").
    Unplanned(PlanLoweringError),
    /// A typed check refused it, as ryoql's located `CheckError`.
    Refused(CheckError),
}
/// A kind word no linked language names. Display: "kind `{word}` names no kind of {languages}".
pub struct UnknownKind {
    /// The word.
    pub word: KindWord,
    /// The languages asked.
    pub languages: Vec<LanguageName>,
}
/// Why the lowering refused a rule; texts verbatim.
pub enum PlanLoweringError {
    /// A parameter no caller gives.
    NotGiven(WrittenText),
    /// An operator argument the operator does not take.
    OperatorArgument {
        /// The operator.
        operator: WrittenText,
        /// The argument.
        argument: WrittenText,
    },
    /// A relation argument that names no relation.
    RelationArgument(WrittenText),
    /// A fragment no module gives.
    UnknownFragment(WrittenText),
    /// A parameter the rule does not declare.
    UnknownParameter(WrittenText),
    /// A step name no step has.
    UnknownStep(WrittenText),
    /// A column with no name.
    UnnamedColumn,
    /// A rule whose text did not read ("query not read: {0}").
    Unread(WrittenText),
}
/// Text as the rule wrote it, quoted in a refusal.
pub struct WrittenText(
    /// The text.
    pub Box<str>,
);
/// The subject an emit names.
pub struct EmitSubject(
    /// The subject's text.
    pub Box<str>,
);
/// A rule's id: made by `TryFrom<WrittenText>` (refusing blank text), shown through `Display`; fields private.
pub struct RuleId { /* private */ }
/// Why a rule id was refused.
pub enum RuleIdSchemaError {
    /// The text was blank ("a rule id is not blank").
    Blank,
}
/// The crate's measuring points; `From<PlanPoint> for PointName` gives each its stable name.
pub enum PlanPoint {
    /// `plan.lower`: one load.
    Lower,
    /// `plan.lower.pack`: one pack lowered alone.
    LowerPack,
    /// `plan.expansion`: numbered, hash-consed steps.
    Expansion,
    /// `plan.typing`: each step's typed columns.
    Typing,
    /// `plan.passes.uses`: who reads which column, before the passes.
    PassUses,
    /// `plan.passes.semijoins`.
    PassSemijoins,
    /// `plan.passes.counts`.
    PassCounts,
    /// `plan.passes.axes`.
    PassAxes,
    /// `plan.partition`: one rule's cut.
    Partition,
    /// `plan.kind_check`: each rule's first unknown kind word.
    KindCheck,
    /// `plan.logical`: one worker's merge.
    Logical,
    /// `plan.judge`: one query.
    Judge,
}
```

Types named from other crates, never redefined here: operators' `OperatorCall`, `StepNumber`, `StepScope`, `ColumnSet`,
`StepCount`, `PlanConstant`, `LogicalProgram`, `Compare`, `OperatorCatalog`, `RuleOrdinal`, `SubjectScope`,
`ParameterName`, `PlanNodeId`; ryoql's `CheckedQuery`, `CheckError`, `QuerySourceId`, `RuleProgram`, `ParsedModules`,
`ObservationName`; table's `ColumnName`, `ColumnNumber`, `Shape`; relations' `Catalog`, `HostedRelation`, `Relation`,
`RelationName`, `NodeExtent`, `KindVocabularies`, `KindWord`, `LanguageName`. Numbering promised on `Plan`: relation
input n reads `Plan.relations[n]`; a rule's step n is `StepNodes::node(rule, n)` in the program `logical` wrote.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-PLAN-1 | `lower` MUST take every pack of a load in one call and lower each pack once, alone, giving each rule its own plan; only `logical` MUST merge rule plans, so equal steps of a worker's rules are one node. | tests `split_per_query`, `lower_once_per_pack` |
| REQ-PLAN-2 | Each rule's cut (`FileLocal`, `ProjectOnly` or `Split(Cut)`, and what crosses) MUST be in the plan when `lower` returns; nothing about it MUST be worked out per worker, file or row. | tests `rule_cut_three_cases`, `cut_contract` |
| REQ-PLAN-3 | A rule the crate cannot plan MUST land in `Plan.unplanned` with a typed `PlanError` whose message equals build 139's byte for byte, an unknown kind word included. | tests `domain::kind_check::service_test::succeeds` (20 rows), `judge_refusal_row_32_UnknownWord` |
| REQ-PLAN-4 | `lower` and `judge` MUST run the same typed checks on the one lowering; the crate MUST NOT keep a second lowering or a judge-only path. | tests `lower_and_judge_refuse_alike`, typecheck's 3 success rows, oracle regenerated |
| REQ-PLAN-5 | Relation input n MUST be `Plan.relations[n]`, and a rule's step n MUST be node `StepNodes::node(rule, n)` of the program `logical` wrote. | test `step_numbers_map_to_nodes` |
| REQ-PLAN-6 | No public signature MUST name storage: the plan speaks of steps, columns and keys, never rows, cells or table layout. | listing check "the plan names no storage" |

## 7. Behaviour

```gherkin
Feature: lower a load

  Scenario: a pack of several emitting rules is split per rule
    Given one pack whose two emitting rules share a step
    When lower is called with that pack
    Then each PlannedRule holds only the steps its emit reaches, renumbered from 0 in step order
    And no step is shared across packs

  Scenario: a pack of one emitting rule keeps its whole plan
    Given a pack with one emitting rule and its observed producers
    When lower is called
    Then that rule's PlannedRule.steps is the pack's whole plan
    And the observed producers' emits are left out of the marks, as build 139's retain does

  Scenario: a rule the lowering refuses
    Given a rule that names a step no fragment gives
    When lower is called
    Then the rule is in Plan.unplanned with PlanError::Unplanned(PlanLoweringError::UnknownStep(..))
    And the message text equals build 139's

  Scenario: an unknown kind word
    Given a rule comparing a kind word that no language in kinds names
    When lower is called
    Then the rule is in Plan.unplanned with PlanError::UnknownKind
    And its Display is "kind `{word}` names no kind of {languages}"

  Scenario: a typed refusal on the lint path
    Given a rule whose step reads a column its input does not have
    When lower is called
    Then the rule is in Plan.unplanned with PlanError::Refused(CheckError::Located { .. })

Feature: decide the cut at load

  Scenario Outline: the three cuts
    Given a rule whose bases are <bases>
    When lower is called
    Then its PlannedRule.cut is <cut>

    Examples:
      | bases                                                   | cut          |
      | all project-held, hosted or the file relation            | ProjectOnly  |
      | read only within one file                                | FileLocal    |
      | read within each file and again across files             | Split(Cut)   |

  Scenario: a planted bug the cut test must catch
    Given a step marked file-local that reads a cross-file input
    When the cut contract test runs
    Then it fails

Feature: merge per worker

  Scenario: equal steps of two rules are one node
    Given two planned rules whose plans hold an equal step with an equal scope
    When logical is called with both rules
    Then the program has one node for that step
    And StepNodes maps each rule's step to that node

  Scenario: a step two rules cut differently
    Given two planned rules that cut an equal step differently
    When logical is called with both rules
    Then the program has two nodes for that step

Feature: judge one query

  Scenario: a valid query
    Given a checked query that lowers to 3 steps
    When judge is called
    Then the answer is JudgedQuery { steps: 3, headings: the emit step's typed columns in order }

  Scenario: the lowering refuses the query
    Given a checked query the lowering refuses
    When judge is called
    Then the answer is PlanError::Unplanned or PlanError::MissingEmit

  Scenario: no language linked
    Given empty kind vocabularies
    When judge is called
    Then no kind word is checked
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| row 1: one front end; the cut indexes closed readers once (start-up 341.3 -> 317.9 ms) | `partition/service.rs`, per rule over its own plan, inside `lower` | `Lower::lower` takes every pack in one call; `PlannedRule.steps`; `Partition::cut` |
| row 7: file-local rules leave the cross-file phase (dagster 26.127 -> 22.124 CPU-s, 1,245.4 -> 477.0 MiB) | `partition/` | `PlannedRule.cut` (`FileLocal`, `ProjectOnly`, `Split(Cut)`); `Crossing.columns`, `keys` |
| row 8: each pack lowered once, each rule its renumbered subset (888 -> 586 M instructions) | `lower/service.rs`, `partition/service.rs` | `lower(LowerRequest { packs, .. })` once per load; `PlannedRule.steps` |
| row 16: the scalar test pushed through an inner join into the scan (23.887 -> 23.267) | `passes/service.rs` (the axes stage) | `Passes::mark`; operators' `SelectArguments` |
| row 20: one shared plan per reader (64.064 -> 52.952 CPU-s) | `lower/service.rs` (`logical`) | `Lower::logical(plan, rules, then)`, `StepNodes` |
| row 23: closed capture by subject (project 29.306 -> 3.565) | `partition/types.rs` | `Crossing.subject: ryo_operators::SubjectScope` |
| row 35: step summaries decide pairs (django 11.60 -> 9.10) | `lower/step_nodes/` | node identity of the merged program, so operators' `StepSummary` is shared per node |
| row 40: in-process lowering (8.0 -> 0.093 CPU-s) | `lower/` | no encoded or precompiled pack in any signature |
| literal rows, predicates and projections interned (no figure recorded) | `lower/service.rs` (`SharedPlanData`) | one `Arc` per equal literal across the load |

Lost and not carried: row 27 (rules anchored at a node, 17 to 43 times worse) and row 46 (the separate engine crate).
Parked: row 53 reads `RuleCut::FileLocal` and asks nothing more of this crate. Not taken in this build: re-lowering an
observing rule's producers once per pack (64 ms on the largest pack), which M11 leaves as it is.

| Mechanism it must not change | Why |
|---|---|
| M9: each pack lowered alone and split per rule; the merge only in `logical`, per worker at `open` | rows 8 and 20 rest on it |
| M11: an observing rule lowered alone with its producers' text | build 139's behaviour; changing it is a later perf iteration |
| M48: two admissions, as build 139 (not this crate's code) | the start-up and one-worker cells it touches are held at build 139 |
| typing runs on the lint path (design decision D) | one path; a start-up regression is fixed in typing's per-step cost, never with a judge-only path |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| G1 instructions in `ryo_plan` (fastapi, dagster, hono, ripgrep, root) | measured beside the new tree | +0.2% or less where the crate is at least 1% of the total |
| G1 program total | measured beside the new tree | +0.2% or less |
| G3 allocator calls | measured beside the new tree | +0.5% or less |
| G2 peak heap, dagster and fastapi (row 7) | 419.3 MiB, 240.0 MiB | no worse beyond the noise floor (0.00%) |
| start-up and one-worker CPU cells | gate-outcome.md | no worse than build 139 beyond each cell's noise floor |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `LowerService::<E>::new` | `E::Compare: ryo_operators::Compare`, `E::Catalog: ryo_relations::Catalog`, `E::Operators: ryo_operators::OperatorCatalog`, `E::Passes: Passes`, `E::Partition: Partition`, `E::Instruments: Instruments` | edges/cli (`resources::run`), edges/sdk (`Linter::new`, `query::run`); handed to programs and validate |
| `PassesService::new` | `I: Instruments` | the same edges, passed in as `E::Passes` |
| `PartitionService::new` | `I: Instruments` | the same edges, passed in as `E::Partition` |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a `PassesService` or `PartitionService` inside `LowerService` | `E::Passes`, `E::Partition` through `new` |
| a comparison, a relation catalog, an operator catalog, another crate's service (no matcher of its own) | `E::Compare`, `E::Catalog`, `E::Operators` |
| a run or step evaluation to compute the cut | `OperatorCatalog::shape`, a pure read |
| a store, scheduler, cache, clock, allocator counter, span, global or singleton | the kit through `new` |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| none in this code at build 139 (no environment read, no feature in the lowering, the cut or the kind check) | not needed |
| the capture separator, an optional text threaded through the executor's lowering | the constant "/" in `lower/constants.rs` |
| the only cargo feature is the test-only `fixtures` (F15) | a `Lower` answering a fixed `Plan`, for programs' tests |

| Measuring point | Where | Rows in / out |
|---|---|---|
| `plan.lower` (`Lower`) | `Lower::lower` | yes: rules in the packs / planned rules |
| `plan.lower.pack` (`LowerPack`) | one pack lowered alone | yes: rules of the pack / steps |
| `plan.expansion` (`Expansion`) | numbered, hash-consed steps | yes: out: steps |
| `plan.typing` (`Typing`) | each step's typed columns | yes: in: steps typed |
| `plan.passes.uses` (`PassUses`) | `PassesService`, before the passes | no |
| `plan.passes.semijoins` (`PassSemijoins`) | `PassesService` | yes: out: steps marked |
| `plan.passes.counts` (`PassCounts`) | `PassesService` | yes: out: steps marked |
| `plan.passes.axes` (`PassAxes`) | `PassesService` | yes: out: steps marked |
| `plan.partition` (`Partition`) | `PartitionService`, one rule's cut | yes: the rule's steps / crossings |
| `plan.kind_check` (`KindCheck`) | each rule's first unknown kind word | no |
| `plan.logical` (`Logical`) | `Lower::logical` | yes: rules / nodes |
| `plan.judge` (`Judge`) | `Lower::judge` | yes: out: steps |

Places with deliberately no point (per element; measured out of process by crate): step numbering (hash-consing one
step); a column's use, asked per step and column; one word against the vocabularies; one step appended to the merged
program. No point is crossed per step, so there is no landing-gate line; the crate owns profile measure P38 (per-rule
compile and case times).

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Where the file and cross-file cut is decided | The plan decides it when rules load (`PlannedRule.cut`), with operators' `OperatorCatalog::shape` giving a step's output columns without running it | Accepted | rows 7 and 1 (the largest memory gain on record, dagster 1,245 -> 477 MiB) are the cut; it is a static fact of the plan and has no test today |
| 2 | Who owns the step type, and the plan's name | Operators own `OperatorCall` and its arguments; plan owns `Plan`, `PlannedRule`, `Cut`, and reads a written call's arguments itself (design decision C) | Accepted | one definition per operator; `FinishPlan` becomes `Plan` |
| 3 | Validate's plan half, and who builds the report | `judge` answers only steps, headings or the refusal; inbound/validate assembles the `query validate` report; the kind vocabularies live in relations | Accepted | relations read and operators used are ryoql's facts; the unknown word's place is ryoql's `locate` |
| 4 | Plan shape downstream | Each pack lowered alone and split per rule at load (`PlannedRule.steps`), merged per worker at execute's `open` through `logical`, as build 139 does (M9); one pack plan is a later perf iteration | Settled | move build 139's mechanisms behind the contract, never redesigned |
| 5 | Which old proof to restate | Main's 20 kind-check rows and 8 cut rows restated against `lower`, `judge` and `Cut`, plus a new cut contract test; main's optimizer tests recorded as not carried | Accepted | the cut and the kind check have no tests at build 139 |
| 6 | Where operator knowledge in the cut lives | Plan matches the typed `OperatorCall` variants it needs (select, axis, antijoin, the joins); no per-call read is added to operators | Made | the passes already match select and axis; no new operators surface |
| 7 | The computed-column stop (design A) | Computed columns are typed and checking continues; up to 694 mutant oracle rows change from accepted to refused | Accepted | one lowering with typed columns |
| 8 | Review check A2 for a domain concept | A2 reads, for a domain crate, "one trait per concept, named for its directory, its methods the ones its callers ask for"; `Lower` keeps `lower`, `logical` and `judge` | Accepted | `lower` and `judge` must run the same typed checks (REQ-PLAN-4); three services would invite a judge-only path |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| the passes read a call's input steps through `OperatorCatalog::inputs` (operators decision 16) and bind through `Compare::bind` | domain/plan builder | the hash-consing, reach, cut and kind check call them in place of build 139's `finish_plans::inputs` and `names_kind`; build 139 has no renumbering of a call's steps in operators (plan writes each call's steps); proved only by the stubs |
| every operator's output shape follows from its inputs' shapes alone (`OperatorCatalog::shape`) | domain/operators | build 139's schema read also used the run for host and observation schemas; not checked arm by arm |
| how often rules cut a shared step differently (each such step costs row 20 one node) | domain/plan | not counted on the largest pack |
| `ReaderPlan::add`'s host aliasing (one base per host table) is lost to the merge | domain/programs | request data the lowering cannot see; row 20's share of it is not measured |
| an observation's kinds follow from its producer's plan in the same lowering | domain/plan | argued, not checked |
| no `tm check` on a skeleton of the crate | integrator | nominal-type rules may object to `Box<[u8]>` and the context table's carried shape |
| inline `path:line` references in sheet prose | domain/plan | read by hand once, not script-checked; the `@rev:path:line` quotes are script-checked |
