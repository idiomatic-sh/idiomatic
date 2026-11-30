# domain/programs: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.12 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.11 | the crate's build | open |

## 1. Purpose

`domain/programs` (package `idiomatic-sh-ryo-programs`, library `ryo_programs`) owns a request's rules made ready to run,
from their text to each worker's bound plan. `Load::load` takes a lint call's rules as text and lowers them once per call,
as build 139 admits them, answering `LoadedRules`: the accepted rules as one fixed `Programs` and each refused rule with
its typed reason. `Bind::bind` then binds, once per worker and language, the rules that worker needs and merges them into
the worker's own plan (`BoundPrograms`), as build 139's visit does before its first file. It is its own crate because
that work has no crate today: it is spread over five places in the executor and the SDK (about 1,020 lines and 42 public
items: `lower.rs`, the per-rule `Program`, the session schedule and the per-worker `bind` in `check_session.rs`, the
admission in `replay/batch.rs`, `query.rs`, `shared.rs`, `kinds.rs`). The crate moves build 139's mechanisms (M8 to M11,
M48) behind two interfaces; binding once for every worker is a later perf step that needs no caller change.

## 2. Scope

| In | Out |
|---|---|
| one load per lint call: parse each catalog once, form packs as build 139 groups them, one `Lower::lower`, assemble `Programs` | parsing RyoQL (domain/ryoql) |
| typed per-rule refusals (`RuleRefusal`), today's sentences byte for byte | lowering, the file and cross-file cut, the merge (`Lower::logical`) (domain/plan) |
| binding a worker's rules for one language, merging them through plan's `logical` and preparing them through operators' `prepare` | binding steps to kernels, the prepared program (domain/operators) |
| the worker's crossing words interned into the dictionary lent to `bind` | the dictionary itself (domain/symbols; execute owns the worker's) |
| `LinkedLanguage` and `Supply`: a language's load facts as data | knowing any language; each language crate fills `LinkedLanguage` (outbound/language) |
| `ProgramsPoint` and its measuring points | which rules run on a file (application/screen); running them (application/execute) |
| | deduplicating a call's rules and a repeated rule id (inbound/lint) |

## 3. Definitions

