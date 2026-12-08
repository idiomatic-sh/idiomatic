# domain/programs: Technical Requirements

## Programs crate directory structure

Target at the programs work order, with the existing source roles and the domain suite layout.

```text
idiomatic-sh-ryo-programs/
├── Cargo.toml
├── README.md
├── src/
│   ├── bind.rs
│   ├── bind/
│   │   ├── concepts.rs
│   │   ├── concepts/
│   │   │   ├── classification.rs
│   │   │   ├── classification/
│   │   │   │   ├── service.rs
│   │   │   │   ├── service_test.rs
│   │   │   │   └── types.rs
│   │   │   ├── merge.rs
│   │   │   └── merge/
│   │   │       ├── service.rs
│   │   │       ├── service_test.rs
│   │   │       └── types.rs
│   │   ├── constants.rs
│   │   ├── interface.rs
│   │   ├── service.rs
│   │   ├── service_test.rs
│   │   ├── types.rs
│   │   └── types_test.rs
│   ├── cases.rs
│   ├── lib.rs
│   ├── load.rs
│   └── load/
│       ├── concepts.rs
│       ├── concepts/
│       │   ├── admission.rs
│       │   ├── admission/
│       │   │   ├── service.rs
│       │   │   └── service_test.rs
│       │   ├── assembly.rs
│       │   ├── assembly/
│       │   │   ├── service.rs
│       │   │   ├── service_test.rs
│       │   │   └── types.rs
│       │   ├── catalog_parse.rs
│       │   └── catalog_parse/
│       │       ├── service.rs
│       │       ├── service_test.rs
│       │       └── types.rs
│       ├── constants.rs
│       ├── errors.rs
│       ├── interface.rs
│       ├── service.rs
│       ├── service_test.rs
│       ├── types.rs
│       └── types_test.rs
├── benches/
│   ├── performance.rs
│   ├── suites.rs
│   └── suites/
│       ├── bind.rs
│       └── load.rs
└── tests/
    ├── contracts.rs
    ├── fixtures/
    │   └── load/
    │       └── django/
    │           ├── boundaries.bin
    │           └── case.toml
    ├── suites/
    │   └── instruments/
    │       └── contract.rs
    └── support/
        ├── instruments/
        │   └── recorder.rs
        ├── lower/
        │   └── fake.rs
        └── parse/
            └── fake.rs
```

### Source role ownership

| Concept | Data or contract | Operations and their owner |
|---|---|---|
| `bind` | BoundPrograms keeps its private plan, bindings and effective cut. | Bind inputs and read the bound plan, effective cut, emissions, bindings and crossings. |
| `load` | Programs stores immutable loaded programs and shared backing. Keep its visibility doctests on the declaration. | Load, select and read plans, symbols, admission, coverage and program inputs. |

