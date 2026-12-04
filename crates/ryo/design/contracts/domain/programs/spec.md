# domain/programs: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.12 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.11 | the crate's build | open |

## 1. Purpose

`domain/programs` (package `idiomatic-sh-ryo-programs`, library `ryo_programs`) owns a request's rules made ready to
run, from their text to each worker's bound plan. `Load::load` takes a lint call's rules as text and lowers them once
per call, as build 139 admits them, answering `LoadedRules`: the accepted rules as one fixed `Programs` (each rule's own
plan, prepared once at load, which the cross-file run runs; its cut, emit and admission flags; the frozen seed words)
and each refused rule with its typed reason. `Bind::bind` then binds, once per worker and language at the worker's first
file of that language, the rules that worker needs and merges them into the worker's own plan (`BoundPrograms`), as
build 139's visit does before its first file. It is its own crate because that work has no crate today: it is spread
over five places in the executor and the SDK (about 1,020 lines and 42 public items: `lower.rs`, the per-rule `Program`,
the session schedule and the per-worker `bind` in `check_session.rs`, the admission in `replay/batch.rs`, `query.rs`,
`shared.rs`, `kinds.rs`). The crate moves build 139's mechanisms (M8 to M11, M48) behind two interfaces; binding once
for every worker (the frozen set, levers.md L7) is a gain the lift brings in through this seam before it merges
(BUILD.md, owner decision D7), with no caller change.

## 2. Scope

| In | Out |
|---|---|
| one load per lint call: parse each catalog once, form packs as build 139 groups them, one `Lower::lower`, prepare each rule's own plan, compute its admission flags, assemble `Programs` | parsing RyoQL (domain/ryoql) |
| typed per-rule refusals (`RuleRefusal`), today's sentences byte for byte | lowering, the file and cross-file cut, the merge (`Lower::logical`) (domain/plan) |
| binding a worker's rules for one language, merging them through plan's `logical` and preparing them through operators' `prepare` | binding steps to kernels, the prepared program (domain/operators) |
| the worker's crossing words interned into the dictionary lent to `bind` | the dictionary itself (domain/symbols; execute owns the worker's) |
| `LinkedLanguage` and `Supply`: a language's load facts as data | knowing any language; the caller that links the languages fills `LinkedLanguage` from the language's answers (section 11) |
| the admission flags of each rule (`Admission`), read by lint | the per-request admission and its refusals (inbound/lint) |
| `ProgramsPoint` and its measuring points | which rules run on a file (application/screen); running them (application/execute) |
| | deduplicating a call's rules and a repeated rule id (inbound/lint) |

## 3. Definitions