| Term | Meaning |
|---|---|
| load | `Load::load`: one call per lint call that lowers every rule of the call and keeps the result as `Programs`. |
| pack | the rules lowered together: a catalog's rules with no observation when two or more share it; every other rule alone. |
| observing rule | a rule that reads another rule's output; its pack also holds each producer, its text parsed again (M11). |
| bind | `Bind::bind`: once per worker and language, at execute's `open`, bind the worker's rules and merge them into one prepared plan. |
| `Programs` | the load's value: each rule's own lowered plan, its cut, its emit, and the frozen words; `Send + Sync`, a clone shares it. |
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
| table, symbols, relations, operators, ryoql, plan, measure | none | inbound/lint (`load`, once per call); application/execute (`bind`, at each worker's `open`) | request (load); worker and language (bind) |

No outbound crate is imported: languages enter as `LinkedLanguage` data, which each language crate fills (outbound imports
domain). Programs is last in the domain order and nothing below names it.

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
// ryo_programs::load::interface (src/load/interface.rs): once per lint call, never per file
pub trait Load: Send + Sync {
    /// Lower every rule; a rule that cannot be lowered is listed in `refused`, never an error.
    fn load(&self, request: LoadRequest<'_>) -> LoadedRules;
}
// ryo_programs::bind::interface (src/bind/interface.rs): once per worker and language, at execute's `open`
pub trait Bind: Send + Sync {
    /// Bind the rules the worker needs and merge them into the worker's own prepared plan.
    fn bind(&self, programs: &Programs, request: BindRequest<'_>, words: &mut impl ryo_symbols::Intern) -> BoundPrograms;
}
```

The dictionary is lent to `bind` as `&mut impl Intern` within the one call and never kept, as operators' `prepare` takes
it: `bind` is domain and cannot name execute's scratch, which owns the dictionary (PATTERN.md section 7; decision 10).

### 5.2 Ports (what the crate needs or implements)

```rust
// No port: the crate needs none. Its collaborators are other crates' interfaces, injected:
// ryo_ryoql::Parse, ryo_plan::Lower (through LoadEnv); ryo_plan::Lower, ryo_operators::Prepare (through BindEnv).
```

### 5.3 Factories (how an edge builds it)

```rust
pub trait LoadEnv: Send + Sync {
    type Parse: ryo_ryoql::Parse;
    type Lower: ryo_plan::Lower;
    type Instruments: ryo_measure::instruments::interface::Instruments;
}
impl<E: LoadEnv> LoadService<E> { pub fn new(parse: E::Parse, lower: E::Lower, instruments: E::Instruments) -> Self; }
impl<E: LoadEnv> Load for LoadService<E> {}

pub trait BindEnv: Send + Sync {
    type Lower: ryo_plan::Lower;
    type Prepare: ryo_operators::Prepare + Send;
    type Instruments: ryo_measure::instruments::interface::Instruments;
}
impl<E: BindEnv> BindService<E> { pub fn new(lower: E::Lower, prepare: E::Prepare, instruments: E::Instruments) -> Self; }
impl<E: BindEnv> Bind for BindService<E> {}
```

### 5.4 Key types

```rust
// src/load/types.rs: what goes in
pub struct LoadRequest<'a> { pub packs: &'a [PackSource<'a>], pub hosted: &'a [HostedRelation],
                             pub languages: &'a [LinkedLanguage] }
pub struct PackSource<'a> { pub modules: &'a QueryModuleCatalog, pub rules: &'a [RuleSource<'a>] }
pub struct RuleSource<'a> { pub rule: &'a RuleId, pub role: RuleRole, pub text: &'a RuleText,
                            pub parameters: &'a [Parameter], pub observes: &'a [ContextObservation] }
pub struct Parameter { pub name: ParameterName, pub value: PlanConstant }
pub struct LinkedLanguage { pub vocabulary: KindVocabulary, pub supplies: Vec<RelationSupply>,
                            pub declares: Vec<DeclaredRelation> }
pub struct RelationSupply { pub relation: Relation, pub supply: Supply }
pub enum Supply { Embedded, Filled, Tree, Unavailable }
pub struct DeclaredRelation { pub name: RelationName, pub shape: Shape }

// what a load answers
pub struct LoadedRules { pub programs: Programs, pub refused: Vec<RefusedRule> }
pub struct RefusedRule { pub rule: RuleOrdinal, pub refusal: RuleRefusal }
pub enum RuleRefusal {                       // Error, Debug, Display (today's sentences)
    Plan(PlanError), Operator(OperatorFault), UnknownRelation { name: RelationName },
    ProjectFacts { name: RelationName },     // "{name} needs closed project facts"
    NoEngineSchema,                          // "no engine schema"
    Module(UnreadFragment),                  // "module {id}: {error}", each rule of an unreadable catalog
}
pub struct Programs { /* private; built only by load; Clone shares, Debug */ }
impl Programs {
    pub fn cut(&self, rule: RuleOrdinal) -> &RuleCut;      // file-local, project-only, or what crosses
    pub fn emit(&self, rule: RuleOrdinal) -> &PlanEmit;    // the rule's findings step in its own plan
    pub fn symbols(&self) -> &FrozenDictionary;            // the words each worker's dictionary starts with
}

// src/bind/types.rs: one worker, one language
pub struct BindRequest<'a> { pub language: BindLanguage<'a>, pub rules: &'a [RuleOrdinal] }
pub enum BindLanguage<'a> { Claimed(&'a LinkedLanguage), Unclaimed }
pub struct BoundPrograms { /* private; built only by bind; Debug */ }
impl BoundPrograms {                                       // each read a borrowed index, no allocation
    pub fn plan(&self) -> &PreparedProgram;
    pub fn emit(&self, rule: RuleOrdinal) -> &BoundEmit;
    pub fn reads(&self, rule: RuleOrdinal) -> Result<&RuleReads, &RuleRefusal>;
    pub fn input(&self, input: RelationInput) -> InputSource;
    pub fn crossings(&self, rule: RuleOrdinal) -> &[BoundCrossing];
}
pub struct RuleReads { pub filled: Box<[FilledRead]>, pub declared: Box<[RelationName]>,
                       pub tree: Box<[TreeNeed]>, pub hosted: Box<[HostedNumber]> }
