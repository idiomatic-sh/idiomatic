# inbound/validate: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.24 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.22 | the crate's build | open |

## 1. Purpose

`inbound/validate` (package `idiomatic-sh-ryo-validate`, library `ryo_validate`) owns the verdict on one RyoQL query. It
takes one query and answers either a `ValidateReport` (the relations read, the operators used, the typed or runnable
step count) or a `ValidateError` (why the query is not valid against Ryo's relations, the host's relations or the
linked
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
| step count | `StepCount`, the typed count for observed input or runnable count otherwise (`ryo_operators::StepCount (u64)`). |
| oracle | the 31 recorded answers of build 139's `query::validate` (29 refusals, 2 accepted reports): 30 rows of one test and the one refusal of a second, external integration evidence owned by benchmarks. |
| the kit | the injected measuring adapter `I: instrumentation::Instruments`; `InstrumentsOff` in the product. |
| build 139 | the perf branch tip, commit 2a207464c, the reference the gate compares against. |
| form B | The environment selects four concrete collaborators through associated types. |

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
    /// uses and the judged plan size, or the refusal with why and where. Called once per query.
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
    /// refusal. Called once after declarations are collected.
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
    /// returns the typed or runnable step count and headings, or the plan's refusal. Called only after check succeeds.
    fn judge(&self, checked: &ryo_ryoql::CheckedQuery, kinds: &ryo_relations::KindVocabularies)
        -> Result<ryo_plan::JudgedQuery, ryo_plan::PlanError>;
}
// Used as it is: ryo_language::LanguagePort, asked for kinds and connections once per call.
```

### 5.3 Factories (how an edge builds it)

```rust
/// Static collaborators supplied together so each request uses the same ports and kit.
pub trait ValidateEnv: Send + Sync {
    /// Query checker selected by the edge.
    type Check: CheckPort;
    /// Plan judge selected by the edge.
    type Judge: JudgePort;
    /// Declaration source selected by the edge.
    type Language: ryo_language::LanguagePort;
    /// Measurement kit selected by the edge.
    type Instruments: instrumentation::Instruments;
}
/// Default zero-sized environment selecting four concrete collaborators for SDK and CLI compositions.
pub struct ValidatePorts<C, J, L, I>(/* private PhantomData */);
/// Implements the one public query verdict over the injected environment.
pub struct ValidateUseCaseImpl<E: ValidateEnv> { /* private collaborators */ }
impl<E: ValidateEnv> ValidateUseCaseImpl<E> {
    /// Retains the collaborators across requests.
    pub const fn new(
        check: E::Check,
        judge: E::Judge,
        language: E::Language,
        instruments: E::Instruments,
    ) -> Self;
}
/// Wraps RyoQL's check service as the check port; the edge calls it once.
pub fn ryoql<C: ryo_ryoql::Check + 'static, I: Instruments>(check: C, kit: I) -> impl CheckPort;
/// Wraps the plan's lower service as the judge port; the edge calls it once.
pub fn plan<L: ryo_plan::Lower + 'static, I: Instruments>(lower: L, kit: I) -> impl JudgePort;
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
    /// The typed or runnable step count (`JudgedQuery.steps`).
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
    /// A plan-only error over the whole root. Covers Unplanned, MissingEmit and the pack-only UnplannedPack.
    /// Admission preserves the failing step span and source in the same variant.
    Uncompilable {
        /// The refusal, made by RyoQL's `From<CheckError>` with its effective span.
        error: ryo_ryoql::RefusedQuery,
    },
    /// The query compares a kind no linked language has. The inner text is the reason.
    UnknownKind {
        /// The plan's message for the unknown kind: `PlanError::UnknownKind`'s Display.
        reason: ryo_ryoql::RefusalMessage,
        /// Where the word is compared: `Located` or `Unlocated`.
        origin: ryo_ryoql::Attribution,
        /// Named or traced comparison span, otherwise the whole root in bytes.
        span: ryo_ryoql::QuerySpan,
    },
}
/// The crate's measuring points, each with its stable name; `From<ValidatePoint> for PointName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ValidatePoint {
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
    /// `validate.validate.summary`: collecting relations and operators on success.
    Summary,
}
/// Crate-private verdict outcomes recorded at `validate.validate`; `From<ValidateOutcome> for OutcomeName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ValidateOutcome {
    /// `valid`: query passed front checks and judge.
    Valid,
    /// `refused`: front check or typed judge check refused the query.
    Refused,
    /// `uncompilable`: plan lowering or admission could not compile the query.
    Uncompilable,
    /// `unknown_kind`: query compared a kind word absent from all linked languages.
    UnknownKind,
}
// impl<C, J, L, I> Debug for ValidatePorts<C, J, L, I>: hand-written, no bound on C, J, L, I (finish_non_exhaustive).
// impl<E: ValidateEnv> Debug for ValidateUseCaseImpl<E>: hand-written, no bound on E's associated types (finish_non_exhaustive).
```

Ask for kinds first. Pass explicit schemas followed by linked declarations in registration order to Check.
Preserve every column name and kind. After parsing and linking, a named read uses the first declaration whose name
matches. Its shape determines the read even when a later declaration with that name has different columns.
Build 139 selects it with declarations().iter().find in executor/src/check_session.rs:619–623. Check observation-name
collisions at the observation-input check before column validation. Judge the checked query. The SDK consumes all
three report fields. CLI success renders only relation and operator words.

Validate has no Cargo features or exported test code. Each test or bench
target owns its mocks. Point tests implement Instruments locally and compare emitted PointName values.
ValidatePoint and its six variants stay inside the crate.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-VALIDATE-1 | The crate MUST use shared lowering with the full typed check, offer one entry, `ValidateUseCase::validate`, and MUST keep no state between calls. | listing check (api.txt); test `each_collaborator_is_crossed_once_per_request` |
| REQ-VALIDATE-2 | The crate MUST forward explicit named schemas before linked language declarations in registration order, resolving duplicate relation names first-match while retaining every column name and kind. Query validity comes from the check and judge ports. | tests `merge_named_declarations_preserves_order_kinds_and_first_match`, `duplicate_named_declarations_resolve_first_match`, `check_adapter_forwards_request_and_attribution`, `judge_adapter_forwards_verdict` |
| REQ-VALIDATE-3 | `ValidateReport.steps` MUST be `JudgedQuery.steps`, the typed count for observed input or runnable count otherwise. Summary MUST run only on success. The report MUST preserve the order of the supplied relations and operators. | tests `succeeds`, `check_adapter_forwards_request_and_attribution` |
| REQ-VALIDATE-4 | On UnknownKind, validate MUST call locate and return its supplied origin. Use the comparison span for a named or traced origin and the full root span otherwise. | tests `refuses`, `check_adapter_forwards_request_and_attribution` |
| REQ-VALIDATE-5 | Each refusal MUST have its own variant: a check or typed-check refusal is `Refused`, `PlanError::Unplanned`, `MissingEmit` and `UnplannedPack` are `Uncompilable` with the span 0..whole root text, Admission preserves the step span, origin and fault in Uncompilable; a missing kind is `UnknownKind`. | tests `refuses`, `fails` |
| REQ-VALIDATE-6 | The crate MUST ask the language port for its kinds once per call, before the checks, as build 139 (use_case.rs:51); with no language linked, `judge` MUST be given the empty vocabularies and the kinds are not checked. | tests `no_language_linked_asks_no_kind`, `each_collaborator_is_crossed_once_per_request` |
| REQ-VALIDATE-7 | A front refusal MUST stop the request before judge. After check success, forward the checked query and linked vocabularies, including for observed input. Map the verdict supplied by judge, preserving its count on success and its attributed fault on refusal. | tests `succeeds`, `judge_adapter_forwards_verdict`, `judge_refusal_skips_summary` |

## 7. Behaviour

```gherkin
Feature: validate

  @succeeds
  Scenario: a valid query
    Given a check port that accepts the query and a judge port that answers 3 steps
    When validate is called with the query
    Then the answer is a ValidateReport with the success summary relations and operators
    And steps is 3

  @refuses
  Scenario: the text is refused by the checks
    Given a check port that answers a CheckError
    When validate is called
    Then the answer is ValidateError::Refused with the RefusedQuery made from that CheckError

  @refuses
  Scenario: the typed checks inside the judge refuse
    Given a judge port that answers PlanError::Refused
    When validate is called
    Then the answer is ValidateError::Refused through the same From<CheckError> for RefusedQuery

  @fails
  Scenario Outline: the plan cannot be built
    Given a judge port that answers <plan_error>
    When validate is called
    Then the answer is ValidateError::Uncompilable
    And its span runs from byte 0 to the end of the root text

    Examples:
      | plan_error             |
      | PlanError::Unplanned   |
      | PlanError::MissingEmit |

  @refuses
  Scenario Outline: an unknown kind
    Given a judge port that answers PlanError::UnknownKind for a word
    And the local check port supplies <origin> for <where>
    When validate is called
    Then the answer is ValidateError::UnknownKind with origin <origin>

    Examples:
      | where                            | origin    |
      | in exactly one place in a module | Located   |
      | in exactly one place in the root | Located   |
      | nowhere                          | Unlocated |
      | more than once                   | Unlocated |

  @succeeds
  Scenario: no language linked
    Given a language port with empty kind vocabularies
    When validate is called with a query that compares a kind
    Then the judge is given the empty vocabularies
    And a successful judge response gives a valid report

  @refuses
  Scenario: a query with more than one fault
    Given a query with both a typed fault and an unknown kind
    When validate is called
    Then the answer is ValidateError::Refused with the supplied reason and origin

  @succeeds
  Scenario: a query with observations and a linked language
    Given a request with observations and a language port with kinds
    When validate is called
    Then the judge is given the checked query and the linked vocabularies
    And the report steps are the judge steps

  @succeeds
  Scenario: each collaborator method runs only on the paths that need it
    When validate is called once
    Then kind_vocabularies runs first, then connections, and check runs once
    And judge is called at most once, only when the check passes
    And summary is called once on judge success and locate once on UnknownKind only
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

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `ValidateUseCaseImpl::new` | `E::Check`, `E::Judge`, `E::Language`, `E::Instruments` for `E: ValidateEnv` (default `ValidatePorts<C, J, L, I>`) | SDK, CLI |
| `outbound::check::factory::ryoql` | `C: ryo_ryoql::Check`, injected kit | sdk, cli |
| `outbound::judge::factory::plan` | `L: ryo_plan::Lower`, injected kit | sdk, cli |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| ryoql's check service, plan's lower service, the language port, a clock, a global | through `ValidateUseCaseImpl::new` (parameterized by `E: ValidateEnv`, e.g. `ValidatePorts`) |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| None: build 139's validate reads no switch. | not applicable |