The first tree is the package inventory. Use the [domain role rules](../../PATTERN.md#62-domain-roles-and-operation-ownership)
for each role. The destination columns in [moves.tsv](moves.tsv) and [tests.tsv](tests.tsv) locate implementation and proof.


### Package suites and migration

Apply the following destination overrides when consuming [moves.tsv](moves.tsv) and [tests.tsv](tests.tsv).
Carry the remaining source and role-local tests to their listed paths.

| Existing proof or source | Destination and owner |
|---|---|
| `tests/points.rs` in the move and test inventories | `tests/suites/instruments/contract.rs`, run by `tests/contracts.rs`. Preserve `programs_enters_every_point`: exercise Load and Bind, check the six point names, paired exits, counts and typed outcomes. |
| Local Parse and Lower fixtures and point log | `tests/support/parse/fake.rs` and `tests/support/lower/fake.rs` read the recorded replies from the verified capture for the selected invocation. `tests/support/instruments/recorder.rs` observes their caller's points. |
| `load/rules` and `bind/rules` in `benches/performance.rs` | Keep the Cargo entry point and N/4N comparisons. `benches/suites/load.rs` and `benches/suites/bind.rs` isolate the production services. |
| Captured production boundaries | `tests/fixtures/load/{django,dagster,vscode,ruff}/case.toml` pin the harness-enforced four-corpus matrix via `ryo_replay::Suite::run_corpus_matrix` and `verify-domain-suites.py` (use `crates/ryo/scripts/capture-corpus-fixtures.py` to generate and hash-verify manifests). Each corpus's checked capture stores the load input, bind request, starting dictionary, collaborator replies and expected results for both replays from build 139 (`2a207464ce`). |

The manifest lists both `load` and `bind`. Both consume the same immutable capture, the single source
of the expected replies. The runner prepares the fixture-backed ports before measuring either operation.
Keep a fake or recorder private to this package. A bench can include its source via a local module path.
Load verifies the accepted rules and refusals in input order. Bind restores the selected load, language and
starting dictionary before measurement and verifies the resulting graph and binding reads. Run the two
production services separately and compare those outputs with the captured answers. On the whole-program
path, verify the real load and bind points under §9. Keep the two compile-fail doctests on the shared values.

For the builder, `cargo test -p idiomatic-sh-ryo-programs --test contracts` must execute the named point
case. Run the package's ordinary unit tests and doctests as well. Select the component cases through
`cargo bench -p idiomatic-sh-ryo-programs --bench performance`. CI compares the required subjects and
case identities with actual passing runs and rejects an orphaned file, an ignored case or a digest mismatch.
The integrator retains the existing allocation gate on the whole workload. This crate has no specified
package-local allocation budget. See the [domain suite contract](../../PATTERN.md#domain-test-suites).

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.12 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.11 | the crate's build | open |

## 1. Purpose

Programs owns a request's rules made ready to run. Load prepares each rule's own plan; bind prepares the shared
file-local plan before execution. Project reads individual plans for closed work.

## 2. Scope

| In | Out |
|---|---|
| one load per missing compatible group, with per-rule admission, coverage and own prepared plan | parsing RyoQL (domain/ryoql) |
| typed per-rule refusals (`RuleRefusal`), today's sentences byte for byte | lowering, the file and cross-file cut, the merge (`Lower::logical`) (domain/plan) |
| binding actual request inputs and merging through Lower::logical | kernel preparation (operators) |
| crossing keys interned in the owner dictionary during bind | dictionary implementation (symbols) |
| `LinkedLanguage` and `Supply`: a language's load facts as data | knowing any language; the caller that links the languages fills `LinkedLanguage` from the language's answers (section 11) |
| the admission flags of each rule (`Admission`), read by lint | the per-request admission and its refusals (inbound/lint) |
| `ProgramsPoint` and its measuring points | which rules run on a file (application/screen); running them (application/execute) |
| | deduplicating a call's rules and a repeated rule id (inbound/lint) |

## 3. Definitions

| Term | Meaning |
|---|---|
| load | Lower and admit the rules of one missing compatible group. |
| pack | Independent rules with a shared catalog batch together. An observer retains its own context. |
| observing rule | Reads a producer output by its ordinal in the same lowering. |
| bind | Prepare a compatible load/language once before workers start. |
| Programs | Shared immutable load plans, refusals, host declarations, admission, coverage and seed words. |
| BoundPrograms | Shared merged plan, owned local-step map and reads, crossings, emit or refusal per binding. |
| `BindLanguage` | `Claimed(&LinkedLanguage)` for files a language claims, `Unclaimed` for files no language claims. |
| `LinkedLanguage` | a language's load facts as data: its kind vocabulary, what it supplies per relation, the relations it declares. |
| refusal | `RuleRefusal`: why one rule is refused; `load` and `bind` never fail as a whole. |
| the kit | the injected measuring adapter `I: instrumentation::Instruments`; `InstrumentsOff` in the product. |
| form B | PATTERN.md section 7: a service holding other crates' services takes one environment trait (`LoadEnv`, `BindEnv`). |
| build 139 | the perf branch tip, commit 2a207464c, the reference the gate compares against. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| table, symbols, relations, operators, ryoql, plan, measure | none | lint loads missing groups; execute binds; screen and project borrow the results | compatible group at load; compatible load/language at bind |

No outbound crate is imported: languages enter as `LinkedLanguage` data, which the caller that links the languages fills
(outbound imports domain). Programs is last in the domain order and nothing below names it.

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
/// Prepares one group of rules sharing referenced host declarations.
pub trait Load: Send + Sync {
    /// Lowers every rule of the call as build 139 admits them.
    /// In: the packs, hosted relations and linked languages. Out: `LoadedRules`; never fails: a bad rule is in
    /// `refused`.
    fn load(&self, request: LoadRequest<'_>) -> LoadedRules;
}
/// Prepares the actual bindings of one compatible load and language on the owner.
pub trait Bind: Send + Sync {
    /// Merges the bindings, interning crossing keys in the owner dictionary.
    /// In: the load's `Programs`, the language and rules, the owner dictionary. Out: `BoundPrograms`; never fails.
    fn bind(&self, programs: &Programs, request: BindRequest<'_>, words: &mut impl ryo_symbols::Intern)
        -> BoundPrograms;
}
```

The dictionary is lent to `bind` as `&mut impl Intern` within the one call and never kept; `bind` passes it down its own
call to operators' `Prepare::prepare`, as build 139's `bind` and `ReaderPlan::add` write into one `Run`
(check_session.rs:979-981). PATTERN.md REQ-PAT-9 states that rule: a lent dictionary may pass down the call's own chain,
and no callee keeps it or hands it to another thread (decision 10). `bind` is domain and cannot name execute's scratch,
which owns the dictionary.

### 5.2 Ports (what the crate needs or implements)

The environments receive Parse, Lower, Prepare, Terms and Instruments for load, and Lower, Prepare and Instruments
for bind. Only the edges compose implementations.

### 5.3 Factories (how an edge builds it)

```rust
/// The environment `LoadService` is built over (form B).
pub trait LoadEnv: Send + Sync {
    /// Ryoql's parser: each catalog parsed once, each pack's rules parsed.
    type Parse: ryo_ryoql::Parse;
    /// Plan's lowering, called once per load over every pack; its `logical` makes each rule's own program.
    type Lower: ryo_plan::Lower;
    /// Operators' prepare, which prepares each rule's own plan once at load (build 139's `Program.plan`).
    type Prepare: ryo_operators::Prepare + Send + Sync;
    /// The measuring adapter; `InstrumentsOff` in the product and gate images.
    type Instruments: instrumentation::Instruments;
    /// The declared terms used to seed ordinary public words.
    type Terms: ryo_relations::Terms + Send + Sync;
}
impl<E: LoadEnv> LoadService<E> {
    /// Receives the dependencies used to parse, lower, prepare, seed and measure a load.
    pub fn new(p: E::Parse, l: E::Lower, prep: E::Prepare, terms: E::Terms, kit: E::Instruments) -> Self;
}
impl<E: LoadEnv> Load for LoadService<E> {}

/// The environment `BindService` is built over (form B).
pub trait BindEnv: Send + Sync {
    /// Plan's lowering, whose `logical` merges the selected rule plans.
    type Lower: ryo_plan::Lower;
    /// Operators' prepare, which prepares the merged program over the owner dictionary.
    type Prepare: ryo_operators::Prepare + Send;
    /// Supplies ordinary relation scope, fact form and tree reading during binding.
    type Catalog: ryo_relations::Catalog + Send + Sync;
    /// The measuring adapter; `InstrumentsOff` in the product and gate images.
    type Instruments: instrumentation::Instruments;
}
impl<E: BindEnv> BindService<E> {
    /// Builds the bind service once, at an edge; execute holds it. In: the lowering, the prepare, the catalog and the kit. Out: the
    /// service.
    pub fn new(lower: E::Lower, prepare: E::Prepare, catalog: E::Catalog, instruments: E::Instruments) -> Self;
}
impl<E: BindEnv> Bind for BindService<E> {}
```

Private service tests exercise LoadService and BindService directly with local mocks.
Load's mixed case retains the accepted rule's own plan and returns the bad rule's ordinal and refusal.
Bind's mixed case checks the successful binding's emit and reads, and reads the failure at the refused binding.
Load implementers call load::service::programs with the frozen dictionary, its reserved absent ID, the owned lowered
catalogs and LoadEntry records keyed by original ordinal. The accepted AdmittedRule owns its graph, bases,
hosts, flags and coverage for each eligible slice. Read cut and emit from its catalog plan by ordinal.
Retain refused ordinals and reasons. LoadedRules.refused lists them in request order.
Bind implementers call bind::service::bound_programs with the merged graph, StepNodes, inputs indexed by relation input
and BindEntry records in attempt order. Index each entry by actual binding number. Publish successful
bindings by original ordinal in that order. BoundRule carries its effective cut, emit, reads and crossings.
Both constructors move their inputs. Tests and probes use local mocks for imported traits.
Use the seven Ryo production dependencies from IMPORTS. The only dev addition is divan.

### 5.4 Key types

```rust
// src/load/types.rs: what goes in
/// One group within a lint admission.
pub struct LoadRequest<'a> {
    /// The group's rules, by module catalog.
    pub packs: &'a [PackSource<'a>],
    /// The referenced host declarations for this compatible group.
    pub hosted: &'a [HostedRelation],
    /// Each linked language's load facts.
    pub languages: &'a [LinkedLanguage],
}
/// The rules of one module catalog.
pub struct PackSource<'a> {
    /// The catalog, parsed once.
    pub modules: &'a QueryModuleCatalog,
    /// Its rules.
    pub rules: &'a [RuleSource<'a>],
}
/// One rule as the caller wrote it.
pub struct RuleSource<'a> {
    /// Its id.
    pub rule: &'a RuleId,
    /// Reported or only observed.
    pub role: RuleRole,
    /// Its text.
    pub text: &'a RuleText,
    /// Its parameter values.
    pub parameters: &'a [Parameter],
    /// Original load position assigned before grouping or parsing.
    pub ordinal: RuleOrdinal,
    /// The bound tables for this consumer, empty when none are supplied.
    pub tables: &'a [ryo_plan::ContextTable],
    /// Producer outputs addressed in the original load numbering.
    pub observes: &'a [ContextObservation],
}
/// One parameter value.
pub struct Parameter {
    /// The parameter's name (operators' one definition).
    pub name: ParameterName,
    /// Its value.
    pub value: PlanConstant,
}
/// The link composer's load facts for a language, assembled from its linked names and declarations.
pub struct LinkedLanguage {
    /// Its kinds, read by the kind check.
    pub vocabulary: KindVocabulary,
    /// How it supplies each relation, read at bind.
    pub supplies: Vec<RelationSupply>,
    /// The relations it declares, with their shapes.
    pub declares: Vec<ryo_plan::DeclaredShape>,
}
/// How a language supplies one relation.
pub struct RelationSupply {
    /// The relation.
    pub relation: Relation,
    /// How it is supplied.
    pub supply: Supply,
}
/// How a language supplies a relation.
pub enum Supply {
    /// A numbered loan of rows the language already holds.
    Embedded,
    /// Filled by the language per file.
    Filled,
    /// Read over the file's own tree.
    Tree,
    /// Not supplied; an optional relation answers unavailable.
    Unavailable,
}