| Term | Meaning |
|---|---|
| load | `Load::load`: one call per lint call that lowers every rule of the call and keeps the result as `Programs`. |
| pack | the rules lowered together: a catalog's rules with no observation when two or more share it; every other rule alone. |
| observing rule | a rule that reads another rule's output; its pack also holds each producer, its text parsed again (M11). |
| bind | `Bind::bind`: once per worker and language, at the worker's first file of that language, bind the worker's rules and merge them into one prepared plan. |
| `Programs` | the load's value: each rule's own lowered and prepared plan, its cut, emit, host relations and admission flags, its load refusal, and the frozen words; `Send + Sync`, a clone shares it. |
| `BoundPrograms` | one worker's bound rules for one language: the merged prepared plan and each rule's reads, inputs, crossings and emit node. |
| `BindLanguage` | `Claimed(&LinkedLanguage)` for files a language claims, `Unclaimed` for files no language claims. |
| `LinkedLanguage` | a language's load facts as data: its kind vocabulary, what it supplies per relation, the relations it declares. |
| refusal | `RuleRefusal`: why one rule is refused; `load` and `bind` never fail as a whole. |
| the kit | the injected measuring adapter `I: ryo_measure::instruments::interface::Instruments`; `InstrumentsOff` in the product. |
| form B | PATTERN.md section 7: a service holding other crates' services takes one environment trait (`LoadEnv`, `BindEnv`). |
| build 139 | the perf branch tip, commit 2a207464c, the reference the gate compares against. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| table, symbols, relations, operators, ryoql, plan, measure | none | inbound/lint (`load`, once per call; `Programs::admission`, `hosted`, `emit`); application/execute (`bind`, at each worker's first file of a language); application/screen (`prepare_screens(&Programs, &BoundPrograms, ..)`); application/project (`Handover::new(&Programs)`, `CrossFileRun.programs`: `Programs::plan`, `cut`, `symbols`) | request (load); worker and language (bind) |

No outbound crate is imported: languages enter as `LinkedLanguage` data, which the caller that links the languages fills
(outbound imports domain). Programs is last in the domain order and nothing below names it.

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
// ryo_programs::load::interface (src/load/interface.rs)
/// Makes a call's rules ready to run, once per lint call, never per file.
pub trait Load: Send + Sync {
    /// Lowers every rule of the call as build 139 admits them.
    /// In: the packs, hosted relations and linked languages. Out: `LoadedRules`; never fails: a bad rule is in
    /// `refused`.
    fn load(&self, request: LoadRequest<'_>) -> LoadedRules;
}
// ryo_programs::bind::interface (src/bind/interface.rs)
/// Binds a worker's rules for one language, once per worker and language, at the worker's first file of it (M8).
pub trait Bind: Send + Sync {
    /// Binds the rules the worker needs and merges them into its own prepared plan, interning words into `words`.
    /// In: the load's `Programs`, the language and rules, the worker's dictionary. Out: `BoundPrograms`; never fails.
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

```rust
// No port: the crate needs none. Its collaborators are other crates' interfaces, injected:
// ryo_ryoql::Parse, ryo_plan::Lower, ryo_operators::Prepare (through LoadEnv); ryo_plan::Lower, ryo_operators::Prepare
// (through BindEnv).
```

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
    type Instruments: ryo_measure::instruments::interface::Instruments;
}
impl<E: LoadEnv> LoadService<E> {
    /// Builds the load service once, at an edge. In: the parser, the lowering, the prepare, the kit. Out: the service.
    pub fn new(parse: E::Parse, lower: E::Lower, prepare: E::Prepare, instruments: E::Instruments) -> Self;
}
impl<E: LoadEnv> Load for LoadService<E> {}

/// The environment `BindService` is built over (form B).
pub trait BindEnv: Send + Sync {
    /// Plan's lowering, whose `logical` merges the worker's rule plans.
    type Lower: ryo_plan::Lower;
    /// Operators' prepare, which prepares the merged program over the worker's words.
    type Prepare: ryo_operators::Prepare + Send;
    /// The measuring adapter; `InstrumentsOff` in the product and gate images.
    type Instruments: ryo_measure::instruments::interface::Instruments;
}
impl<E: BindEnv> BindService<E> {
    /// Builds the bind service once, at an edge; execute holds it. In: the lowering, the prepare, the kit. Out: the
    /// service.
    pub fn new(lower: E::Lower, prepare: E::Prepare, instruments: E::Instruments) -> Self;
}
impl<E: BindEnv> Bind for BindService<E> {}
```

### 5.4 Key types

```rust
// src/load/types.rs: what goes in
/// What one lint call hands `load`.
pub struct LoadRequest<'a> {
    /// The call's rules, by module catalog.
    pub packs: &'a [PackSource<'a>],
    /// The union of the call's host declarations by name.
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
    /// The observations it reads; their producers are lowered with it (M11).
    pub observes: &'a [ContextObservation],
}
/// One parameter value.
pub struct Parameter {
    /// The parameter's name (operators' one definition).
    pub name: ParameterName,
    /// Its value.
    pub value: PlanConstant,
}
/// A language's load facts as data, filled by the language crate once, when linked.
pub struct LinkedLanguage {
    /// Its kinds, read by the kind check.
    pub vocabulary: KindVocabulary,
    /// How it supplies each relation, read at bind.
    pub supplies: Vec<RelationSupply>,
    /// The relations it declares, with their shapes.
    pub declares: Vec<DeclaredRelation>,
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
/// A relation a language declares.
pub struct DeclaredRelation {
    /// The relation.
    pub name: RelationName,
    /// Its columns and kinds.
    pub shape: Shape,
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
/// refusal and a worker's `BoundPrograms` answers it from `reads`.
pub enum RuleRefusal {
    /// Plan refused it (lowering, kind, typed check, missing emit).
    Plan(PlanError),
    /// Operators' prepare faulted: on the rule's own plan at load, on one of its nodes at bind
    /// (`PreparedProgram::refused`), or on the whole binding (decision 11).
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
/// The load's value: each rule's own plan, cut, emit, host relations and admission flags, each load refusal, and the
/// frozen words. Built only by `load`; `Send + Sync`, a clone shares it; fields private. `cut`, `emit`, `plan`,
/// `hosted` and `admission` are asked only for an admitted rule; a refused rule's refusal is in `LoadedRules.refused`.
pub struct Programs { /* private */ }
impl Programs {
    /// Answers a rule's cut, read by project and lint. In: the rule. Out: file-local, project-only, or what crosses.
    pub fn cut(&self, rule: RuleOrdinal) -> &RuleCut;
    /// Answers a rule's findings step in its own plan. In: the rule. Out: its `PlanEmit`.
    pub fn emit(&self, rule: RuleOrdinal) -> &PlanEmit;
    /// Answers the words each worker's dictionary starts with: the empty word, the links, the absent word and
    /// relations' declared terms, and every word the rules' own plans interned. Out: the frozen dictionary.
    pub fn symbols(&self) -> &FrozenDictionary;
    /// Answers a rule's own plan, lowered alone and prepared once at load into the load dictionary before it is
    /// frozen into `symbols`, so its `TextId`s hold in every seeded worker dictionary; build 139's `Program.plan`
    /// (lower.rs:244), which the cross-file run runs (batch.rs:782-783). In: the rule. Out: its prepared plan.
    pub fn plan(&self, rule: RuleOrdinal) -> &PreparedProgram;
    /// Answers the host relations a rule's plan names (batch.rs:252-259); lint dedups requests by it. In: the rule.
    /// Out: their numbers.
    pub fn hosted(&self, rule: RuleOrdinal) -> &[HostedNumber];
    /// Answers a rule's admission flags, computed at load (batch.rs:205-213). In: the rule. Out: its `Admission`.
    pub fn admission(&self, rule: RuleOrdinal) -> &Admission;
}
/// A rule's admission flags, read by lint to choose closed or per-file work and to refuse (batch.rs:274-312).
pub struct Admission {
    /// Whether a host relation the rule reads has a `File` column (build 139's `numbered_host`).
    pub file_cells: HostFiles,
    /// Whether a host relation keyed by `File` is read in the visit, so its rows are settled at admission.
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
    /// A `File`-keyed host relation is read in the visit.
    Sliced,
    /// None is.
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

// src/bind/types.rs: one worker, one language
/// What a worker hands `bind`.
pub struct BindRequest<'a> {
    /// The language of the worker's files.
    pub language: BindLanguage<'a>,
    /// The rules the worker needs, in order.
    pub rules: &'a [RuleOrdinal],
}
/// The language a binding is for.
pub enum BindLanguage<'a> {
    /// Files a language claims: its declarations and supplies.
    Claimed(&'a LinkedLanguage),
    /// Files no language claims: build 139's binding with no parser.
    Unclaimed,
}
/// One worker's bound rules for one language. Built only by `bind`; fields private.
pub struct BoundPrograms { /* private */ }
impl BoundPrograms {
    /// Answers the worker's merged, prepared plan; a plan of no node when `Prepare::prepare` faulted (decision 11).
    /// Out: the `PreparedProgram`.
    pub fn plan(&self) -> &PreparedProgram;
    /// Answers the worker's node for one step of a rule's own plan (the `StepNodes` `Lower::logical` handed back).
    /// In: the rule and the step. Out: the node.
    pub fn node(&self, rule: RuleOrdinal, step: StepNumber) -> PlanNodeId;
    /// Answers a rule's emit node in that plan. In: the rule. Out: its `BoundEmit`.
    pub fn emit(&self, rule: RuleOrdinal) -> &BoundEmit;
    /// Answers what a rule reads in a file, or why it is refused: its load refusal, kept by `Programs`, or its bind
    /// refusal. In: the rule. Out: its reads or its refusal.
    pub fn reads(&self, rule: RuleOrdinal) -> Result<&RuleReads, &RuleRefusal>;
    /// Answers where one input's rows come from. In: the input. Out: its source.
    pub fn input(&self, input: RelationInput) -> InputSource;
    /// Answers what crosses for a rule, keys bound. In: the rule. Out: its crossings.
    pub fn crossings(&self, rule: RuleOrdinal) -> &[BoundCrossing];
}
/// What one rule reads in a file of this language.
pub struct RuleReads {
    /// The relations the language fills, with what is demanded of each.
    pub filled: Box<[FilledRead]>,
    /// The declared relations it reads by name.
    pub declared: Box<[RelationName]>,
    /// What it needs of the file's tree.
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
    /// A project-scope relation the rule's layout lays out (its `RuleSlice`), read per file from the layout.
    Project(RelationName),
    /// A hosted relation, by number: the worker fills it from the request's rows by that number.
    Hosted(HostedNumber),
    /// None: the input is absent for this language.
    Absent,
}
/// A rule's emit node in the worker's plan.
pub struct BoundEmit {
    /// The node.
    pub node: PlanNodeId,
    /// The subject column.
    pub subject: ColumnNumber,
    /// The key columns.
    pub key: Box<[ColumnNumber]>,
}
/// What crosses for a rule, keys bound to the worker's words (build 139's `Bound.filters`); the output's number is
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
    /// `programs.bind`: one worker and language.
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
relations' `TermsService` (a stateless unit service named where called, relations spec.md section 9). `Programs: Send +
Sync` is held by a compile-time assertion (the listing generator does not list auto traits).

The seed words are split as build 139 makes them per visit (reader.rs:31-46, check_session.rs:885-893): `load` interns
the empty word, the links, the absent word and relations' declared terms (`TermsService::declared_terms`) into its own
dictionary, prepares each rule's own plan into it, and freezes it as `Programs::symbols`; each language's unknown-name
words and kind words are reserved by execute at the worker's first file of that language. A producer copy in an
observing rule's pack is a `PackRule` with role `Observed` and the producer's `RuleId`; it has no ordinal of its own (it
is never reported or bound), and `ContextObservation.producers` keep the producer's ordinal in the load.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-PROGRAMS-1 | `load` MUST run once per call as build 139 admits: each catalog parsed once, a catalog's rules lowered together when two or more share it and none observes, every other rule alone, and an observing rule lowered with its producers' texts parsed again; each rule's own plan MUST be prepared once at load and its admission flags computed there. | tests `compiles_each_pattern_once`, `each_module_is_parsed_once_per_session`, `observing_rule_parses_its_producers_again`, `one_lowering_per_catalog_group`, `each_rule_keeps_its_load_time_plan`, `admission_flags_as_build_139` |
| REQ-PROGRAMS-2 | `load` and `bind` MUST NOT fail as a whole: each failure MUST be one rule's, in `refused` or from `BoundPrograms::reads`, with today's refusal sentences byte for byte. | tests `one_bad_rule_refuses_only_itself`, `binding_refusals_keep_their_sentences`, `blank_rule_is_refused_before_any_compile`, `a_failed_prepare_refuses_the_binding` |
| REQ-PROGRAMS-3 | `Programs` MUST be `Send + Sync`, a clone MUST share it and nothing in it MUST change after `load`; each worker MUST bind its rules once per language, at its first file of that language, into its own plan and dictionary; nothing MUST be bound per file. | tests `programs_is_send_sync_and_shares`, `nothing_changes_after_load`, `seed_words_are_the_declared_words`, `two_binds_give_equal_reads`, `bound_plan_shares_equal_steps`, `crossings_equal_tip`, the two compile_fail doctests |
| REQ-PROGRAMS-4 | The crate MUST own only the prepared rules: parsing is ryoql's, lowering and the cut are plan's, kernels are operators', which rules run on a file is screen's, running them is execute's. | the listing check: programs owns only the prepared set |

## 7. Behaviour

```gherkin
Feature: load a call's rules