| Measuring point | Where | Rows in / out |
|---|---|---|
| `validate.validate` (`Validate`) | `ValidateUseCaseImpl::validate`; outcomes `valid`, `refused`, `uncompilable`, `unknown_kind` | no |
| `validate.validate.kinds` (`Kinds`) | `ValidateUseCaseImpl` around `LanguagePort::kind_vocabularies` | no |
| `validate.validate.check` (`Check`) | `ValidateUseCaseImpl` around `CheckPort::check` | no |
| `validate.validate.judge` (`Judge`) | `ValidateUseCaseImpl` around `JudgePort::judge` | zero; steps measure plan size |
| `validate.validate.locate` (`Locate`) | `ValidateUseCaseImpl` around `CheckPort::locate`, on an unknown kind only | no |
| `validate.validate.summary` (`Summary`) | `ValidateUseCaseImpl` around `CheckPort::summary`, on success only | zero |

The four private OutcomeName constants use instrumentation::outcome_literal in validate/constants.rs. Select them in types.rs.

Places with deliberately no point: tokens and grammar inside the check (per token; ryoql measures its own).

- Walk each linked connection in registration order.
- Copy each named declaration into the request.
- Copy each column name and kind into its declaration.

Validate, Kinds and Check run once per ordinary request. Judge and Locate run at most once, so there is no per-step
landing-gate line.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Where do linked kinds and named declarations come from? | Keep it: `ValidateEnv::Language: LanguagePort` passed to `ValidateUseCaseImpl::new` (edges share via `&L` or a local wrapper so no `Arc` appears in the public API), asked for kinds and connections once per request. | Settled | Contracts are not dropped for having one caller; main's shape and tested paths stay without exposing `Arc` in public signatures. |
| 2 | What does `Uncompilable` mean, when build 139 never builds it? | Built from `Unplanned` and `MissingEmit`, with the whole root text as its span. Admission retains the failing step span and origin. | Accepted | A designed variant with no producer is hollow; this restores main's meaning. |
| 3 | Where is a refused lint rule worded? | Through lint's `RefusalPort`, which lint asks during the run only for a rule lowering refused; the SDK edge implements it over validate, and the command line over its own composition for `query run`. A lint load only lowers each rule and runs no typed check; `ryo query validate` always runs the full check (owner D3). | Made | D3, the code’s way (owner: "3. not following"). An inbound crate may not import another; calling ryoql and plan in lint would be a second validate. |
| 4 | The report's operator words for a written join | Operators keeps `OperatorName::Join` as a written name with no kernel. The report keeps the written operator words, through `OperatorCatalog::word`, not the bytes: `OperatorName` is a fieldless enum, so the report prints `Select` where build 139 printed `OperatorName("select")`, and the oracle's 2 accepted rows are translated, proved equal by word. | Settled | `ValidateReport.operators` lists what the query writes (validate_contract.rs:101, :137-138). |
| 5 | The SDK's second family of validate types | The SDK re-exports this crate's `ValidateRequest`, `ValidateReport`, `ValidateError` and operators' `StepCount`; its 318 lines of mapping go. Callers matching `UnknownRelation` match `Refused { error }` by `RefusedKind`; the SDK Display keeps the named/traced source and byte suffix, the CLI renders inner core text; their `ValidateError::Catalog` arms go, as no catalog refusal has a producer (ryoql removed `CheckError::Catalog`). | Accepted | One definition per concept. |
| 6 | Byte identity of `ryo::query::validate` under decision 5 | Semantic identity row for row: the oracle's generator translates each old row to its new form and proves kind, message, span and origin equal. | Accepted | Byte identity and one definition per concept cannot both hold for the 29 refusal rows. |
| 7 | Which steps does judge return? | With observations, propagate the deferred typed error or count the typed checked steps; otherwise count runnable steps. | Made | Reading of typecheck/use_case.rs:141–160. |
| 8 | `PlanError::UnplannedPack` in validate's match | Mapped as `Unplanned`, to `Uncompilable` over the whole root text; `judge` never answers it (plan makes it only for a pack's observing rule in `lower`). | Made | structure: the match over `PlanError` is exhaustive. |
| 9 | When the kinds are asked | First, on every call, before the checks, as build 139 (`kind_vocabularies()` is the argument of `typecheck_kinds`, use_case.rs:51). | Made | a reading of the code: the same answers and crossings. |
| 10 | Which test collaborators does validate own? | Use local mocks of foreign traits in unit tests, benches and fit probes. Test validate’s implementations directly in its private tests. | Accepted | D8, owner: "we should just assume that contract is correct and we're just running that crate". |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| The cost of one validate call, and of rebuilding the composition on every SDK call | edges/sdk | not measured; an edge can build one `ValidateUseCaseImpl` and reuse it, the SDK's call |

## QA checklist

- [ ] Which caller needs each public operation? [Interface ownership](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Does the service get its dependencies when it’s built? [Dependency injection](../../PATTERN.md#67-injection)
- [ ] Can the caller tell a valid empty result from missing input? [Required inputs](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Do the files match the layout in the spec? [Nu-hex layout](../../PATTERN.md#63-directories)
- [ ] Can I replay a real fixture with just this package? [Replay contract](../../profiling.md#replaycase-and-the-shared-runner)
- [ ] Did the performance checks meet their budgets? [Performance targets](../../BUILD.md#2-success-criteria)
- [ ] Did this package and its callers pass their checks? [Package checks](../../BUILD.md#22-landing-a-crate-pr) · [Asymptote](https://github.com/idiomatic-sh/idiomatic/blob/f865102d12333b5dae9835bf41ad51942f064624/.agents/skills/asymptote/SKILL.md)
- [ ] What test would catch the last accepted review finding? [Review evidence](qa.md)

[How to record this review](../../REVIEW-CHECKLIST.md#accepted-feedback-review).
