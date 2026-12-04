# inbound/validate: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.24 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.22 | the crate's build | open |

## 1. Purpose

`inbound/validate` (package `idiomatic-sh-ryo-validate`, library `ryo_validate`) owns the verdict on one RyoQL query. It
takes one query and answers either a `ValidateReport` (the relations read, the operators used, the steps of the plan
that runs) or a `ValidateError` (why the query is not valid against Ryo's relations, the host's relations or the linked
languages' kinds). It is its own crate because two edges (the SDK's `query::validate` and the command line's `query
validate`) and the SDK's wording of a refused lint rule all need the same verdict, and because it holds no rule of its
own: it composes RyoQL's check and the plan's judgement, using the engine’s lowering. Validate always asks for the
full typed check.
Under D3 lint runs a rule that lowers, including a missing-column rule that validate refuses.

## 2. Scope

| In | Out |
|---|---|
| one call per query: ask the kinds, check, judge, map the answer | reading and checking RyoQL text (domain/ryoql) |
| mapping each refusal to its own `ValidateError` variant | lowering and judging the plan, the step count (domain/plan) |
| locating an unknown kind where the query writes it (through ryoql's `locate`) | knowing any language; the kinds come from the language port (outbound/language) |
| the `ValidateReport` type | printing the verdict (edges/sdk, edges/cli) |
| its measuring points | wording a lint rule lowering refused (lint's `RefusalPort`, which the SDK edge implements over validate; inbound/lint never imports validate) |

## 3. Definitions

| Term | Meaning |
|---|---|
| RyoQL | Ryo's query language; a query is a root text plus modules (`RyoQlQuery`). |
| check | ryoql's parse and typed checks of the text, answering `CheckedQuery` or `CheckError`. |
| judge | plan's `Lower::judge`: lowers a checked query, runs the kind check, answers `JudgedQuery { steps, headings }` or `PlanError`. |
| kind vocabulary | the node kinds the linked languages declare (`KindVocabularies`), asked from the language port once per call. |
| `Attribution` | ryoql's place of a refusal: `Located(QueryOrigin)` or `Unlocated`. |
| step count | `StepCount`, the number of steps of the plan that actually runs (`ryo_operators::StepCount (u64)`). |
| oracle | the 31 recorded answers of build 139's `query::validate` (29 refusals, 2 accepted reports): 30 rows of one test and the one refusal of a second, the gate for this crate. |
| the kit | the injected measuring adapter `I: ryo_measure::instruments::interface::Instruments`; `InstrumentsOff` in the product. |
| build 139 | the perf branch tip, commit 2a207464c, the reference the gate compares against. |
| form C | PATTERN.md section 7: a collaborator crossed once per query is held as `Arc<dyn ..Port>`, with no type parameter. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| table, relations, operators, ryoql, plan, language, measure | thiserror | edges/sdk (`query::validate`; lint's `RefusalPort` for a rule lowering refused), edges/cli (`query validate`; lint's `RefusalPort` in `query run`) | request |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
/// The verdict on one RyoQL query, offered to the SDK's `query::validate`, the command line's
/// `query validate` and the SDK's wording of a refused lint rule. At
/// `ryo_validate::inbound::use_cases::validate::interface`.
pub trait ValidateUseCase: Send + Sync {
    /// Asks for kinds first, checks one query and judges it after the front check succeeds.
    /// Takes text, observations, hosted relations and named schemas; reports what the query reads,
    /// uses and how many steps its plan runs, or the refusal with why and where. Called once per query.
    fn validate(&self, request: ValidateRequest) -> Result<ValidateReport, ValidateError>;
}
```

### 5.2 Ports (what the crate needs or implements)

```rust
/// The front check, success summary and unknown-word location that validate consumes.
/// The private CheckRyoqlAdapter forwards each method to ryo_ryoql::Check.
/// Each call operates on one query.
pub trait CheckPort: Send + Sync {
    /// Parses and checks the query; returns the linked query with its inputs or the check's
    /// refusal. Called once after schema merge succeeds.
    fn check(&self, request: ryo_ryoql::QueryRequest) -> Result<ryo_ryoql::CheckedQuery, ryo_ryoql::CheckError>;
    /// Collects catalog and named reads and written operators after judge succeeds, once in first-use order.
    fn summary(&self, checked: &ryo_ryoql::CheckedQuery) -> ryo_ryoql::QuerySummary;
    /// Finds where the linked query compares `word` with `kind`: `Located` (the comparison's step origin, its span
    /// the comparison) when it does so exactly once, in a module or in the root, `Unlocated` when nowhere or more
    /// than once. Called at most once per query, only for an unknown kind.
    fn locate(&self, checked: &ryo_ryoql::CheckedQuery, word: ryo_ryoql::QueryView<'_>) -> ryo_ryoql::Attribution;
}
/// What validate needs from the plan: lowering, the kind check and the step count. Declared here, its one
/// user; implemented by the private `JudgePlanAdapter` over `ryo_plan::Lower::judge` (generic, because
/// `Lower` is not object safe).
pub trait JudgePort: Send + Sync {
    /// Lowers the checked query and checks its kinds against `kinds` (empty when no language is linked);
    /// returns the steps and headings of the plan that runs, or the plan's refusal. Called only after check succeeds.
    fn judge(&self, checked: &ryo_ryoql::CheckedQuery, kinds: &ryo_relations::KindVocabularies)
        -> Result<ryo_plan::JudgedQuery, ryo_plan::PlanError>;
}
// Used as it is: ryo_language::LanguagePort, asked for kinds and connections once per call.
```

### 5.3 Factories (how an edge builds it)

```rust
/// Debug uses debug_struct("ValidatePorts").finish_non_exhaustive() without collaborator bounds.
/// Everything validate is built with, handed in once by the edge.
pub struct ValidatePorts<I: Instruments> {
    /// The front check, conditional locate and success summary, called at request scale (form C).
    pub check: Arc<dyn CheckPort>,
    /// The plan's judgement, called at request scale (form C).
    pub judge: Arc<dyn JudgePort>,
    /// Linked kinds and walks supplying named declarations for this query.
    pub language: Arc<dyn ryo_language::LanguagePort>,
    /// The measuring kit; `InstrumentsOff` in the product.
    pub instruments: I,
}
impl<I: Instruments> ValidateUseCaseImpl<I> {
    /// Builds the use case from its ports; it holds nothing else, so there is nothing to tear down.
    /// Called once by the edge that composes validate.
    pub fn new(ports: ValidatePorts<I>) -> Self;
}
/// Wraps RyoQL's check service as the check port; the edge calls it once.
pub fn ryoql<C: ryo_ryoql::Check + 'static>(check: C) -> impl CheckPort;
/// Wraps the plan's lower service as the judge port; the edge calls it once.
pub fn plan<L: ryo_plan::Lower + 'static>(lower: L) -> impl JudgePort;
```

### 5.4 Key types

```rust
/// One query to validate, as the caller writes it. Derives `Clone`, `Debug`, `PartialEq`, `Eq`, as build 139.
pub struct ValidateRequest {
    /// The bound observations the query reads; empty when it reads none.
    pub observations: Vec<ryo_ryoql::BoundObservationInput>,
    /// The query text: its root and modules.
    pub text: ryo_ryoql::RyoQlQuery,
    /// Explicit language-owned schemas, independent of linked kind vocabularies.
    pub named: Vec<ryo_ryoql::NamedRelationSchema>,
    /// The host's relations the query may read.
    pub hosted: Vec<ryo_relations::HostedRelation>,
}
/// What a valid query uses, for the caller to show. Derives `Clone`, `Debug`, `PartialEq`, `Eq` (the oracle prints it).
pub struct ValidateReport {
    /// The catalog and language-named reads (exclude ordinary hosted and observation reads), each once, in first use order.
    pub relations: Vec<ryo_relations::RelationName>,
    /// The operators the query writes, each once, in first use order; each is its variant, its written word
    /// through `OperatorCatalog::word`.
    pub operators: Vec<ryo_operators::OperatorName>,
    /// The step count of the plan that runs (`JudgedQuery.steps`).
    pub steps: ryo_operators::StepCount,
}
/// Why a query is not valid; each refusal has its own variant. Derives `Clone`, `Debug`, `PartialEq`, `Eq`;
/// Display writes the inner refusal or reason. For a Located origin whose source differs from <query> or
/// whose trace is nonempty, append " in query source `{source}` at byte {offset}" once, using origin.span.start.
/// The CLI prints the inner core diagnostic. SDK callers use this Display.
pub enum ValidateError {
    /// The text or its types are wrong: a check refusal, or the plan's typed checks (`PlanError::Refused`).
    /// Its inner text comes from RefusedQuery.
    Refused {
        /// The refusal with its kind, message, span and origin.
        error: ryo_ryoql::RefusedQuery,
    },
    /// A plan-only error over the whole root. Covers Unplanned, Admission, MissingEmit and the pack-only UnplannedPack.
    /// Inner text comes from RefusedQuery.
    Uncompilable {
        /// The refusal, made by RyoQL's `From<CheckError>` over the whole root text.
        error: ryo_ryoql::RefusedQuery,
    },
    /// The query compares a kind no linked language has. The inner text is the reason.
    UnknownKind {
        /// The plan's message for the unknown kind: `PlanError::UnknownKind`'s Display.
        reason: ryo_ryoql::RefusalMessage,
        /// Where the word is compared: `Located` or `Unlocated`.
        origin: ryo_ryoql::Attribution,
    },
}
/// The crate's measuring points, each with its stable name; `From<ValidatePoint> for PointName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValidatePoint {
    /// `validate.validate`: the whole call.
    Validate,
    /// `validate.validate.kinds`: the language port's kinds.
    Kinds,
    /// `validate.validate.check`: the check port.
    Check,
    /// `validate.validate.judge`: the judge port.
    Judge,
    /// `validate.validate.locate`: locating an unknown kind.
    Locate,
}
// impl<I> Debug for ValidateUseCaseImpl<I>: hand-written, no bound (finish_non_exhaustive).
```

Ask for kinds first. At check construction merge explicit named schemas and the declarations from
`language.connections()` in registration order. Copy each declared column name and kind, including Span. Coalesce
identical schemas and refuse incompatible shapes for a name before use as a front refusal. Check runs once when the
merge succeeds. Pass the result in QueryRequest and
CheckedQuery to judge, independently of hosted relations, observations and kind vocabularies. The SDK consumes all
three report fields. CLI success renders only relation and operator words.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-VALIDATE-1 | The crate MUST use shared lowering with the full typed check, offer one entry, `ValidateUseCase::validate`, and MUST keep no state between calls. | listing check (api.txt); test `each_collaborator_is_crossed_once_per_request` |
| REQ-VALIDATE-2 | The crate MUST merge compatible named declarations before checking and reject conflicting shapes as a front refusal. Each name retains every column kind. Query validity comes from the check and judge ports. | tests `check_ryoql_adapter_passes_the_contract`, `judge_plan_adapter_passes_the_contract` |
| REQ-VALIDATE-3 | `ValidateReport.steps` MUST be `JudgedQuery.steps`, the count of the plan that runs. Summary MUST run only on success and report catalog and language-named reads in first-use order. | tests `succeeds`, `check_ryoql_adapter_passes_the_contract` |
| REQ-VALIDATE-4 | An unknown kind MUST be refused with `Located` (the comparison's step origin, its span the comparison) when the linked program compares the word exactly once and that step has an origin, root included, and `Unlocated` when it compares it nowhere or more than once (location.rs:41-46). | tests `refuses`, `check_ryoql_adapter_passes_the_contract` |
| REQ-VALIDATE-5 | Each refusal MUST have its own variant: a check or typed-check refusal is `Refused`, `PlanError::Unplanned`, `MissingEmit`, `Admission` and `UnplannedPack` are `Uncompilable` with the span 0..whole root text, a missing kind is `UnknownKind`. | tests `refuses`, `fails` |
| REQ-VALIDATE-6 | The crate MUST ask the language port for its kinds once per call, before the checks, as build 139 (use_case.rs:51); with no language linked, `judge` MUST be given the empty vocabularies and the kinds are not checked. | tests `no_language_linked_asks_no_kind`, `each_collaborator_is_crossed_once_per_request` |
| REQ-VALIDATE-7 | When a query has more than one fault, the answer MUST be build 139's: a check refusal first, then `judge`'s first of `PlanError::Refused`, then the first plan-only failure (including Admission) or MissingEmit, then `UnknownKind` (typecheck use_case.rs:120-152; domain/plan REQ-PLAN-8). An earlier plan-only failure MUST defer to a later independent typed fault. A negated where MUST retain its typed message, span and origin. A request with observations MUST reach `judge` with the linked vocabularies; `judge` runs no kind check for it and answers its own step count (use_case.rs:141-160). | tests `succeeds`, `judge_plan_adapter_passes_the_contract`, `judge_fake_passes_the_contract` |

## 7. Behaviour

```gherkin
Feature: validate one query

  Scenario: a valid query
    Given a check port that accepts the query and a judge port that answers 3 steps
    When validate is called with the query
    Then the answer is a ValidateReport with the success summary’s relations and operators
    And steps is 3

  Scenario: the text is refused by the checks
    Given a check port that answers a CheckError
    When validate is called
    Then the answer is ValidateError::Refused with the RefusedQuery made from that CheckError

  Scenario: the typed checks inside the judge refuse
    Given a judge port that answers PlanError::Refused
    When validate is called
    Then the answer is ValidateError::Refused through the same From<CheckError> for RefusedQuery

  Scenario: the plan cannot be built
    Given a judge port that answers PlanError::Unplanned or PlanError::MissingEmit
    When validate is called
    Then the answer is ValidateError::Uncompilable
    And its span runs from byte 0 to the end of the root text

  Scenario Outline: an unknown kind
    Given a judge port that answers PlanError::UnknownKind for a word
    And the word is written <where>
    When validate is called
    Then the answer is ValidateError::UnknownKind with origin <origin>

    Examples:
      | where                            | origin   |
      | in exactly one place in a module | Located   |
      | in exactly one place in the root | Located   |
      | nowhere                          | Unlocated |
      | more than once                   | Unlocated |

  Scenario: no language linked
    Given a language port with empty kind vocabularies
    When validate is called with a query that compares a kind
    Then the judge is given the empty vocabularies
    And the query is valid

  Scenario: a query with more than one fault
    Given a query with a typed fault and an unknown kind word
    When validate is called
    Then the answer is ValidateError::Refused, as build 139 orders the refusals

  Scenario: a query with observations and a linked language
    Given a request with observations and a language port with kinds
    When validate is called
    Then the judge is given the checked query and the linked vocabularies
    And the report’s steps are the judge's

  Scenario: each collaborator method runs only on the paths that need it
    When validate is called once
    Then kind_vocabularies runs first, then connections, and check runs once for compatible declarations
    And judge is called at most once, only when the check passes
    And summary is called once on judge success and locate once on UnknownKind only

  Scenario: the oracle at the gate
    Given build 139's 31 recorded answers (30 rows of one test, one of a second)
    When the oracle test runs against the new tree
    Then every answer is equal in kind, message, span and origin, row for row
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| None of its own: no perf-gains.tsv row names this crate. Rows 1, 8, 40 (lowering in process, once per pack) live in plan and programs; validate calls `judge` after check success for one query and neither needs nor blocks them. | plan, programs | `JudgePort` passes `Lower::judge` through |
| Row 52 (teardown skipped by forgetting the composed services) stays possible. | edges | `ValidateUseCaseImpl` owns no store, cache or pool |

| Mechanism it must not change | Why |
|---|---|
| Report on success only. | A refusal requires no summary traversal or vector allocation |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| instructions in `ryo_validate::` | build 139's core validate functions | with InstrumentsOff: total <= +0.2%; crate <= +0.2% at >=1% reference share, otherwise total only |
| `performance query/validate` (Asymptote ratchet, cpu-ms best 0.022) | measured by the command line's bench | the ratchet holds |
| stored-byte bar | reference median bytes | candidate median <= reference median + noise floor in bytes |
| the validate oracle (31 answers) | recorded | equal in kind, message, span and origin |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `ValidateUseCaseImpl::new` | `ValidatePorts<I>`: `check: Arc<dyn CheckPort>`, `judge: Arc<dyn JudgePort>`, `language: Arc<dyn LanguagePort>`, `instruments: I: Instruments` | sdk, cli |
| `outbound::check::factory::ryoql` | `C: ryo_ryoql::Check` | sdk, cli |
| `outbound::judge::factory::plan` | `L: ryo_plan::Lower` | sdk, cli |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| ryoql's check service, plan's lower service, the language port, a clock, a global | through `ValidatePorts` in `new` |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| None: build 139's validate reads no switch. | not applicable |

| Measuring point | Where | Rows in / out |
|---|---|---|
| `validate.validate` (`Validate`) | the `validate` call; outcomes `valid`, `refused`, `uncompilable`, `unknown_kind` | no |
| `validate.validate.kinds` (`Kinds`) | `LanguagePort::kind_vocabularies` | no |
| `validate.validate.check` (`Check`) | `CheckPort::check` | no |
| `validate.validate.judge` (`Judge`) | `JudgePort::judge` | out: steps |
| `validate.validate.locate` (`Locate`) | `CheckPort::locate`, on an unknown kind only | no |

Places with deliberately no point: tokens and grammar inside the check (per token; ryoql measures its own).
Validate, Kinds and Check run once per ordinary request. Judge and Locate run at most once, so there is no per-step
landing-gate line.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Where do linked kinds and named declarations come from? | Keep it: `ValidatePorts.language: Arc<dyn LanguagePort>`, asked for kinds and connections once per request. | Settled | Contracts are not dropped for having one caller; main's shape and tested paths stay. |
| 2 | What does `Uncompilable` mean, when build 139 never builds it? | Built from `Unplanned`, `Admission` and `MissingEmit`, with the whole root text as its span, plus a new oracle case. | Accepted | A designed variant with no producer is hollow; this restores main's meaning. |
| 3 | Where is a refused lint rule worded? | Through lint's `RefusalPort`, which lint asks during the run only for a rule lowering refused; the SDK edge implements it over validate, and the command line over its own composition for `query run`. A lint load only lowers each rule and runs no typed check; `ryo query validate` always runs the full check (owner D3). | Made | D3, the code’s way (owner: "3. not following"). An inbound crate may not import another; calling ryoql and plan in lint would be a second validate. |
| 4 | The report's operator words for a written join | Operators keeps `OperatorName::Join` as a written name with no kernel. The report keeps the written operator words, through `OperatorCatalog::word`, not the bytes: `OperatorName` is a fieldless enum, so the report prints `Select` where build 139 printed `OperatorName("select")`, and the oracle's 2 accepted rows are translated, proved equal by word. | Settled | `ValidateReport.operators` lists what the query writes (validate_contract.rs:101, :137-138). |
| 5 | The SDK's second family of validate types | The SDK re-exports this crate's `ValidateRequest`, `ValidateReport`, `ValidateError` and operators' `StepCount`; its 318 lines of mapping go. Callers matching `UnknownRelation` match `Refused { error }` by `RefusedKind`; the SDK Display keeps the named/traced source and byte suffix, the CLI renders inner core text; their `ValidateError::Catalog` arms go, as no catalog refusal has a producer (ryoql removed `CheckError::Catalog`). | Accepted | One definition per concept. |
| 6 | Byte identity of `ryo::query::validate` under decision 5 | Semantic identity row for row: the oracle's generator translates each old row to its new form and proves kind, message, span and origin equal. | Accepted | Byte identity and one definition per concept cannot both hold for the 29 refusal rows. |
| 7 | A request with observations | validate hands it to `judge` as any request, with the linked vocabularies; `judge` runs no kind check for it and answers its own step count (domain/plan REQ-PLAN-8 and its section 10 row 11). | Made | a reading of the code: build 139 skips the kind check for it (typecheck use_case.rs:141-160); the count follows ryoql decision 1 (Settled). |
| 8 | `PlanError::UnplannedPack` in validate's match | Mapped as `Unplanned`, to `Uncompilable` over the whole root text; `judge` never answers it (plan makes it only for a pack's observing rule in `lower`). | Made | structure: the match over `PlanError` is exhaustive. |
| 9 | When the kinds are asked | First, on every call, before the checks, as build 139 (`kind_vocabularies()` is the argument of `typecheck_kinds`, use_case.rs:51). | Made | a reading of the code: the same answers and crossings. |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| The cost of one validate call, and of rebuilding the composition on every SDK call | edges/sdk | not measured; an edge can build one `ValidateUseCaseImpl` and reuse it, the SDK's call |