  Scenario: rules sharing a catalog are lowered together
    Given two rules with no observation that share one module catalog
    When load is called
    Then the catalog is parsed once
    And Lower::lower is called once with one pack holding both rules
    And each rule has its own plan, read through Programs::emit and Programs::cut

  Scenario: an observing rule
    Given a rule that observes two producers in the same request
    When load is called
    Then its pack holds the two producers as Observed rules
    And each producer's text is parsed again

  Scenario: one bad rule refuses only itself
    Given three rules, one naming a kind no linked language has
    When load is called
    Then that rule is in LoadedRules.refused with RuleRefusal::Plan(PlanError::UnknownKind(..))
    And the other two rules are accepted

  Scenario: an unreadable module catalog
    Given a catalog whose module does not read
    When load is called
    Then each rule of that catalog is refused with RuleRefusal::Module and the text "module {id}: {error}"

  Scenario: a blank rule
    Given a rule whose text is missing
    When load is called
    Then the rule is refused before any parse

  Scenario: each rule keeps its own plan for the cross-file run
    Given two accepted rules
    When load is called
    Then Programs::plan answers each rule's own plan, prepared once into the load dictionary
    And every word that plan interned is in Programs::symbols
    And Programs::hosted answers the host relations each rule names

  Scenario: the admission flags
    Given a rule that reads a host relation keyed by File in the visit and reads filesystem.file
    When load is called
    Then Programs::admission answers HostSlicing::Sliced and InventoryNeed::Needed for it
    And HostFiles::Keyed, since that host relation has a File column

Feature: bind a worker's rules