pub struct FilledRead { pub relation: Relation, pub demand: Demand }
pub enum TreeNeed { Fields, Render, Words }
pub enum InputSource { Filled(Relation), Named(RelationName), Project(RelationName), Hosted(HostedNumber), Absent }
pub struct BoundEmit { pub node: PlanNodeId, pub subject: ColumnNumber, pub key: Box<[ColumnNumber]> }
pub struct BoundCrossing { pub output: CrossingOutput, pub keys: Box<[BoundKey]> }
pub struct BoundKey { pub column: ColumnNumber, pub word: TextId }
pub struct CrossingOutput(pub u32);
pub enum ProgramsPoint { Load, LoadParse, LoadLower, LoadAssemble, Bind, BindRule }   // From<ProgramsPoint> for PointName
```

Types named from other crates: plan's `Lower`, `RuleCut`, `RuleId`, `RuleRole`, `ContextObservation`, `PlanError`,
`PlanEmit`; operators' `Prepare`, `PreparedProgram`, `RuleOrdinal`, `PlanNodeId`, `Demand`, `PlanConstant`,
`ParameterName`, `OperatorFault`, `RelationInput`, `HostedNumber`; ryoql's `Parse`, `QueryModuleCatalog`, `RuleText`,
`UnreadFragment`; relations' `Relation`, `RelationName`, `HostedRelation`, `KindVocabulary`; table's `Shape`,
`ColumnNumber`; symbols' `FrozenDictionary`, `Intern`, `TextId`. `Programs: Send + Sync` is held by a compile-time
assertion (the listing generator does not list auto traits).

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-PROGRAMS-1 | `load` MUST run once per call as build 139 admits: each catalog parsed once, a catalog's rules lowered together when two or more share it and none observes, every other rule alone, and an observing rule lowered with its producers' texts parsed again. | tests `compiles_each_pattern_once`, `each_module_is_parsed_once_per_session`, `observing_rule_parses_its_producers_again`, `one_lowering_per_catalog_group` |
| REQ-PROGRAMS-2 | `load` and `bind` MUST NOT fail as a whole: each failure MUST be one rule's, in `refused` or from `BoundPrograms::reads`, with today's refusal sentences byte for byte. | tests `one_bad_rule_refuses_only_itself`, `binding_refusals_keep_their_sentences`, `blank_rule_is_refused_before_any_compile` |
| REQ-PROGRAMS-3 | `Programs` MUST be `Send + Sync`, a clone MUST share it and nothing in it MUST change after `load`; each worker MUST bind its rules once per language, at `open`, into its own plan and dictionary; nothing MUST be bound per file. | tests `programs_is_send_sync_and_shares`, `nothing_changes_after_load`, `two_binds_give_equal_reads`, `bound_plan_shares_equal_steps`, `crossings_equal_tip`, the two compile_fail doctests |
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

Feature: bind a worker's rules

  Scenario: a worker opens over one language's files
    Given a Programs from load and a worker whose files one language claims
    When bind is called with BindLanguage::Claimed and the worker's rules
    Then each rule's reads, inputs and crossings are bound for that language
    And the rules' plans are merged through Lower::logical, equal steps one node
    And the merged program is prepared through Prepare::prepare with the lent dictionary

  Scenario: files no language claims
    Given a worker with files no language claims
    When bind is called with BindLanguage::Unclaimed
    Then the rules are bound as build 139 binds them with no parser

  Scenario: a project-scope relation
    Given a rule reading a project-scope relation
    When bind is called
    Then reads answers RuleRefusal::ProjectFacts with the text "{name} needs closed project facts"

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
| row 25: in process, no encoded plan (django 166.1 -> 77.6 ms) | `bind/service.rs` | `Bind::bind` calls `Lower::logical` and `Prepare::prepare` in process, per worker |
| row 32: filters compiled at plan load (2.144 -> 0.137 s) | `bind/service.rs` (operators' prepare) | `Bind::bind`, once per node of the worker's merged plan |
| row 41: per-node data flat at plan load (django 26.49 -> 18.14) | `bind/service.rs` | `PreparedProgram` built complete in `Bind::bind` |

Row 49 (requirements once per load and language) is screen's; `Programs` is fixed after load. Row 13 (the frozen set,
ten cores fastapi 3.619 -> 1.380 CPU-s) is parked and not carried: a second `Bind` that binds once replaces this one
later. Rows 46 and 48 are lost (the load contract is restored; no plan cache, decision 1).

| Mechanism it must not change | Why |
|---|---|
| M8: bind per worker and language, at execute's `open`, through `Bind::bind` | build 139's visit binds so; binding once is a later perf iteration |
| M9: lowered per catalog group, split per query, merged only by `Lower::logical` inside `Bind::bind` | rows 8 and 20 rest on it |
| M10: language facts asked at `open` and handed to `Bind::bind`; at load only kinds and declarations are read | as build 139's visit asks them |
| M11: producers carried with their text, parsed again | build 139's behaviour (64 ms of start-up, a later perf iteration) |
| M48: `load` moves `Admission::prepare` as it is and admits again what lint re-shaped, the empty epoch included | the start-up cells are held at build 139 |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| G1 instructions in `ryo_programs` (fastapi, dagster, hono, ripgrep, root) | measured beside the new tree | +0.2% or less where the crate is at least 1% of the total |
| G1 program total | measured beside the new tree | +0.2% or less |
| G3 allocator calls | measured beside the new tree | +0.5% or less |
| start-up, ten-worker wall, one-edit and peak cells | gate-outcome.md | no worse than build 139 beyond each cell's noise floor |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `LoadService::<E>::new` | `E::Parse: ryo_ryoql::Parse`, `E::Lower: ryo_plan::Lower`, `E::Instruments: Instruments` | edges/sdk and edges/cli; handed to inbound/lint |
| `BindService::<E>::new` | `E::Lower: ryo_plan::Lower`, `E::Prepare: ryo_operators::Prepare + Send`, `E::Instruments: Instruments` | the same edges; handed to application/execute (`ScanEnv::Bind`, called at `open`) |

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
| `Program.requirements`, a `Mutex` filled lazily | application/screen's frozen screens |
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
| 2 | Bind per language at load, or per worker per visit | Bound per worker and language at execute's `open`, as build 139's visit does (M8); this crate owns the binding code; binding once at load is a later perf iteration | Settled | move build 139's mechanisms behind the contract, never redesigned |
| 3 | One merged plan for the load, or a plan per rule | Plans split per query at load and merged per worker at `open` through `Lower::logical` (M9); one merged plan is a later perf iteration | Settled | as build 139 does |
| 4 | An observing rule names its producers by id, without their text | The producers are carried with their text and parsed again (M11); naming them by id is a later perf iteration | Settled | as build 139 does |
| 5 | Who owns the facts a load needs about a language | programs owns them as data (`LinkedLanguage`, `Supply`); the language crate answers them once, when linked; they are asked at execute's `open` with the binding (M10) | Accepted | a language is never described twice; programs, being domain, cannot import the language contract |
| 6 | Requests in one call that declare host relations differently | `hosted` is the union of the call's declarations by name; a separate load per distinct declaration set when one name has two shapes; both paths are built | Made | `HostedNumber` must mean one declaration for every rule of a load |
| 7 | One plan across module catalogs | Lowered per module catalog, as build 139's `Schedule::prepare_many` does (M9); equal steps across catalogs as one node is a later perf iteration | Settled | as build 139 does |
| 8 | Main's execution seam words and `PublicationUseCase` | Superseded, not carried: `Load` and the run dictionary do their jobs; the seam's words and its two Tastemaker lines stay behind | Accepted | the run-wide dictionary leaves nothing to make portable |
| 9 | Tests left behind on no-caller evidence | Restated over this crate's load and over the fill contract; a row whose behaviour no longer exists is reported by the builder, not deleted | Accepted | a test is never dropped on dead-code evidence |
| 10 | The worker's dictionary as `bind`'s argument | `bind` takes `&mut impl Intern`, lent within the one call and never kept; PATTERN.md section 7 says so | Accepted | the other way splits the binding code over two crates, which M8 rules out |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| `LanguageConnection::linked() -> &ryo_programs::LinkedLanguage` | outbound/language | decision 5 needs the language crate to answer its load facts as this value |
| `RelationName`, `HostedRelation`, `KindVocabulary` on relations' listing | domain/relations | named here, defined there |
| whether one call's requests declare different host schemas for one rule | inbound/lint | if they do, lint loads once per distinct schema set (decision 6) |
| the nominal-type rule against tuples, `Vec` in `LinkedLanguage` and `Result<&_, &_>` in `reads` | integrator | no `tm check` on a skeleton yet |
| ranges of build 139's code without tests | domain/programs | counted by range, not by file; the 42-item count depends on where the line is drawn |
