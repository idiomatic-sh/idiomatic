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
/// Lowers a load's packs into plans, merges a worker's rule plans, judges one query; in: packs, plans, a checked query; out: Plan, a merged program, JudgedQuery.
pub trait Lower: Send + Sync {
    /// Once per load: every pack in, each lowered alone, one plan per rule out;
    /// typed checks, passes, kind check and cut inside.
    fn lower(&self, request: LowerRequest<'_>) -> Plan;
    /// Once per worker, at execute's `open`: merge the given rules' plans into one program,
    /// equal steps one node, and hand `then` the program and each rule step's node.
    fn logical<T>(&self, plan: &Plan, rules: &[RuleOrdinal],
                  then: impl FnOnce(&LogicalProgram<'_>, &StepNodes) -> T) -> T;
    /// Once per query: its steps and headings, or why it cannot be planned.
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
// No port: the crate needs none. Its two injected seams are its own interfaces:
/// Marks one pack's expanded steps in place (semijoins, counts, axes with pushdown); in: the steps; out: nothing, the steps are marked.
pub trait Passes: Send + Sync {            // src/passes/interface.rs; crossed per pack per load
    /// Marks the steps in place, as build 139's mark_through does; in: one pack's steps; out: nothing.
    fn mark(&self, steps: &mut Steps);
}
/// Cuts one rule's plan into per-file and cross-file steps; in: the pack's steps and the rule; out: the rule's cut and slice.
pub trait Partition: Send + Sync {         // src/partition/interface.rs; crossed per rule per load
    /// Computes one rule's cut and slice; in: the expanded steps and the rule's ordinal; out: PartitionedRule.
    fn cut(&self, steps: &Steps, rule: RuleOrdinal) -> PartitionedRule;
}
/// The expanded, typed steps of one pack; private fields, public only so the two seams can name it.
pub struct Steps { /* private: the expanded, typed steps of one pack */ }
/// One rule's RuleCut and RuleSlice as the cut answers them; private fields.
pub struct PartitionedRule { /* private: one rule's RuleCut and RuleSlice */ }
```

### 5.3 Factories (how an edge builds it)

```rust
/// The environment LowerService is built over: its six collaborators' types.
pub trait LowerEnv: Send + Sync {
    /// Operators' comparisons, used by the kind check.
    type Compare: ryo_operators::Compare + Send + Sync;
    /// Relations' catalog: a relation's scope, kinds and shape.
    type Catalog: ryo_relations::Catalog + Send + Sync;
    /// Operators' catalog: the output shape of a call from its inputs' shapes, read by typing and the cut.
    type Operators: ryo_operators::OperatorCatalog + Send + Sync;
    /// The marking passes, swappable; build 139's are PassesService.
    type Passes: Passes;
    /// The cut, swappable; build 139's is PartitionService.
    type Partition: Partition;
    /// The measuring adapter; InstrumentsOff in the product and gate images.
    type Instruments: ryo_measure::instruments::interface::Instruments;
}
impl<E: LowerEnv> LowerService<E> {
    /// Builds the service from its six collaborators; in: compare, catalog, operators, passes, partition, the kit; out: the service.
    pub fn new(compare: E::Compare, catalog: E::Catalog, operators: E::Operators,
               passes: E::Passes, partition: E::Partition, instruments: E::Instruments) -> Self;
}
impl<E: LowerEnv> Lower for LowerService<E> {}
impl<I: Instruments> PassesService<I> { pub fn new(instruments: I) -> Self; }       // build 139's passes
impl<I: Instruments> PartitionService<I> { pub fn new(instruments: I) -> Self; }    // build 139's cut
```

### 5.4 Key types

```rust
// src/lower/types.rs: what goes in
/// What one load hands lower: every pack, the hosted relations, the declared bases' shapes, the kind vocabularies.
pub struct LowerRequest<'a> { pub packs: &'a [PackPrograms], pub hosted: &'a [HostedRelation],
                              pub declared: &'a [DeclaredShape], pub kinds: &'a KindVocabularies }
/// One pack: its rules, their parsed fragments and the caller's context.
pub struct PackPrograms { pub rules: Vec<PackRule>, pub fragments: ParsedModules, pub context: RuleContext }
/// One rule of a pack: its id, its root source, its checked program and its role.
pub struct PackRule { pub rule: RuleId, pub source: QuerySourceId, pub program: RuleProgram, pub role: RuleRole }
/// Emits: reported; Observed: lowered for another rule, never reported, left out of the marks.
pub enum RuleRole { Emits, Observed }
/// The caller's values for a pack: parameters per rule, context tables, observations.
pub struct RuleContext { pub parameters: BTreeMap<RuleId, BTreeMap<ParameterName, PlanConstant>>,
                         pub tables: Vec<ContextTable>, pub observations: Vec<ContextObservation> }
/// A caller table: its relation, its column names and its entries.
pub struct ContextTable { pub relation: RelationName, pub columns: Vec<ColumnName>, pub entries: Vec<ContextEntry> }
/// One entry of a context table: its values in column order.
pub struct ContextEntry(pub Vec<ContextValue>);
/// One value of a context entry, as text.
pub struct ContextValue(pub Box<str>);
/// An observation a rule reads: its name, its columns and the rules producing it.
pub struct ContextObservation { pub name: ObservationName, pub columns: Vec<ColumnName>,
                                pub producers: Vec<ObservationProducer> }
/// One producer of an observation: the producing rule and its output name.
pub struct ObservationProducer { pub rule: RuleOrdinal, pub output: ObservationName }
/// The shape of a relation a linked language declares.
pub struct DeclaredShape { pub name: RelationName, pub shape: Shape }

// what comes out
/// What lower answers: the relation names by input number, one PlannedRule per planned rule, one UnplannedRule per refused rule.
pub struct Plan { pub relations: Vec<RelationName>, pub rules: Vec<PlannedRule>, pub unplanned: Vec<UnplannedRule> }
/// One rule's own plan: its steps numbered from 0, its emit, its cut and its file slice.
pub struct PlannedRule { pub rule: RuleOrdinal, pub steps: Vec<OperatorCall>, pub emit: RuleEmit,
                         pub cut: RuleCut, pub slice: RuleSlice }
/// Whether the rule writes an emit; a caller refuses Unwritten with PlanError::MissingEmit.
pub enum RuleEmit { Unwritten, Written(PlanEmit) }
/// The rule's findings step, its subject and its key columns.
pub struct PlanEmit { pub step: StepNumber, pub subject: EmitSubject, pub key: Vec<ColumnName> }
/// A rule lower could not plan and the typed reason.
pub struct UnplannedRule { pub rule: RuleOrdinal, pub reason: PlanError }
/// What judge answers: the step count of the plan that runs and the emit step's headings.
pub struct JudgedQuery { pub steps: StepCount, pub headings: Vec<ColumnName> }
/// The map from (rule, step) to the merged program's node, handed to logical's continuation.
pub struct StepNodes { /* private */ }
impl StepNodes { pub fn node(&self, rule: RuleOrdinal, step: StepNumber) -> PlanNodeId; }

// src/partition/types.rs: each rule's cut, decided at load
/// Where a rule runs: only within each file, only in the cross-file phase, or split with what crosses.
pub enum RuleCut { FileLocal, ProjectOnly, Split(Cut) }
/// A split rule's cut: each step's scope, what crosses (sorted by step), the emit's scope.
pub struct Cut { pub steps: Vec<StepScope>, pub crossing: Vec<Crossing>, pub emit: StepScope }
/// One relation a cross-file reader reads: its step, columns, key filters, node bound and subject scope.
pub struct Crossing { pub step: StepNumber, pub columns: ColumnSet, pub keys: Vec<CrossingKey>,
                      pub bound: CrossingBound, pub subject: SubjectScope }
/// Which rows of a crossing can be needed: all, keyed by a column, reachable nodes, or below an ancestor domain.
pub enum CrossingBound { All, KeyedBy { column: ColumnNumber, nodes: NodeDemand },
                         Reachable(NodeDemand), BelowAncestorDomain(StepNumber) }
/// The nodes a crossing can need, built from columns and tree extents.
pub enum NodeDemand { Column { step: StepNumber, column: ColumnNumber, keys: Vec<CrossingKey> },
                      Children(Box<NodeDemand>, NodeExtent), Below(Box<NodeDemand>, NodeExtent),
                      Above(Box<NodeDemand>, NodeExtent), Union(Vec<NodeDemand>) }
/// One literal equality a crossing row must satisfy: its column and key bytes.
pub struct CrossingKey { pub column: ColumnNumber, pub text: KeyBytes }
/// A crossing key's bytes, interned at load by programs.
pub struct KeyBytes(pub Box<[u8]>);
/// Whether a rule's held relations can be read as each file's own rows.
pub enum RuleSlice { Sliced(FileSlice), Unsliced }
/// The relations read as each file's own rows and the steps that are then per file.
pub struct FileSlice { pub relations: Vec<Relation>, pub steps: Vec<StepScope> }

// src/lower/errors.rs and the rule id
/// Why a rule or query cannot be planned; each message equals build 139's.
pub enum PlanError { MissingEmit, UnknownKind(UnknownKind), Unplanned(PlanLoweringError), Refused(CheckError) }
/// A kind word no linked language names, and the languages asked.
pub struct UnknownKind { pub word: KindWord, pub languages: Vec<LanguageName> }   // Display: "kind `{word}` names no kind of {languages}"
/// Why the lowering refused a rule; carried in PlanError::Unplanned.
pub enum PlanLoweringError { NotGiven(WrittenText), OperatorArgument { operator: WrittenText, argument: WrittenText },
                             RelationArgument(WrittenText), UnknownFragment(WrittenText), UnknownParameter(WrittenText),
                             UnknownStep(WrittenText), UnnamedColumn, Unread(WrittenText) }
/// Text as the rule wrote it, quoted in a refusal.
pub struct WrittenText(pub Box<str>);
/// The subject an emit names.
pub struct EmitSubject(pub Box<str>);
/// A rule's id: made from non-blank WrittenText, shown through Display.
pub struct RuleId { /* private */ }          // TryFrom<WrittenText, Error = RuleIdSchemaError>, Display, Clone, Ord
/// Why a rule id was refused: Blank ("a rule id is not blank").
pub enum RuleIdSchemaError { Blank }         // "a rule id is not blank"
/// The crate's measuring points, each a stable point name.
pub enum PlanPoint { Lower, LowerPack, Expansion, Typing, PassUses, PassSemijoins, PassCounts, PassAxes,
                     Partition, KindCheck, Logical, Judge }   // From<PlanPoint> for PointName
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
| the only cargo feature is the test-only `fixtures` (flags-audit F15) | a `Lower` answering a fixed `Plan`, for programs' tests |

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
| `OperatorCall::inputs` and a renumbering of a call's input steps, and a bound form of `Compare` | domain/operators | without them the hash-consing, reach, cut and kind check need a sixth operator list; this blocks building |
| every operator's output shape follows from its inputs' shapes alone (`OperatorCatalog::shape`) | domain/operators | build 139's schema read also used the run for host and observation schemas; not checked arm by arm |
| how often rules cut a shared step differently (each such step costs row 20 one node) | domain/plan | not counted on the largest pack |
| `ReaderPlan::add`'s host aliasing (one base per host table) is lost to the merge | domain/programs | request data the lowering cannot see; row 20's share of it is not measured |
| an observation's kinds follow from its producer's plan in the same lowering | domain/plan | argued, not checked |
| no `tm check` on a skeleton of the crate | integrator | nominal-type rules may object to `Box<[u8]>` and the context table's carried shape |
| inline `path:line` references in sheet prose | domain/plan | read by hand once, not script-checked; the `@rev:path:line` quotes are script-checked |