// what a load answers
/// What `load` answers for one call.
pub struct LoadedRules {
    /// The accepted rules, lowered.
    pub programs: Programs,
    /// Each refused rule and why.
    pub refused: Vec<RefusedRule>,
}
/// One refused rule.
pub struct RefusedRule {
    /// The rule, by ordinal.
    pub rule: RuleOrdinal,
    /// Why.
    pub refusal: RuleRefusal,
}
/// Why one rule is refused; `Display` gives today's sentences byte for byte. `Clone`: `Programs` keeps each load
/// refusal and the shared `BoundPrograms` answers it from `reads`.
pub enum RuleRefusal {
    /// Lowering refused the rule; full validation may explain that refusal.
    Plan(PlanError),
    /// The rule's admission or preparation fault, preserving prior refusals at merge.
    Operator(OperatorFault),
    /// It reads a declared relation no language declares ("no reader declares file relation {name}").
    UnknownRelation {
        /// The relation.
        name: RelationName,
    },
    /// It reads a project-scope relation that its layout does not lay out ("{name} needs closed project facts").
    ProjectFacts {
        /// The relation.
        name: RelationName,
    },
    /// The run has no schema for a relation it reads ("no engine schema").
    NoEngineSchema,
    /// Its module catalog does not read ("module {id}: {error}").
    Module(UnreadFragment),
}
/// Owned data for a successfully prepared rule.
pub struct AdmittedRule {
    /// The own graph prepared against this load dictionary.
    pub plan: PreparedProgram,
    /// Base occurrences keep their own-plan node addresses.
    pub bases: Box<[ProgramBase]>,
    /// Referenced hosts determine which bindings need caller tables.
    pub hosted: Box<[HostedNumber]>,
    /// Flags used by lint to select the execution path.
    pub admission: Admission,
    /// Coverage for the ordinary cut and each eligible file slice.
    pub coverage: Vec<(BindingSlice, RuleCoverage)>,
}
/// Outcome of one rule in original request order.
pub struct LoadEntry {
    /// Original request ordinal used by all rule reads.
    pub rule: RuleOrdinal,
    /// Own-plan reads or the reason the rule cannot run.
    pub result: Result<AdmittedRule, RuleRefusal>,
}
/// The load's value: each rule's own plan, cut, emit, host relations and admission flags, each load refusal, and the
/// Frozen words and owned rule outcomes are shared by clones. The value is Send + Sync with private fields.
/// Read `cut`, `emit`, `plan`,
/// `bases`, `hosted` and `admission` are read for admitted rules. LoadedRules.refused carries refusals.
pub struct Programs { /* private */ }
// src/load/service.rs
/// Owns the seed, its reserved absent word, lowered catalogs and ordered rule outcomes.
pub fn programs(symbols: FrozenDictionary, absent: TextId, catalogs: Vec<Plan>, rules: Vec<LoadEntry>) -> Programs;
/// Answers a rule's cut, read by project and lint. In: the rule. Out: file-local, project-only, or what crosses.
pub fn cut(programs: &Programs, rule: RuleOrdinal) -> &RuleCut;
/// Answers a rule's findings step in its own plan. In: the rule. Out: its `PlanEmit`.
pub fn emit(programs: &Programs, rule: RuleOrdinal) -> &PlanEmit;
/// The frozen load seed supplies ordinary empty, links, declared terms and words interned by the rule plans.
/// It retains the load's sole reservation so both execution paths can use absent_word().
pub fn symbols(programs: &Programs) -> &FrozenDictionary;
/// The reserved empty-spelling NULL identity preserved in every worker seed.
pub fn absent_word(programs: &Programs) -> TextId;
/// The split rule's plan uses only TextIds retained by the seed, as in build 139's Program.plan
/// (lower.rs:244), which the cross-file run runs (batch.rs:782-783). In: the rule. Out: its prepared plan.
pub fn plan(programs: &Programs, rule: RuleOrdinal) -> &PreparedProgram;
/// Lends every base occurrence in lowered order so project can address each matching node in this rule's plan.
pub fn bases(programs: &Programs, rule: RuleOrdinal) -> &[ProgramBase];
/// Answers the host relations a rule's plan names (batch.rs:252-259); lint dedups requests by it. In: the rule.
/// Out: their numbers.
pub fn hosted(programs: &Programs, rule: RuleOrdinal) -> &[HostedNumber];
/// Answers a rule's admission flags, computed at load (batch.rs:205-213). In: the rule. Out: its `Admission`.
pub fn admission(programs: &Programs, rule: RuleOrdinal) -> &Admission;
/// Coverage of the ordinary or selected file slice for partial inputs.
pub fn coverage(programs: &Programs, rule: RuleOrdinal, slice: BindingSlice) -> &RuleCoverage;
/// One lowered base occurrence retained for project to select relations and seed incomplete inputs.
pub struct ProgramBase {
    /// The relation name project matches against its selected inputs.
    pub name: RelationName,
    /// The node project seeds in the rule's own prepared plan.
    pub node: PlanNodeId,
}
/// Reachability and negative dependencies used to report partial evidence.
pub struct RuleCoverage {
    /// Scope of the rule's output.
    pub emit: StepScope,
    /// Local steps consumed by a closed step.
    pub frontiers: Box<[StepNumber]>,
    /// Relations reached from the output.
    pub reads: Box<[RelationName]>,
    /// Inputs whose absence changes a file result.
    pub negative_file: Box<[RelationName]>,
    /// Inputs whose absence changes a project result.
    pub negative_project: Box<[RelationName]>,
}
/// A rule's admission flags, read by lint to choose closed or per-file work and to refuse (batch.rs:274-312).
pub struct Admission {
    /// Whether a host relation the rule reads has a `File` column (build 139's `numbered_host`).
    pub file_cells: HostFiles,
    /// A referenced host has a File column and every such base occurrence is local.
    pub sliced_host: HostSlicing,
    /// Whether the rule reads the project's file inventory (`filesystem.file`).
    pub file_inventory: InventoryNeed,
    /// Whether the rule's project relations are proved file-sliced, so a request with an inventory runs it per file.
    pub layout: LayoutUse,
}
/// Build 139's `file_cells`, read for lint's inventory fallback (batch.rs:319).
pub enum HostFiles {
    /// A host relation the rule reads has a `File` column.
    Keyed,
    /// None has.
    Unkeyed,
}
/// Build 139's `sliced_host`.
pub enum HostSlicing {
    /// At least one referenced File-bearing host, all such accesses local.
    Sliced,
    /// No numbered host, or at least one nonlocal File-bearing host access.
    Unsliced,
}
/// Build 139's `file_inventory`.
pub enum InventoryNeed {
    /// The rule reads `filesystem.file`.
    Needed,
    /// It does not.
    Unneeded,
}
/// Build 139's `layout.is_some()`.
pub enum LayoutUse {
    /// The project relations are proved file-sliced (plan's `RuleSlice::Sliced`, host-checked).
    Proved,
    /// They are not.
    Unproved,
}

