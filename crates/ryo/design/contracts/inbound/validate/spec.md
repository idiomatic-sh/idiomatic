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
own: it composes RyoQL's check and the plan's judgement, so it can never disagree with what the engine runs.

## 2. Scope

| In | Out |
|---|---|
| one call per query: check, ask the kinds, judge, map the answer | reading and checking RyoQL text (domain/ryoql) |
| mapping each refusal to its own `ValidateError` variant | lowering and judging the plan, the step count (domain/plan) |
| locating an unknown kind where the query writes it (through ryoql's `locate`) | knowing any language; the kinds come from the language port (outbound/language) |
| the `ValidateReport` type | printing the verdict (edges/sdk, edges/cli) |
| its measuring points | wording a lint rule the executor refused (the SDK edge asks validate; inbound/lint never imports it) |

## 3. Definitions

| Term | Meaning |
|---|---|
| RyoQL | Ryo's query language; a query is a root text plus modules (`RyoQlQuery`). |
| check | ryoql's parse and typed checks of the text, answering `CheckedQuery` or `CheckError`. |
| judge | plan's `Lower::judge`: lowers a checked query, runs the kind check, answers `JudgedQuery { steps, headings }` or `PlanError`. |
| kind vocabulary | the node kinds the linked languages declare (`KindVocabularies`), asked from the language port once per call. |
| `Attribution` | ryoql's place of a refusal: `Located(QueryOrigin)` or `Unlocated`. |
| step count | `StepCount`, the number of steps of the plan that actually runs (`ryo_operators::StepCount(pub u64)`). |
| oracle | the 31 recorded answers of build 139's `query::validate` (29 refusals, 2 accepted reports), the gate for this crate. |
| the kit | the injected measuring adapter `I: ryo_measure::instruments::interface::Instruments`; `InstrumentsOff` in the product. |
| build 139 | the perf branch tip, commit 2a207464c, the reference the gate compares against. |
| form C | PATTERN.md section 7: a collaborator crossed once per query is held as `Arc<dyn ..Port>`, with no type parameter. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| relations, operators, ryoql, plan, language, measure | thiserror | edges/sdk (`query::validate`, the refused-rule wording), edges/cli (`query validate`) | request |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
// ryo_validate::inbound::use_cases::validate::interface
pub trait ValidateUseCase: Send + Sync {
    fn validate(&self, request: ValidateRequest) -> Result<ValidateReport, ValidateError>;
}
```

### 5.2 Ports (what the crate needs or implements)

```rust
// declared here, their one user; each has one adapter in this crate
pub trait CheckPort: Send + Sync {
    fn check(&self, request: ryo_ryoql::QueryRequest) -> Result<ryo_ryoql::CheckedQuery, ryo_ryoql::CheckError>;
    fn locate(&self, checked: &ryo_ryoql::CheckedQuery, word: ryo_ryoql::QueryView<'_>) -> ryo_ryoql::Attribution;
}
pub trait JudgePort: Send + Sync {
    fn judge(&self, checked: &ryo_ryoql::CheckedQuery, kinds: &ryo_relations::KindVocabularies)
        -> Result<ryo_plan::JudgedQuery, ryo_plan::PlanError>;
}
// used as it is: ryo_language::LanguagePort (asked kind_vocabularies() once per call)
```

### 5.3 Factories (how an edge builds it)

```rust
pub struct ValidatePorts<I: Instruments> {
    pub check: Arc<dyn CheckPort>,
    pub judge: Arc<dyn JudgePort>,
    pub language: Arc<dyn ryo_language::LanguagePort>,
    pub instruments: I,
}
impl<I: Instruments> ValidateUseCaseImpl<I> {
    pub fn new(ports: ValidatePorts<I>) -> Self;
}
// ryo_validate::outbound::{check, judge}::factory
pub fn ryoql<C: ryo_ryoql::Check + 'static>(check: C) -> impl CheckPort;   // private CheckRyoqlAdapter: ryo_ryoql::Check::check, ryo_ryoql::Check::locate passed through
pub fn plan<L: ryo_plan::Lower + 'static>(lower: L) -> impl JudgePort;     // private JudgePlanAdapter; generic: Lower is not object safe
```

### 5.4 Key types

```rust
pub struct ValidateRequest {
    pub observations: Vec<ryo_ryoql::BoundObservationInput>,
    pub text: ryo_ryoql::RyoQlQuery,
    pub hosted: Vec<ryo_relations::HostedRelation>,
}
pub struct ValidateReport {
    pub relations: Vec<ryo_relations::RelationName>,
    pub operators: Vec<ryo_operators::OperatorName>,
    pub steps: ryo_operators::StepCount,
}
pub enum ValidateError {
    Refused { error: ryo_ryoql::RefusedQuery },                                       // the text or its types are wrong
    Uncompilable { error: ryo_ryoql::RefusedQuery },                                  // valid text the plan cannot run
    UnknownKind { reason: ryo_ryoql::RefusalMessage, origin: ryo_ryoql::Attribution }, // a kind no linked language has
}
// impl std::error::Error, Debug, Display for ValidateError
// impl<I> Debug for ValidateUseCaseImpl<I>: hand-written, no bound (finish_non_exhaustive)
pub enum ValidatePoint { Validate, Kinds, Check, Judge, Locate }  // Clone, Copy, Debug, PartialEq, Eq; From<ValidatePoint> for PointName
```

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-VALIDATE-1 | The crate MUST offer one entry, `ValidateUseCase::validate`, and MUST keep no state between calls. | listing check (api.txt); test `each_collaborator_is_crossed_once_per_request` |
| REQ-VALIDATE-2 | The crate MUST take its verdict only from the check port and the judge port, holding no validity rule of its own. | tests `check_ryoql_adapter_passes_the_contract`, `judge_plan_adapter_passes_the_contract` |
| REQ-VALIDATE-3 | `ValidateReport.steps` MUST be `JudgedQuery.steps`, the count of the plan that runs. | test `succeeds` |
| REQ-VALIDATE-4 | An unknown kind MUST be refused with `Located` when the word is compared in exactly one place in a module, and `Unlocated` when it is written nowhere, more than once, or in the root. | test `refuses` |
| REQ-VALIDATE-5 | Each refusal MUST have its own variant: a check or typed-check refusal is `Refused`, `PlanError::Unplanned` and `MissingEmit` are `Uncompilable` with the span 0..whole root text, a missing kind is `UnknownKind`. | tests `refuses`, `fails` |
| REQ-VALIDATE-6 | The crate MUST ask the language port for its kinds once per call; with no language linked, `judge` MUST be given the empty vocabularies and the kinds are not checked. | tests `no_language_linked_asks_no_kind`, `each_collaborator_is_crossed_once_per_request` |

## 7. Behaviour

```gherkin
Feature: validate one query

  Scenario: a valid query
    Given a check port that accepts the query and a judge port that answers 3 steps
    When validate is called with the query
    Then the answer is a ValidateReport with the checked query's relations and operators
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
      | in exactly one place in a module | Located  |
      | nowhere                          | Unlocated |
      | more than once                   | Unlocated |
      | in the root                      | Unlocated |

  Scenario: no language linked
    Given a language port with empty kind vocabularies
    When validate is called with a query that compares a kind
    Then the judge is given the empty vocabularies
    And the query is valid

  Scenario: each collaborator once per request
    When validate is called once
    Then check, kind_vocabularies and judge are each called exactly once
    And locate is called at most once

  Scenario: the oracle at the gate
    Given build 139's 31 recorded answers
    When the oracle test runs against the new tree
    Then every answer is equal in kind, message, span and origin, row for row
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| None of its own: no perf-gains.tsv row names this crate. Rows 1, 8, 40 (lowering in process, once per pack) live in plan and programs; validate calls `judge` once per request over a one-rule pack and neither needs nor blocks them. | plan, programs | `JudgePort` passes `Lower::judge` through |
| Row 52 (teardown skipped by forgetting the composed services) stays possible. | edges | `ValidateUseCaseImpl` owns no store, cache or pool |

| Mechanism it must not change | Why |
|---|---|
| None. | validate has no loop of its own; its body is four port calls |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| instructions in `ryo_validate::` | build 139's core validate functions | +0.2% or less, with `InstrumentsOff` |
| `performance query/validate` (Asymptote ratchet, cpu-ms best 0.022) | measured by the command line's bench | the ratchet holds |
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

Places with deliberately no point: tokens and grammar inside the check (per token; ryoql measures its own). Every point
is crossed once per query, so there is no per-step landing-gate line.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Does validate keep the language port for its one call? | Keep it: `ValidatePorts.language: Arc<dyn LanguagePort>`, asked `kind_vocabularies()` once per call. | Settled | Contracts are not dropped for having one caller; main's shape and tested paths stay. |
| 2 | What does `Uncompilable` mean, when build 139 never builds it? | Built again from `PlanError::Unplanned` and `MissingEmit`, with the whole root text as its span, plus a new oracle case. | Accepted | A designed variant with no producer is hollow; this restores main's meaning. |
| 3 | Where is a refused lint rule worded? | At the SDK edge, which asks validate; inbound/lint returns `Unrunnable { id, reason }` and never imports validate. The command line does the same for `query run`. | Settled | An inbound crate may not import another; calling ryoql and plan in lint would be a second validate. |
| 4 | The report's operator words for a written join | Operators keeps `OperatorName::Join` as a written name with no kernel, so the report keeps its bytes. | Settled | `ValidateReport.operators` lists what the query writes. |
| 5 | The SDK's second family of validate types | The SDK re-exports this crate's `ValidateRequest`, `ValidateReport`, `ValidateError` and operators' `StepCount`; its 318 lines of mapping go. Callers matching `ValidateError::Catalog` and `UnknownRelation` match `Refused { error }` by `RefusedKind`. | Accepted | One definition per concept. |
| 6 | Byte identity of `ryo::query::validate` under decision 5 | Semantic identity row for row: the oracle's generator translates each old row to its new form and proves kind, message, span and origin equal. | Accepted | Byte identity and one definition per concept cannot both hold for the 29 refusal rows. |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| The cost of one validate call, and of rebuilding the composition on every SDK call | edges/sdk | not measured; an edge can build one `ValidateUseCaseImpl` and reuse it, the SDK's call |
| `QueryView(&word.0)` from plan's `KindWord(pub Box<str>)` | this crate | checked on the listings, not in code |
| What this crate needs from ryoql's listing: `RyoQlQuery::root(&self) -> QueryView<'_>` (the borrow of the root text; `RyoQlQuery` has `TryFrom<QueryText>`, no `as_ref`), `QuerySpan { start, end }` with `ByteOffset`, `Check: Send + Sync`, and `RefusalMessage` as the type of `CheckError::Invalid.message` and `UnknownKind.reason` | domain/ryoql | listed there; validate builds `Uncompilable`'s whole-text span from them |