  Scenario: a worker reaches its first file of one language
    Given a Programs from load and a worker whose files one language claims
    When bind is called with BindLanguage::Claimed and the worker's rules
    Then each rule's reads, inputs and crossings are bound for that language
    And each rule is handed to Lower::logical as a WorkerRule, one given alias per distinct host table and per layout part
    And the rules' plans are merged through Lower::logical, equal steps one node
    And the merged program is prepared through Prepare::prepare with the dictionary lent on within the call
    And each node's bound record is made later, at the node's first ask (operators)

  Scenario: files no language claims
    Given a worker with files no language claims
    When bind is called with BindLanguage::Unclaimed
    Then the rules are bound as build 139 binds them with no parser

  Scenario: a project-scope relation with no layout
    Given a rule reading a project-scope relation that its RuleSlice does not lay out
    When bind is called
    Then reads answers RuleRefusal::ProjectFacts with the text "{name} needs closed project facts"

  Scenario: a project-scope relation the rule's layout lays out
    Given a rule whose RuleSlice lays out a project-scope relation
    When bind is called
    Then input answers InputSource::Project with the relation's name and the rule is bound

  Scenario: a failed prepare
    Given operators' prepare faults on the worker's merged program
    When bind is called
    Then reads answers RuleRefusal::Operator with the fault for every rule of that binding
    And plan answers a prepared program of no node