/// The owner's selected bindings for one language and compatible load.
pub struct BindRequest<'a> {
    /// The language whose declared supplies apply.
    pub language: BindLanguage<'a>,
    /// Actual bindings in call order, including aliases and selected slice.
    pub bindings: &'a [ryo_plan::WorkerRule],
    /// Interned owner words indexed by actual language kind code.
    pub kind_words: &'a [ryo_table::CellWord],
}
/// Distinguishes files claimed by a linked language from unclaimed files.
pub enum BindLanguage<'a> {
    /// Files a language claims: its declarations and supplies.
    Claimed(&'a LinkedLanguage),
    /// Files no language claims: build 139's binding with no parser.
    Unclaimed,
}
/// Owned data for a successfully prepared binding.
pub struct BoundRule {
    /// Output of this binding in the merged graph.
    pub emit: BoundEmit,
    /// Cut for the selected binding slice.
    pub cut: RuleCut,
    /// Selected reads used by execution.
    pub reads: RuleReads,
    /// Crossing filters in the owner dictionary.
    pub crossings: Box<[BoundCrossing]>,
}
/// Outcome of one actual binding in attempt order.
pub struct BindEntry {
    /// Load ordinal used to group successful bindings.
    pub rule: RuleOrdinal,
    /// Actual binding number used to look up the outcome.
    pub binding: BindingNumber,
    /// Effective binding reads or the retained fault.
    pub result: Result<BoundRule, RuleRefusal>,
}
/// The owner's immutable plan and records for one load and language.
pub struct BoundPrograms { /* private */ }
// src/bind/service.rs
/// Owns the merged graph, binding step map, input classifications and ordered binding outcomes.
pub fn bound_programs(plan: PreparedProgram, nodes: StepNodes, inputs: Vec<InputSource>, bindings: Vec<BindEntry>) -> BoundPrograms;
/// Lends the prepared merged graph shared by workers.
pub fn plan(bound_programs: &BoundPrograms) -> &PreparedProgram;
/// Effective cut for this binding, used by screen to choose roots.
pub fn cut(bound_programs: &BoundPrograms, binding: BindingNumber) -> &ryo_plan::RuleCut;
/// Maps a step of the original rule through its actual binding.
pub fn node(bound_programs: &BoundPrograms, binding: BindingNumber, step: StepNumber) -> PlanNodeId;
/// Lends a successful binding's output.
pub fn emit(bound_programs: &BoundPrograms, binding: BindingNumber) -> &BoundEmit;
/// Lends the binding's selected file reads or its retained refusal.
pub fn reads(bound_programs: &BoundPrograms, binding: BindingNumber) -> Result<&RuleReads, &RuleRefusal>;
/// Resolves an ordinary unaliased input.
pub fn input(bound_programs: &BoundPrograms, input: RelationInput) -> InputSource;
/// Lends the key filters for the binding's crossings.
pub fn crossings(bound_programs: &BoundPrograms, binding: BindingNumber) -> &[BoundCrossing];
/// Lists successful bindings of this load ordinal in call order.
pub fn bindings(bound_programs: &BoundPrograms, rule: RuleOrdinal) -> &[BindingNumber];
/// Selected file inputs for one successful binding.
pub struct RuleReads {
    /// The relations the language fills, with what is demanded of each.
    pub filled: Box<[FilledRead]>,
    /// The declared relations it reads by name.
    pub declared: Box<[RelationName]>,
    /// Base and render needs of the actual file steps; screen contributes clause demand.
    pub tree: Box<[TreeNeed]>,
    /// The hosted relations it reads; empty means the rule is request-invariant.
    pub hosted: Box<[HostedNumber]>,
}
/// One filled relation a rule reads.
pub struct FilledRead {
    /// The relation.
    pub relation: Relation,
    /// What the rule demands of it.
    pub demand: Demand,
}
/// What a rule needs of the file's tree.
pub enum TreeNeed {
    /// Node fields.
    Fields,
    /// Rendered text.
    Render,
    /// Words.
    Words,
}
/// Where one input's rows come from.
pub enum InputSource {
    /// Filled by the language.
    Filled(Relation),
    /// A declared relation, by name.
    Named(RelationName),
    /// An ordinary project input identified by relation; selected layout parts use supplied addresses.
    Project(RelationName),
    /// An ordinary host declaration; actual supplied tables are addressed through PlanInput::Supplied.
    Hosted(HostedNumber),
    /// None: the input is absent for this language.
    Absent,
}
/// A rule's emit node in the shared plan.
pub struct BoundEmit {
    /// The node.
    pub node: PlanNodeId,
    /// The subject column.
    pub subject: ColumnNumber,
    /// The key columns.
    pub key: Box<[ColumnNumber]>,
}
/// What crosses for a rule, keys bound to the owner dictionary (build 139's `Bound.filters`); the output's number is
/// execute's, made from its projection (ledger L62, L75).
pub struct BoundCrossing {
    /// Its key filters: the cut's filter words interned into the lent dictionary (check_session.rs:665-667).
    pub keys: Box<[BoundKey]>,
}
/// One key filter, its word interned.
pub struct BoundKey {
    /// The column tested.
    pub column: ColumnNumber,
    /// The word, in the worker's dictionary.
    pub word: TextId,
}
/// The crate's measuring points; `From<ProgramsPoint> for PointName` gives each its stable name.
pub enum ProgramsPoint {
    /// `programs.load`: one call.
    Load,
    /// `programs.load.parse`: around the injected parser.
    LoadParse,
    /// `programs.load.lower`: around the injected lowering.
    LoadLower,
    /// `programs.load.assemble`: assembling `Programs`.
    LoadAssemble,
    /// `programs.bind`: one compatible load and language.
    Bind,
    /// `programs.bind.rule`: one rule bound.
    BindRule,
}
```

Types named from other crates: plan's `Lower`, `RuleCut`, `RuleId`, `RuleRole`, `ContextObservation`, `PlanError`,
`PlanEmit`; operators' `Prepare`, `PreparedProgram`, `RuleOrdinal`, `PlanNodeId`, `StepNumber`, `Demand`,
`PlanConstant`, `ParameterName`, `OperatorFault`, `RelationInput`, `HostedNumber`; ryoql's `Parse`,
`QueryModuleCatalog`, `RuleText`, `UnreadFragment`; relations' `Relation`, `RelationName`, `HostedRelation`,
`KindVocabulary`; table's `Shape`, `ColumnNumber`; symbols' `FrozenDictionary`, `Dictionary`, `Intern`, `TextId`;
Both shared values satisfy Send + Sync; Programs::clone shares its backing.

Load interns ordinary empty, link words and the declared terms supplied by Terms::declared_terms. Its only reservation
is the empty-spelling absent sentinel. Load retains its TextId and freezes the dictionary after single-rule preparation.
Execute reserves each selected language reason with the spelling `unknown: {reason}` and interns ordinary kind names.
Both runners use load::service::absent_word() in their seeded dictionaries.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-PROGRAMS-1 | Load MUST admit each missing compatible group once. Parse each source once, lower the packs together, derive admission and coverage from plan shapes, prepare each rule's own plan and retain its ordered base occurrences and node addresses. | each_rule_keeps_its_load_time_plan, observing_rule_reuses_producers, one_lowering_per_catalog_group, admission_flags_as_build_139; upgrades 2 and 3 gate cells |
| REQ-PROGRAMS-2 | `load` and `bind` MUST NOT fail as a whole: each failure MUST be one rule's, in `refused` or from `bind::service::reads`, with today's refusal sentences byte for byte. | tests `one_bad_rule_refuses_only_itself`, `binding_refusals_keep_their_sentences`, `blank_rule_is_refused_before_any_compile`, `a_failed_prepare_refuses_the_binding` |
| REQ-PROGRAMS-3 | The owner MUST share immutable Programs and BoundPrograms. Bind all actual jobs once per compatible load/language on the owner, preserving selected aliases and slices. | two_binds_give_equal_reads, bound_plan_shares_equal_steps, both sealed-value doctests; upgrade 4 gate cells |
| REQ-PROGRAMS-4 | The crate MUST own only the prepared rules: parsing is ryoql's, lowering and the cut are plan's, kernels are operators', which rules run on a file is screen's, running them is execute's. | the listing check: programs owns only the prepared set |

## 7. Behaviour

Lint sends one envelope of missing admissions in first-occurrence order. Domain Load receives one compatible group
per invocation. Its rules and referenced host declarations identify the group. Reuse admissions only for matching
rules and referenced schemas. Lint retains Programs, admissions and the associated screen requirements across calls.
Parse each catalog and rule text once. Group two or more independent rules of a catalog even when it has observers.
Merge LinkedLanguage.declares by name, checking shape compatibility, and lend the resulting
ryo_plan::DeclaredShape values to LowerRequest.declared. Retain each original ordinal through parse and regrouping.
Keep each observer's context separate and refer to producer outputs by original ordinal within the same lowering.
Lint diagnoses missing producer names before ordinal translation. Pass the full pack slice as LowerRequest.packs in one
Lower::lower call. A lowerable typed fault runs. Lint asks for full validation only to explain an existing lowering
refusal.
Preserve the origin of a SyntaxError. Keep the full PlanError::Admission in RuleRefusal::Plan, including origin, span,
step and fault.
Prepare the split graph of each accepted rule in the load dictionary. Use an ordinary WorkerRule with no given bases
and BindingNumber(Count::from(0usize)). Both Err and Ok with a refused node refuse that rule at load, including a
project-only rule. Keep the remaining plans, their PlanEmit, cuts, hosted declaration indices and refusals.
During single-rule preparation, scan PlannedRule.steps in order. For each OperatorCall::Base look up its name in
Plan.relations and map its step through StepNodes::node for the own-plan binding. Retain every occurrence, including
repeated names. load::service::bases(rule) lends these ProgramBase records so project can select relations by name and
seed every matching node in load::service::plan(rule). A rule with no base steps lends an empty slice.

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
negative relation sets for the ordinary cut and eligible file slice. load::service::coverage lends these to both runners.

Execute's share calls Bind once per compatible load and language before spreading jobs. BindRequest.bindings contains
one WorkerRule per actual binding in call order, including its load ordinal, binding number, given aliases and active
BindingSlice. Execute assigns one alias to each actual host table or layout part and keeps the address-to-table array.
Supplier index and provider-local table number distinguish actual host tables with equal declarations. A supplied base
uses PlanInput::Supplied(address).
bind::service::input describes ordinary unaliased inputs. Bind scans only the selected file steps and skips hosted
overrides before testing named declarations or project availability. An unlaid project base in the closed half succeeds.
Consult the injected Catalog::scope_of, fact_form and tree_reading for ordinary bases, including Unclaimed.
Refuse a reached unlaid project base. Apply the selected language supply to ordinary file inputs.
Record RenderSyntax or FitsRendered at assembly and include TreeNeed::Render even without a native base or clause.
Call prepare_screens(programs, requirements, bound, admitted, target, symbols). For each admitted
ordinal it visits bound.bindings(ordinal) in call order, excluding refused bindings. Execute unions clause-derived
Fields/Words with the binding's base and render needs before projection. Crossing origin and input position are static;
screen evaluates demand for the file.
Screen reads bind::service::cut(binding): ordinary uses its load cut; layout uses FileLocal and starts at emit.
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

```gherkin
Feature: Share a load with distinct request bindings

  Scenario: An ordinal has different host rows in two requests
    Given two WorkerRules for the same ordinal with distinct supplied addresses
    When Bind::bind returns BoundPrograms for the two bindings
    Then bindings(ordinal) lists both binding numbers in request order
    And emit(binding).node identifies each binding's output in the returned plan

  Scenario: A project-only rule fails preparation
    Given an accepted lowering whose single prepared graph contains a refused node
    When load admits the group
    Then only that rule is refused before the closed runner starts
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| row 1: each catalog group lowered in one call; the cut once (start-up 341.3 -> 317.9 ms) | `load/service.rs` | `Load::load` takes every pack; `load::service::cut(rule)`, never per source or file |
| row 8: one lowering per catalog group of two or more rules, as `prepare_many` (888 -> 586 M instructions) | `load/service.rs` | `LoadRequest.packs`, one `Lower::lower` |
| row 25: in process, no encoded plan (django 166.1 -> 77.6 ms) | `load/service.rs`, `bind/service.rs` | `Load::load` and `Bind::bind` call `Lower::logical` and `Prepare::prepare` in process |
| row 32: filters compiled once and kept, not per file (cold-list django 2.144 -> 0.961 s, then 0.419 -> 0.137 s on another base: not one chain) | operators (the node's bound record) | The owner prepares static file tests and literal patterns. Each worker binds regex selects on first ask and reuses them across files (upgrades.md §4). |
| row 41: per-node data flat (django 26.49 -> 18.14 CPU-s) | operators | graph built in `Bind::bind`; private records at worker first ask, shared records at owner preparation |

| Upgrade | Gate on the built engine (upgrades.md sections 2–4; gate-outcome.md section 8.4) |
|---|---|
| 2 | Fastapi one-worker lowering/admission 1,470,823,231 → 544,088,380 Ir; SharedSteps::append 282,041 → 0; zero-file expansion::lets 594,731 → 272,001. Record residual split cost. Python startup and CPU1 beat NF. |
| 3 | Fastapi zero-file 2,934,340,297 → 700,471,502 Ir on matched pack; remove RUF100 observer re-lowering (64 ms) and empty epoch (19 ms). Compare c63 startup_wall at fastapi 71.9 ms and dagster 74.1 ms; record residual typing against 103 ms separately. Hold TypeScript and Rust startup. |
| 4 | Fastapi ten-worker owner preparation 1.637 → 0.351 CPU-s, 412 requirement_bindings at each worker count. Equal requirement_programs at one and ten on all eight workloads. Six-vs-one median Ir difference within matched shard-specific self NF, ordinary G1 independently. |
| 4 whole fork | Pool-py pre-join driver, c63 pack: wall10 fastapi 0.276, Django 0.842, pandas 1.090, dagster 1.668 s. Wall10, CPU10, heap10 beat NF on these four; hold TypeScript/Rust. Attribute only shared preparation to §4. Keep the Tastemaker 7.3% join gain. Record any missed target as OWED. |

Keep the Tastemaker check's 7.3% join gain and inter-call reuse. Section 11 records the unmeasured parts.

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| G1 instructions in `ryo_programs` (fastapi, dagster, hono, ripgrep, root) | measured beside the new tree | +0.2% or less where the crate is at least 1% of the total |
| G1 program total | measured beside the new tree | +0.2% or less |
| G3 allocator calls | measured beside the new tree | +0.5% or less |
| start-up, ten-worker wall, one-edit and peak cells | gate-outcome.md | no worse than build 139 beyond each cell's noise floor |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `LoadService::<E>::new` | `E::Parse: ryo_ryoql::Parse`, `E::Lower: ryo_plan::Lower`, `E::Prepare: ryo_operators::Prepare + Send + Sync`, `E::Terms: ryo_relations::Terms + Send + Sync`, `E::Instruments: Instruments` | edges/sdk and edges/cli; handed to inbound/lint |
| `BindService::<E>::new` | `E::Lower: ryo_plan::Lower`, `E::Prepare: ryo_operators::Prepare + Send`, `E::Catalog: Catalog + Send + Sync`, `E::Instruments: Instruments` | the same edges; handed to application/execute (`ScanEnv::Bind`, called during owner preparation before spread) |

Load calls the edge-supplied Terms::declared_terms to seed ordinary terms.

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a parser, a lowering or a prepare of its own (build 139 built `winnow()` and called `lowered` in place) | `E::Parse`, `E::Lower`, `E::Prepare` |
| a reader plan built in place | the merge is the injected `Lower::logical` |
| a plan cache across calls; a store, scheduler or cache | lint may keep `Programs` for an equal next call |
| a dictionary kept past one `bind` call | `&mut impl Intern`, lent per call |
| a clock, a global, static, `OnceLock`, `Mutex` or singleton | the kit through `new` |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| none in the moved ranges (no environment read, no feature) | not needed |
| `Program.requirements`, a `Mutex` filled lazily | application/screen's requirement cache, once per rule and language (ledger L47) |
| `Program.unknown_kind`, a `OnceLock` filled lazily | the kind check inside plan's `lower`, once per load |
| Cargo features | none; each service owns its private tests |

| Measuring point | Where | Rows in / out |
|---|---|---|
| `programs.load` (`Load`) | `Load::load` | yes: rule sources / accepted rules |
| `programs.load.parse` (`LoadParse`) | around the injected `Parse`; ryoql's points nest inside | yes: rule texts |
| `programs.load.lower` (`LoadLower`) | around the injected `Lower`; plan's points nest inside | yes: packs / planned rules |
| `programs.load.assemble` (`LoadAssemble`) | assembling `Programs` | yes: planned rules / accepted rules |
| `programs.bind` (`Bind`) | `Bind::bind` | yes: bindings needed / nodes in the shared program |
| `programs.bind.rule` (`BindRule`) | one rule bound against the selected language and owner dictionary | no |

Measure the vocabulary seed walk inside LoadAssemble. Emit one Instruments::outcome per emitting rule there
and one per attempted binding at BindRule after mapping partial faults. Use typed OutcomeName constants
instrumentation::outcome_literal(b"accepted") and instrumentation::outcome_literal(b"refused"). Counts of rows keep their stated units.

Places with deliberately no point: a literal alternative interned while binding (per token). Build 139 recorded each
rule's text in a step ledger at load; the ledger is dropped and no point replaces it. No point is crossed per step, so
there is no landing-gate line; the crate owns profile measure P38 (per-rule compile and case times).

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Admission unit | One lint envelope for missing admissions; domain load once per compatible group in order. Retain per-rule/referenced-schema admissions across calls. | Accepted | D4; upgrades.md section 3, M3.52 |
| 2 | When to bind | Owner binds all selected bindings once per compatible load and language before workers start; share the frozen result. | Accepted | D7: "i thought we were aligning on moving the speed upgrades in right off the bat"; upgrades.md section 4 |
| 3 | Lowering and merge | Prepare split rules at load; merge once per compatible load and language, shared for file-local evaluation. | Accepted | D7, upgrades.md sections 2 and 4 |
| 4 | Observation producers | Parse and lower each source once; read producer outputs by load ordinal in the same lowering. | Accepted | D7, upgrades.md section 2 |
| 5 | Language facts | The link composer builds LinkedLanguage from linked names, vocabulary, supplies and declared shapes; bind uses the actual language. | Accepted | Domain consumes data from its caller. |
| 6 | Host identity | Qualify the ordinal by load. Reuse admissions by rule and referenced schema; distinguish actual host tables and selected layout at bind. | Made | Reading of batch.rs:252–305 and shared.rs:17–51. |
| 7 | One plan across module catalogs | Keep the per-catalog lowering and split plans. The merged graph can reuse equal remapped steps. A single lowering graph across catalogs remains open. | Settled | as build 139 does |
| 8 | Main's execution seam words and `PublicationUseCase` | Superseded, not carried: `Load` and the run dictionary do their jobs; the seam's words and its two Tastemaker lines stay behind | Accepted | the run-wide dictionary leaves nothing to make portable |
| 9 | Entity spelling tests | Restate both hash-7 cases at the outbound language names service using logged places in an arena. | Accepted | Preserve entity identity coverage at its owner (M1.76). |
| 10 | Dictionary loan | Bind passes the owner dictionary to Prepare in the logical callback. No borrower retains or transfers the loan. | Accepted | Structure; PATTERN.md REQ-PAT-9 and R1. |
| 11 | Refusal precedence | Keep parse, lowering, admission, own-plan and binding failures on their inputs. Map partial faults by dense attempted-binding order; global faults reach all attempts. | Made | Reading of check_session.rs:983–990; production merge substitutes aliases and remaps validated ordinals. |
| 12 | Cross-file plan | Prepare each rule’s split plan at load. Err or Ok-with-refused prevents both file and closed execution of that rule. | Made | Reading of lower.rs:244 and batch.rs:782–783; M1.50. |
| 13 | Admission and coverage | Load computes flags and both eligible coverage descriptions from plan shapes, ordinary step scopes, eligible slice steps and referenced host declarations. | Made | Structure; batch.rs:149–213 and completeness.rs:16–62. |
| 14 | Word identities | Intern ordinary empty, links and terms from Terms; reserve only absent and publish absent_word. Execute reserves language unknowns and interns kind words. | Made | Reading of reader.rs:29–48 and check_session.rs:885–893. |
| 15 | Preparation and first ask | Share section 4 records on the owner. Remaining records are private to a worker, bound on first ask and kept across files. | Made | D1: "1. im not folowing". The code’s way for private records; D7 accepts the section 4 shared subset. |
| 16 | Test isolation | Keep tests and mocks private. Probe only the programs interface. | Accepted | D8, “Every single crate needs to be self-contained.” |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| Remove per-rule split; equal nodes across catalogs | plan, programs | No agreed session-driver replacement; record remaining append calls. |
| Per-rule typing and non-Python start-up | plan, programs, lint | Measure remaining typing against 103 ms. TypeScript and Rust start-up are unsplit by cause. |
| Shared-set coverage | execute, programs | TypeScript and Rust ten-worker gains and cross-file sharing beyond the prototype are unmeasured. Hold the non-Python cells. |
| Layered dictionary and shared constants | symbols, operators | Outside section 4's measured set; workers copy the seed and keep constant tables private. |

## QA checklist

- [ ] Which caller needs each public operation? [Domain ownership](../../../../../../.agents/skills/ryo-domain-ownership/SKILL.md)
- [ ] Does the service get its dependencies when it’s built? [Dependency injection](../../PATTERN.md#67-injection)
- [ ] Can the caller tell a valid empty result from missing input? [Required inputs](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Do the files match the layout in the spec? [Domain roles](../../PATTERN.md#closed-domain-package-inventory) · [Tastemaker rules](../../tm-entries.md#58-domain-and-injection)
- [ ] Can I replay a real fixture with just this package? [Replay contract](../../profiling.md#replaycase-and-the-shared-runner)
- [ ] Did the performance checks meet their budgets? [Performance targets](../../BUILD.md#2-success-criteria)
- [ ] Did this package and its callers pass their checks? [Package checks](../../BUILD.md#22-landing-a-crate-pr) · [Asymptote](https://github.com/idiomatic-sh/idiomatic/blob/f865102d12333b5dae9835bf41ad51942f064624/.agents/skills/asymptote/SKILL.md)
- [ ] What test would catch the last accepted review finding? [Review evidence](qa.md)

[How to record this review](../../REVIEW-CHECKLIST.md#accepted-feedback-review).