  Scenario: two binds agree
    Given one Programs
    When bind is called twice with the same request
    Then every rule's reads are equal
    And Programs is unchanged
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| row 1: each catalog group lowered in one call; the cut once (start-up 341.3 -> 317.9 ms) | `load/service.rs` | `Load::load` takes every pack; `Programs::cut(rule)`, never per source or file |
| row 8: one lowering per catalog group of two or more rules, as `prepare_many` (888 -> 586 M instructions) | `load/service.rs` | `LoadRequest.packs`, one `Lower::lower` |
| row 25: in process, no encoded plan (django 166.1 -> 77.6 ms) | `load/service.rs`, `bind/service.rs` | `Load::load` and `Bind::bind` call `Lower::logical` and `Prepare::prepare` in process |
| row 32: filters compiled once and kept, not per file (cold-list django 2.144 -> 0.961 s, then 0.419 -> 0.137 s on another base: not one chain) | operators (the node's bound record) | `Bind::bind` builds the worker's graph; each node's filters are bound at its first ask and kept across the worker's files (operators, owner decision D1) |
| row 41: per-node data flat (django 26.49 -> 18.14 CPU-s) | operators | graph built in `Bind::bind`; bound records at first ask (operators, D1) |

Row 49 (the requirement cache once per rule and language) is screen's; `Programs` is fixed after load. Row 13 (the
frozen set, ten cores fastapi 3.619 -> 1.380 CPU-s) is not carried by the move; it is a gain of the lift (levers.md L7),
brought in through `Bind` before the merge (BUILD.md, owner decision D7). Rows 46 and 48 are lost (the load contract is
restored; no plan cache, decision 1).

| Mechanism it must not change | Why |
|---|---|
| M8: bind per worker and language, at the worker's first file of that language, through `Bind::bind` | build 139's visit binds so; binding once is the lift's gain L7 (D7) |
| M9: lowered per catalog group, split per query, each rule's own plan prepared at load; merged only by `Lower::logical` inside `Bind::bind` | rows 8 and 20 rest on it; the cross-file run runs the rule's own plan (batch.rs:782-783) |
| M10: language facts asked at the worker's first file of a language and handed to `Bind::bind`; at load only kinds and declarations are read | as build 139's visit asks them |
| M11: producers carried with their text, parsed again | build 139's behaviour (64 ms of start-up) |
| M48: plan computes the cut (batch.rs:149-204, `RuleCut`); `load` computes the admission flags (batch.rs:205-213, `Admission`); lint reads them per request through `Programs::admission` and admits again what it re-shaped, the empty epoch included | the start-up cells are held at build 139 |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| G1 instructions in `ryo_programs` (fastapi, dagster, hono, ripgrep, root) | measured beside the new tree | +0.2% or less where the crate is at least 1% of the total |
| G1 program total | measured beside the new tree | +0.2% or less |
| G3 allocator calls | measured beside the new tree | +0.5% or less |
| start-up, ten-worker wall, one-edit and peak cells | gate-outcome.md | no worse than build 139 beyond each cell's noise floor |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `LoadService::<E>::new` | `E::Parse: ryo_ryoql::Parse`, `E::Lower: ryo_plan::Lower`, `E::Prepare: ryo_operators::Prepare + Send + Sync`, `E::Instruments: Instruments` | edges/sdk and edges/cli; handed to inbound/lint |
| `BindService::<E>::new` | `E::Lower: ryo_plan::Lower`, `E::Prepare: ryo_operators::Prepare + Send`, `E::Instruments: Instruments` | the same edges; handed to application/execute (`ScanEnv::Bind`, called at a worker's first file of a language) |

`load` names relations' `TermsService` where it calls it (`declared_terms`): a stateless unit service a caller may name
and build where called (relations spec.md section 9, ledger L60); it is not a collaborator handed through `new`.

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
| no cargo feature at all (not even `fixtures`) | callers take the real services |

| Measuring point | Where | Rows in / out |
|---|---|---|
| `programs.load` (`Load`) | `Load::load` | yes: rule sources / accepted rules (refused rules are the difference) |
| `programs.load.parse` (`LoadParse`) | around the injected `Parse`; ryoql's points nest inside | yes: rule texts |
| `programs.load.lower` (`LoadLower`) | around the injected `Lower`; plan's points nest inside | yes: packs / planned rules |
| `programs.load.assemble` (`LoadAssemble`) | assembling `Programs` | yes: planned rules / accepted rules |
| `programs.bind` (`Bind`) | `Bind::bind` | yes: rules needed / nodes in the worker's program |
| `programs.bind.rule` (`BindRule`) | one rule bound against the worker's language and dictionary | no |

Places with deliberately no point: a literal alternative interned while binding (per token). Build 139 recorded each
rule's text in a step ledger at load; the ledger is dropped and no point replaces it. No point is crossed per step, so
there is no landing-gate line; the crate owns profile measure P38 (per-rule compile and case times).

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | One load per lint call, per request, or cached across calls | One load per call; `Programs` is `Clone`, so lint may keep it for an equal next call; no plan cache inside programs | Accepted | one admission per call over the union of its rules |
| 2 | Bind per language at load, or per worker per visit | Bound per worker and language at the worker's first file of that language, as build 139's visit does (M8); this crate owns the binding code; binding once for every worker is the lift's gain L7 (owner decision D7) | Settled | move build 139's mechanisms behind the contract, never redesigned |
| 3 | One merged plan for the load, or a plan per rule | Plans split per query at load and merged per worker at its first file of a language through `Lower::logical` (M9); one merged plan is a later perf iteration | Settled | as build 139 does |
| 4 | An observing rule names its producers by id, without their text | The producers are carried with their text and parsed again (M11); naming them by id is a later perf iteration | Settled | as build 139 does |
| 5 | Who owns the facts a load needs about a language | programs owns them as data (`LinkedLanguage`, `Supply`); the caller that links the languages fills them from the language's answers; they are asked at the worker's first file of the language with the binding (M10) | Accepted | a language is never described twice; programs, being domain, cannot import the language contract |
| 6 | Requests in one call that declare host relations differently | `hosted` is the union of the call's declarations by name; a separate load per distinct declaration set when one name has two shapes; both paths are built; lint makes the split and holds its test (`hosted_union_by_name`, ledger L43) | Made | `HostedNumber` must mean one declaration for every rule of a load; build 139 keys `Admission` by (rule, referenced host schema), batch.rs:265-273 |
| 7 | One plan across module catalogs | Lowered per module catalog, as build 139's `Schedule::prepare_many` does (M9); equal steps across catalogs as one node is a later perf iteration | Settled | as build 139 does |
| 8 | Main's execution seam words and `PublicationUseCase` | Superseded, not carried: `Load` and the run dictionary do their jobs; the seam's words and its two Tastemaker lines stay behind | Accepted | the run-wide dictionary leaves nothing to make portable |
| 9 | Tests left behind on no-caller evidence | Restated over this crate's load and over the fill contract; a row whose behaviour no longer exists is reported by the builder, not deleted | Accepted | a test is never dropped on dead-code evidence |
| 10 | The worker's dictionary as `bind`'s argument | `bind` takes `&mut impl Intern`, lent within the one call and never kept, and passes it down that call to operators' `Prepare::prepare`, as build 139's `bind` and `ReaderPlan::add` write into one `Run` (check_session.rs:979-981); PATTERN.md REQ-PAT-9 states the rule: a lent dictionary may pass down the call's own chain, no callee keeps it and none hands it to another thread | Accepted | the other way splits the binding code over two crates, which M8 rules out; the onward lend is the code's way (PM ruling R1 on PATTERN.md REQ-PAT-9) |
| 11 | What `bind` answers when operators' `Prepare::prepare` faults on the worker's merged program | every rule of that binding answers `RuleRefusal::Operator(fault)` from `reads`, and `plan()` answers a prepared program of no node; build 139 has no such fault (`merged.finish()` and `Exec::new` cannot fail, check_session.rs:989-990) and its bind refuses only at check_session.rs:621, :633, :643 | Made | a reading of the code (ledger L63): `bind` never fails as a whole (REQ-PROGRAMS-2) |
| 12 | Where the cross-file run gets each rule's plan | `Programs::plan(rule)`: each rule's own plan, lowered alone and prepared once at load into the load dictionary before it is frozen, and `Programs::hosted(rule)`, as build 139's `Program.plan` made at load (lower.rs:244) and run per rule by the cross-file phase (batch.rs:782-783) | Made | a reading of the code (ledger L24) |
| 13 | Who computes the admission flags lint reads | `load` computes `file_cells`, `sliced_host`, `file_inventory` and the layout decision per rule and lint reads them through `Programs::admission`; plan computes the cut (`RuleCut`) | Made | structure (ledger L63, M48): build 139's `Admission::prepare` (batch.rs:149-213) split between plan and programs, the same flags from the same inputs |
| 14 | Where the seed words come from | `load` interns the empty word, the links, the absent word and relations' declared terms into `Programs::symbols`; execute reserves each language's unknown-name and kind words at the worker's first file of that language | Made | a reading of the code (ledger L63): build 139 makes them per visit (reader.rs:31-46, check_session.rs:885-893) |
| 15 | When a node's bound record (bound tests, compiled patterns, interned literals, filters, join keys) is made | at the node's first ask, once per worker, kept in the worker's `FileBuffers` across files, as build 139's `Exec::sel`/`ksel_prep`/`prep`; `Bind::bind` builds only the graph through `Prepare::prepare` | Made | the code's way (owner decision D1: "1. im not folowing"; operators decision) |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| who fills `LinkedLanguage`: outbound/language lists `LanguagePort::linked() -> LinkedNames`, no call answers this value | outbound/language, inbound/lint | decision 5 needs the caller that links the languages to fill it from the language's answers |
| a rule laid out in one request and cut in another, in one worker | inbound/lint | build 139 binds the two as two bindings (batch.rs:285-305, :412-446); `BindRequest` names rules by ordinal, so lint keeps the two on different workers or the rule binds once |
| the order of the seed words | domain/programs | build 139 reserves the unknown-name words before the declared terms; with the split (decision 14) the declared terms come first; whether any answer is ordered by `TextId` is not checked |
| `RelationName`, `HostedRelation`, `KindVocabulary` on relations' listing | domain/relations | named here, defined there |
| whether one call's requests declare different host schemas for one rule | inbound/lint | if they do, lint loads once per distinct schema set (decision 6) |
| the nominal-type rule against tuples, `Vec` in `LinkedLanguage` and `Result<&_, &_>` in `reads` | integrator | no `tm check` on a skeleton yet |
| ranges of build 139's code without tests | domain/programs | counted by range, not by file; the 42-item count depends on where the line is drawn |
