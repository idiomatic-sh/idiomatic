# inbound/validate

Revisions: MAIN = f4ae3bd802 (release 0.2.0, live). TIP = 2a207464c (perf branch, build 139). Read only through
`git -C /workspaces/idiomatic-public-benchmark show|grep|ls-tree|log`. Every quote is one line, two spaces,
`@rev:path:line`. Short paths below: `core/` = `crates/ryo/crates/core/src/`, `C/` = `crates/ryo/crates/`.

## 1. Owns

The verdict on one RyoQL query. The verdict is `ValidateReport` (relations read, operators used, steps of the plan that
runs) or `ValidateError` (why the query is not valid against ryo's relations, the host's relations or the linked
languages' kinds). It does not read text (ryoql), lower or judge the plan (plan), or know a language (it asks the
language port it is handed for the kinds, once per call).

## 2. On main (f4ae3bd802)

**Where.** `core/inbound/use_cases/validate/`: `interface.rs` 18, `types.rs` 15, `errors.rs` 29, `use_case.rs` 83 lines
(145 without tests); tests `use_case_test.rs` 378, `acceptance.rs` 79, `acceptance.feature` 26. The report lives in
`values`: `C/values/src/domain/descriptions/types.rs:173-185`.

**Public items: 7** (+1 trait method, 3 error variants): `ValidateUseCase`, `ValidateRequest`, `ValidateError`,
`ValidateUseCaseImpl`, `ValidateUseCaseImpl::new`, and in values `ValidateReport`, `StepCount`.

**The contract, word for word.**

```text
/// Main's validate use case: one call per query; the trait this crate keeps word for word.
pub trait ValidateUseCase: Send + Sync {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/validate/interface.rs:8
/// Main's one method: query in, report or refusal out; unchanged in the new crate.
fn validate(&self, request: ValidateRequest) -> Result<ValidateReport, ValidateError>;  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/validate/interface.rs:17
/// Main's request: observations, the query text and the host's relations; its fields move with their owners.
pub struct ValidateRequest {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/validate/types.rs:8
/// Main's three refusals; the new crate keeps all three variants.
pub enum ValidateError {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/validate/errors.rs:8
/// Main's refusal for a valid query the compiler cannot run; build 139 never builds it, decision 2 restores it.
Uncompilable {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/validate/errors.rs:17
/// Main's report (relations, operators, steps), in values; it moves into this crate.
pub struct ValidateReport {  @f4ae3bd802:crates/ryo/crates/values/src/domain/descriptions/types.rs:178
/// Main's step count, a usize in values; it becomes operators' `StepCount(pub u64)`.
pub struct StepCount(pub usize);  @f4ae3bd802:crates/ryo/crates/values/src/domain/descriptions/types.rs:174
```

`ValidateRequest { observations, text: QueryBundle, hosted: Vec<HostedRelation> }`; `ValidateError::{Refused { error:
RefusedQuery }, Uncompilable { error: RefusedQuery }, UnknownKind { reason: String, origin: Option<QueryOrigin> }}`;
`ValidateReport { relations: Vec<RelationName>, operators: Vec<OperatorName>, steps: StepCount }`.

**Implementor.** One, `ValidateUseCaseImpl`, over two ports:

```text
/// Main's implementor over two ports; replaced by `ValidateUseCaseImpl<I>` over `ValidatePorts`.
pub struct ValidateUseCaseImpl {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:17
/// Main's constructor, taking the query-language port and the language port.
pub fn new(  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:34
```

taking `Arc<dyn QueryLanguagePort>` (execution's port over ryoql's compile and typecheck) and `Arc<dyn LanguagePort>`
(core's language port, of which it calls one method):

```text
/// The one language-port method validate calls, once per query, to get the linked kinds.
fn kind_vocabularies(&self) -> KindVocabularies;  @f4ae3bd802:crates/ryo/crates/core/src/outbound/language/interface.rs:29
```

It validates the text, and when a language is linked compiles it a second time and runs main's kind check:

```text
.compile(&request.text, &request.hosted, &request.observations)  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:61
QueryLanguageError::Refused { error } => ValidateError::Uncompilable { error },  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:63
&ryo_matching::inbound::use_cases::matching::use_case::MatchingUseCaseImpl::new(),  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:69
```

**Callers (files per crate).** cli 2 (`resources/query/validate/{command,composition}.rs`); sdk 3
(`resources/query/validate/{entry,composition,schemas}.rs`), whose public free function is

```text
/// The SDK's free function every caller uses; it composes validate on each call.
pub fn validate(  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/query/validate/entry.rs:17
```

and that function's callers: Tastemaker's analysis adapter (`match ryo::query::validate(` at
`crates/tastemaker/crates/core/src/outbound/analysis/adapters/ryo/adapter.rs:72`), the Ruff benchmark's
`authored_queries_test.rs` (2 calls), the command line's replay test `cli/tests/replay/sdk.rs:220`.

**Proof.** 3 test functions (`succeeds`, `refuses`, `fails`) over 24 case rows (20 succeed: a valid query, no language
linked, a hosted relation, and the example of each of 17 operators; 3 refuse: syntax, undeclared host relation, unknown
kind; 1 fails: a correct query the compiler refuses is `Uncompilable`), and 2 scenario outlines with 5 example rows:

```text
/// Main's verdict test over 24 case rows; restated over fakes in this crate.
fn succeeds() {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case_test.rs:366
Feature: validate  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/validate/acceptance.feature:1
```

Edge tests: sdk `entry_test.rs` 2, `schemas_test.rs` 2; cli `command_test.rs` 2, `schemas_test.rs` 2.

**Tastemaker entries.** None names the use case. The `idiomatic.arch/sdk` entry in `crates/ryo/tastemaker.toml:134`
lists the SDK's re-exports `validate`, `ValidateError`, `ValidateRequest`, `ValidateReport`; two Asymptote lock files
carry `no-bare-text` entries on `crates/sdk/src/resources/query/validate/types.rs`.

## 3. On the perf branch (2a207464c)

**Where.** Same folder: `interface.rs` 18, `types.rs` 15, `errors.rs` 29, `use_case.rs` 57 (119 without tests). **No
test file**: the three test files went in fd6122c42a. Report in values, `descriptions/types.rs:202-214`.

**Public items: 7** (+1, 3 variants), the same names. `interface.rs`, `types.rs`, `errors.rs` are byte-identical to
main:

```text
/// Build 139's validate use case, byte-identical to main's; the trait stays.
pub trait ValidateUseCase: Send + Sync {  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/interface.rs:8
/// Build 139's one method, unchanged from main.
fn validate(&self, request: ValidateRequest) -> Result<ValidateReport, ValidateError>;  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/interface.rs:17
/// Build 139's request, unchanged from main.
pub struct ValidateRequest {  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/types.rs:8
/// Build 139's three refusals, unchanged from main.
pub enum ValidateError {  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/errors.rs:8
/// Build 139's `Uncompilable`, kept in the type but built by nothing.
Uncompilable {  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/errors.rs:17
/// Build 139's report in values, moving into this crate.
pub struct ValidateReport {  @2a207464c:crates/ryo/crates/values/src/domain/descriptions/types.rs:207
/// Build 139's step count, the running plan's count; becomes operators' u64 type.
pub struct StepCount(pub usize);  @2a207464c:crates/ryo/crates/values/src/domain/descriptions/types.rs:203
```

**Implementor.** One, over ryoql's typecheck use case and the language port:

```text
/// Build 139's implementor, which hands everything to ryoql's `typecheck_kinds`.
pub struct ValidateUseCaseImpl {  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:18
/// Build 139's constructor over the typecheck use case and the language port; replaced by the two ports here.
pub fn new(typecheck: Arc<dyn TypecheckUseCase>, language: Arc<dyn LanguagePort>) -> Self {  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:35
.typecheck_kinds(asked, &self.language.kind_vocabularies())  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:51
other => ValidateError::Refused { error: refused(other) },  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:54
/// Build 139's language-port method for the kinds, asked once per query as in this crate.
fn kind_vocabularies(&self) -> KindVocabularies;  @2a207464c:crates/ryo/crates/core/src/outbound/language/interface.rs:27
```

All the work is in ryoql's `typecheck_kinds` (checks, then `keeper::lowered_plan` through the running plan's lowering,
then the kind check, then the report from the written program). A lowering refusal reaches validate as `Invalid` at
byte 0 and leaves as `Refused`:

```text
.map_err(|message| TypecheckError::Invalid { span: nowhere, message })?;  @2a207464c:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/use_case.rs:144
return Err(format!("unplanned query {}", refused.reason.0));  @2a207464c:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/keeper.rs:46
```

So **`ValidateError::Uncompilable` is never built on the tip**, while the SDK and the command line still map it:

```text
CoreError::Uncompilable { error } => {  @2a207464c:crates/ryo/crates/sdk/src/resources/query/validate/schemas.rs:229
ValidateError::Uncompilable { .. } => Next::Fix("correct the query text where the message says".to_owned()),  @2a207464c:crates/ryo/cli/src/outcome/remedy.rs:65
```

**Callers.** cli 2 (as main) plus the performance bench `cli/benches/performance/query/validate/bench.rs`; sdk 3 (as
main). The SDK's `query::validate` builds the whole composition on every call (language factory, typecheck, syntax,
catalog):

```text
super::composition::build(languages.0.clone())  @2a207464c:crates/ryo/crates/sdk/src/resources/query/validate/entry.rs:22
```

Its callers: the lint session, to word a rule the executor refused (an edge calling an edge function today),

```text
match validate(linked, ValidateRequest { query, hosted, observations: Vec::new() }) {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:200
```

Tastemaker's adapter, once per definition whose proof is not current (`tm validate`, and `tm check` through its
`proved` step),

```text
match ryo::query::validate(  @2a207464c:crates/tastemaker/crates/core/src/outbound/analysis/adapters/ryo/adapter.rs:89
let verdict = self.analysis.validate(query)?;  @2a207464c:crates/tastemaker/crates/core/src/inbound/use_cases/validate/use_case.rs:225
```

the Ruff benchmark's `authored_queries_test.rs` (2 calls), `cli/tests/replay/sdk.rs:217`, and the new contract test.

**Proof.** No test in core. At the SDK seam, new on the tip (6e8b89c94e, e21cc5c651):
`C/sdk/tests/validate_contract.rs`, 2 tests and 31 answers: one over 30 oracle rows (28 refusals, 2 accepted reports
with their steps), the other one refusal; generated by `build/ports/stage2/validate-oracle/gen_contract_test.py` in the
evidence repository:

```text
/// Build 139's oracle test over 31 recorded answers; it moves to the benchmark tool and gates this crate.
fn query_validate_answers_the_contract_the_oracle_records() {  @2a207464c:crates/ryo/crates/sdk/tests/validate_contract.rs:142
/// Build 139's test that an unknown kind is refused where the comparison is written; moves with the oracle.
fn a_kind_no_linked_language_has_is_refused_where_the_comparison_is_written() {  @2a207464c:crates/ryo/crates/sdk/tests/validate_contract.rs:155
```

Edge tests as main (sdk 2 + 2, cli 2 + 2). Tastemaker entries: as main (`tastemaker.toml:124`).

## 4. What changed between them

`git log f4a32acb56..2a207464c` on the folder: 4 commits; main has none after the split.

- **5ea9b6801c**: an import path in the test (values' `Plan` moved to `query_plans`).
- **fd6122c42a**: ryoql's compile use case and execution's `QueryLanguagePort` deleted; validate is handed
  `TypecheckUseCase` instead; **the 3 test files deleted (483 lines: 3 tests, 24 rows, 5 scenario rows)**.
- **f0db2d155a**: "the kind check once, over the plan that runs; validate and the executor both ask it":
  validate's own second compile and main's kind check (`MetadataUseCase::kind_refusal`, deleted with execution at
  c46607e439) replaced by one call, `typecheck_kinds` (-37 lines).
- **6e8b89c94e**: the unknown kind is refused where the comparison is written (`origin` from `located`).

**Lost that should not have been.** (1) The seam's proof: 24 rows and 5 scenarios over fakes, replaced only by the SDK's
oracle test, which runs the real query language and so cannot plant a bug in validate alone. (2) `Uncompilable`'s
producer: a designed variant kept in the type and mapped by two edges, built by nothing. (3) The steps are no longer
main's optimizer's count but the running plan's (oracle row "a computed column, refused by the old checks, is valid",
`StepCount(284)`): a stated, measured change, not a loss.

## 5. The drafted public interface        (explains every line of api.txt that is changed or new)

The listing is `api.txt` beside this sheet: 12 public items, 34 public lines above NO LONGER PUBLIC. The claim
it starts from, the plan's first draft ("`ValidateUseCase` [exists] ... composes ryoql's `check`, plan's `lower` and
`unknown_kind`, with the languages' kind vocabularies handed in"), holds for the trait; two corrections: it composes
plan's **`judge`** (the plan sheet folds lower-then-kind-check into that one call, its decision 3), and ryoql's
**`locate`** for the place of an unknown kind.

### 5a. The call (main, unchanged)

`ValidateUseCase::validate(&self, ValidateRequest) -> Result<ValidateReport, ValidateError>` is main's and the tip's,
word for word. Kept because it already is the smallest surface: one call, per request.

### 5b. The types

- `ValidateRequest` keeps its three fields. Their types move with their owners: `QueryBundle` (renamed `RyoQlQuery` by
  ryoql) and `BoundObservationInput` to ryoql, `HostedRelation` to relations (as ryoql's `QueryRequest` names them). It
  holds the same three fields as ryoql's `QueryRequest`, and stays its own type because it is the use case's request,
  which the SDK re-exports (decision 5), while `QueryRequest` is ryoql's port input. `ValidateRequest`, `ValidateReport`
  and `ValidateError` keep build 139's derives (`Clone`, `Debug`, `PartialEq`, `Eq`), and `ValidateError` its thiserror
  texts: `Refused` and `Uncompilable` print the `RefusedQuery`'s Display, `UnknownKind` its reason, ryoql listing
  `Display` for both (`fit.rs`, the moved errors.rs).
- `ValidateReport` moves here from values with its fields verbatim; the plan sheet sends it here (its decision 3: "the
  report ... is assembled by inbound/validate"). `steps` is `ryo_operators::StepCount`, which leaves values for
  domain/operators (plan's `JudgedQuery.steps` names it there; plan's listing line 171); review B3 makes it one type of
  width `u64` (execute's counts use it too), where values' was `usize`. The number printed is the same; a caller that
  did arithmetic with `usize` converts.
- `ValidateError` keeps main's three variants. `Refused` is filled from ryoql's `CheckError` through ryoql's drafted
  `From<CheckError> for RefusedQuery` (today's free fn `refused`). `UnknownKind { reason, origin }`: `reason` is the
  Display of plan's `PlanError::UnknownKind` (today `unknown_message`), `origin` is ryoql's `locate`. `origin` is
  ryoql's `Attribution`, the type `RefusedQuery.origin` already uses, so each case is named: `Located(QueryOrigin)`
  when the linked program compares the word with `kind` exactly once and that step has an origin, in a module or in
  the root (every root step gets a root origin, rooting/service.rs:94-112; the origin's span is the comparison's,
  location.rs:41-46); `Unlocated` when it is compared nowhere or more than once (the tip's `located` answers `None`).
  ryoql's `locate` answers `Attribution` on its listing, so validate passes it through. `Uncompilable` is filled again,
  from plan's `PlanError::Unplanned` and `MissingEmit` (decision 2), and `UnplannedPack`, which `judge` never answers
  (decision 8). Its `RefusedQuery` is made by
  ryoql's `From<CheckError>` from `CheckError::Invalid { span: QuerySpan { 0..root text length }, message: <PlanError
  Display> }`, so validate never names `RefusedQuery.span`'s type (relations' `Span`, retired for the UNPROVEN
  `ryo_table::ByteSpan`). The whole-text span is today the SDK's, which decision 5 deletes; it moves here:

```text
/// the fn `invalid` at build 139 (schemas.rs:154): the whole-text refusal this crate takes over.
fn invalid(text: &str, message: String) -> ValidateError {  @2a207464c:crates/ryo/crates/sdk/src/resources/query/validate/schemas.rs:154
```

### 5c. What the implementation does (one path; nothing else lowers or checks)

```text
kinds = language.kind_vocabularies()                                          (first, on every call, as use_case.rs:51)
whole = QuerySpan { start: ByteOffset(0), end: ByteOffset(request.text.root().0.len()) }   (root text, before the request moves)
check.check(QueryRequest { text, hosted, observations })                     -> CheckedQuery | Refused
judge.judge(&checked, &kinds)                                                -> JudgedQuery { steps, headings } | PlanError
  PlanError::Refused(e)                             -> Refused { error: e.into() }
  PlanError::UnknownKind(u)                         -> UnknownKind { reason: RefusalMessage(<the PlanError's Display>), origin: check.locate(&checked, QueryView(&u.word.0)) }
  PlanError::Unplanned | MissingEmit | UnplannedPack -> Uncompilable { error: CheckError::Invalid { span: whole, message: RefusalMessage(e.to_string()) }.into() }
Ok(ValidateReport { relations: checked.reads, operators: checked.operators, steps: judged.steps })
```

ryoql's `Checked::{Deferred, Lowered}` is gone, so the `Deferred` route below and its planted bug and oracle row go; a
query the typed checks refuse, with or without observations, is `judge`'s `PlanError::Refused`, answered `Refused`
through the same `From<CheckError> for RefusedQuery`. The empty-vocabulary rule ("with no language linked ... the words
are not asked") is plan's `judge` given an empty `KindVocabularies`, as `typecheck_kinds` is today (typecheck
`use_case.rs:147`, `if !kinds.0.is_empty()`). When a query has more than one fault the answer is build 139's (spec
REQ-VALIDATE-7): a check refusal first, then `judge`'s first of `PlanError::Refused`, then `Unplanned`/`MissingEmit`,
then `UnknownKind` (typecheck use_case.rs:120-152; domain/plan REQ-PLAN-8). Observations: the tip skipped the lowering
that runs and the kind check for a request with observations and answered the older checks' step count
(use_case.rs:141-160). `judge` keeps the kind skip (it runs no kind check when `request.observations` is non-empty)
and answers the step count of plan's lowering, which is the only lowering left (ryoql decision 1; plan section 10 row
11; decision 7 here). The tip refuses a query with observations whose check stopped at a computed column before
judging it:
Checked::Deferred(error) => return Err(error),  @2a207464c:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/use_case.rs:159
That branch goes: plan's `judge` now runs the typed checks and answers `PlanError::Refused` itself (a computed column
with observations is accepted, domain/plan/spec.md section 3). So validate holds no rule of its own beyond mapping
four answers. Main and the tip ask the kinds first, on every call (main use case lines 55-58; tip use case line 51),
and the draft does the same (decision 9); the tip and the draft always lower, because `steps` is the running plan's
count.

### 5d. How it is built (changed)

`ValidateUseCaseImpl::new(ports: ValidatePorts<I>) -> Self`, with `ValidatePorts<I> { check: Arc<dyn CheckPort>,
judge: Arc<dyn JudgePort>, language: Arc<dyn LanguagePort>, instruments: I }`  `@new`. The one type parameter is the
measuring kit `I: Instruments`; the three ports take none: PATTERN.md section 7 form C, because
each of the three is crossed once per query, never per file or cell, and Tastemaker's `use-case-ports` holds a use
case's collaborators as `Arc<dyn <Name>Port>` fields. `CheckPort` and `JudgePort` are this crate's ports (their one
user, A3); each has one adapter here, built by one factory an edge calls:
`outbound::check::factory::ryoql<C: ryo_ryoql::Check + 'static>(C) -> impl CheckPort` (private `CheckRyoqlAdapter`,
passing `Check::check` and `Check::locate` through) and `outbound::judge::factory::plan<L: ryo_plan::Lower + 'static>(L)
-> impl JudgePort` (private `JudgePlanAdapter`, passing `Lower::judge` through; generic because `Lower` is not object
safe, `logical<T>`). The language port is outbound/language's `LanguagePort` (its listing line 721), shared by
project, lint and validate, asked `kind_vocabularies()` once per call as on main and the tip (review B, "Language
port"; decision 1). `ValidateUseCase: Send + Sync` holds because each port trait is `Send + Sync`. An edge builds the
three ports once and hands them in; the impl holds nothing else, so there is nothing to tear down (perf row 52's
"forget the composed services" stays possible).

### 5e. What stops being public, and the counts

Listed in api.txt `# NO LONGER PUBLIC`: both `new` signatures, values' `ValidateReport` (moved) and `StepCount` (to
domain/operators), and what validate called that its neighbours' sheets retire (`typecheck_kinds`, `refused`, main's
`QueryLanguagePort`, main's `kind_refusal`).

| Side | Public items (+ methods, variants) | Where |
|---|---|---|
| main | 7 (+1, 3) | core 5, values 2 |
| tip | 7 (+1, 3; `Uncompilable` never built) | core 5, values 2 |
| drafted | 12 (34 public lines: 22 USE CASES, 5 PORTS, 7 FACTORIES) | this crate: the use case, its request, report and error, its points; the two ports; the service, its ports struct and the two adapter factories; `StepCount` to domain/operators |

### 5t. Tastemaker

Every line obeys the rules of tm-entries.md section 5.14 that reach this crate (`crate-validate`, `nu-hex-validate`, the
`sdk` entry's re-exports, `idiomatic-rust`; tm-entries.md): rows V25, V51 FIXED and the error line the owner's rule
adds.

- **Full path** (`import-directions`, V25): `ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase`,
  `ryo_validate::inbound::use_cases::validate::use_case::ValidateUseCaseImpl`.
- **No type parameter but the kit** (`use-case-ports`, V51): the struct is built from `ValidatePorts { check, judge,
  language, instruments }`, each port `Arc<dyn ..Port>`. `CheckPort` and `JudgePort` are this crate's ports, each with
  one adapter here (`extension-point-ports`) that calls the other crate's use case (`ryo_ryoql::Check`,
  `ryo_plan::Lower::judge`), built by `ryo_validate::outbound::{check,judge}::factory::{ryoql,plan}`. The language port
  is outbound/language's, held as it is. Every call is once per query: no cost.
- `UnknownKind.reason: ryo_ryoql::RefusalMessage` (errors too, owner).

**Files.**

- `src/lib.rs`: `pub mod inbound; pub mod outbound;` and the flat re-exports of the request, report, error and the two
  ports.
- `src/inbound/use_cases/validate.rs`, `validate/interface.rs` (`ValidateUseCase`), `validate/use_case.rs`
  (`ValidateUseCaseImpl`, `ValidatePorts`), `validate/types.rs` (`ValidateRequest`, `ValidateReport`),
  `validate/errors.rs` (`ValidateError`), `validate/use_case_test.rs`.
- `src/outbound/check.rs`, `check/interface.rs` (`CheckPort`), `check/factory.rs` (`ryoql`), `check/adapters.rs`,
  `check/adapters/ryoql/adapter.rs` + `adapter_test.rs`, `check/fixtures/fake.rs`, `check/fixtures/contract.rs`; the
  same for `judge` (`JudgePort`, factory `plan`, adapter `plan`).

**Surface.** Owner: "the ONLY contracts that we should see are the use cases". api.txt has three sections. Public lines:
34 (22 USE CASES, 5 PORTS, 7 FACTORIES). 0 lines are listed private, each with its reason. USE CASES: `ValidateUseCase`,
its request, report and error, and `ValidatePoint`. PORTS: `CheckPort` and `JudgePort` (already declared here, their one
user). FACTORIES: the service and the two adapter factories. Nothing goes private.

## 6. Proof it brings

- **Restated (not carried):** main's `use_case_test.rs` (3 tests, 24 rows) and `acceptance.{feature,rs}` (2 outlines, 5
  rows), deleted at fd6122c42a, come back as seam tests over fakes of `CheckPort` and `JudgePort`
  (`outbound/{check,judge}/fixtures/fake.rs`) and outbound/language's language fake (main faked `QueryLanguagePort`,
  which is gone, and the language port, which stays; its "no language linked" rows hand a fake with empty vocabularies).
  The 17 "example of <operator>" rows need the real ryoql and plan, which only an edge composes, so they go to the SDK
  seam, `crates/edges/idiomatic-sh-ryo-sdk/tests/validate_contract.rs` (row `validate_accepts_each_operator_example` of
  edges/sdk/tests.tsv, its owner; the example texts are copied as literals from f4ae3bd802
  `crates/ryo/crates/execution_domain/src/domain/operator/constants.rs` (`describe`, line 47), because the operator
  descriptions were dropped with describe; edges/sdk carries it, the contract review "Needs other crates"). The SDK's
  `schemas_test.rs` `succeeds` (11 rows) and `fails` (1 row) prove the mapping that goes; edges/sdk/tests.tsv:83-84
  send them here, and tests.tsv rows 3 to 5 place each: the four "keeps its place" rows (syntax, unknown relation,
  type, invalid) are rows of `refuses` (Refused, span unchanged); "a word for no kind" is `refuses` (UnknownKind
  Unlocated); "an unknown kind fragment error keeps its module location" is `refuses` (UnknownKind Located); "a correct
  query that cannot be compiled" is `fails` (Uncompilable over the whole root text). Dropped, each with its reason:
  "an uncompilable fragment error keeps its module location" (decision 2: the place is the whole root text); the
  bundle-identity row (ryoql's `RyoQlQuery::with_modules`, its row `ryo_ql_query_rows`); the two request rows (the
  SDK's request conversion goes, decision 5); `fails_when_the_catalog_fails` (no refusal has a catalog producer).
  Planted bugs each catches: a check refusal mapped to the wrong variant; a judge refusal swallowed; the unknown kind's
  origin dropped; `reads`/`operators` taken from the wrong program; `steps` not `JudgedQuery.steps`; a
  `PlanError::Refused` mapped to anything but `Refused`; an `Uncompilable` span other than the whole root text.
- **Restated, not carried**: the SDK's `validate_contract.rs` (2 tests, 31 answers) compares the `Debug` of the SDK's
  own error and report. Under decision 5 the SDK prints this crate's `ValidateError`, so the 29 refusals change form
  (the sdk sheet already marks it restated); the 2 accepted rows change form too, since operators' `OperatorName` is a
  fieldless enum and prints `Select` where build 139 printed `OperatorName("select")` (decision 4), so they are
  translated as well, proved equal by word. The gate stays semantic identity, row for row, by decision 6. The edges' 8
  tests stay where they are (sdk and cli sheets).
- **Missing today and added:** a row for a plan refusal (`unplanned query ..`), which no row of the 31 has (decision 2);
  a row for a query the typed checks refuse, answered `Refused` from `PlanError::Refused` (the `Deferred` row of B1
  in the adversarial review is moot).

## 7. Perf gains it carries

`perf-gains.tsv` (57 rows, rows 55-57 do not name it either): **no row names inbound/validate** in its crate column. Row
by row, the ones that touch what validate composes:

- **1, 8, 40** (the lowering moved in process, once per pack, in Rust; crates plan, programs, ryoql): validate runs
  plan's `judge` once per request over a one-rule pack, so it neither needs nor blocks "once per pack"; the gains live
  in plan and programs and the draft changes nothing there.
- **17** (Tastemaker submits its lint calls in rounds; inbound/lint, edges/sdk): lint only; validate is not on it.
- **52** (teardown skipped by forgetting composed services; edges): kept, because `ValidateUseCaseImpl` owns no store,
  cache or pool, only two use cases and the language port.
- **Room it makes** (not a recorded gain): the SDK builds validate's whole composition on every call
  (`entry.rs:22`), and Tastemaker's cold `tm check` calls it once per unproven definition. With the ports injected once
  through `new`, an edge can build one `ValidateUseCaseImpl` and reuse it; whether that is worth doing is the
  SDK sheet's call and unmeasured here.
**Aim 3, from the history.** The four commits on validate since the split (section 4) were all structure, none perf.
Under this draft: f0db2d155a (the kind check over the plan that runs) would have landed in plan alone (`judge`), with no
line in validate; 6e8b89c94e (where an unknown kind is written) in ryoql's `locate` plus one line here; fd6122c42a
(ryoql's compile deleted) in ryoql and plan only, since validate names neither compile nor lowering. No perf change in
the 48-row history crossed into validate.

## 8. Benchmarks that cover it

| Benchmark | What it calls today | After the draft |
|---|---|---|
| Ruff linter benchmark: `crates/ryo/languages/python/benchmarks/linters/ruff/engine_test/authored_queries_test.rs` | `ryo::query::validate` on every authored query, and expects RUF100 without its observation refused | same calls and verdicts; under decision 5 its two `ValidateRequest` literals (lines 36, 94-95) write `text:` for `query:` and relations' `HostedRelation` for `HostDeclaration` |
| Clippy, Oxlint linter benchmarks | nothing in validate (grep at both revisions: no `query::validate` under `languages/{rust,typescript}`) | nothing |
| The Tastemaker check benchmark (bar: 5 s) | `tm check` proves every definition (`proved`), one `ryo::query::validate` per unproven definition (adapter.rs:89) | same calls, one per unproven definition; the adapter's match on `UnknownRelation` (adapter.rs:102) becomes `Refused { error }` by `RefusedKind` and its `Catalog` arm (adapter.rs:99) goes, as no catalog refusal has a producer (sdk sheet section 8); the replay test's `Invalid` match (`sdk.rs:231`) likewise |
| Command-line performance bench `query/validate` (tip only; main deleted the bench in f4ae3bd802 but kept its ratchet) | `ryo_cli::resources::query::validate::command::run`, which builds `ValidateUseCaseImpl` | the command line builds the new impl; the bench is untouched |
| Asymptote ratchet, same benchmark | the line quoted below, at both revisions | unchanged |
| The validate oracle (`sdk/tests/validate_contract.rs`, evidence `build/ports/stage2/validate-oracle/`) | `ryo::query::validate` | restated at `tools/benchmark/tests/validate_contract.rs` (benchmarks owns it: it reads benchmark packs, checks/leaks.py): the 29 refusals and the 2 accepted rows change form under decisions 4 and 5, proved equal in kind, message, span and origin (decision 6) and the reports by word; the build's gate for this crate |

```text
"query/validate",  @2a207464c:crates/ryo/cli/benches/performance/query/validate/bench.rs:6
{ tool = "performance", benchmark = "query/validate", measure = "cpu-ms", best = 0.022 },  @2a207464c:crates/ryo/.asymptote/operations/bf77391cafe13abc33089896880bbefe47a32fa08ae5c587cf7e93da3d1d3c80.lock:7
{ tool = "performance", benchmark = "query/validate", measure = "cpu-ms", best = 0.022 },  @f4ae3bd802:crates/ryo/.asymptote/operations/bf77391cafe13abc33089896880bbefe47a32fa08ae5c587cf7e93da3d1d3c80.lock:7
let answer = ryo::query::validate(&super::prepared_engine_test::python_310(), request);  @2a207464c:crates/ryo/languages/python/benchmarks/linters/ruff/engine_test/authored_queries_test.rs:99
```

No benchmark reaches an internal name of validate; all go through the SDK's free function or the command line.
What they write changes only through decision 5's re-export (field and variant names), never through this crate's call.

## 9. Checks

IMPORTS: relations, operators, ryoql, plan, language, measure

CROSSED: per request

- Directions: inbound may import domain and outbound; relations, operators, ryoql and plan are domain, language is
  outbound (its `LanguagePort`, decision 1). No application import, no other inbound crate. Outside crates: `thiserror`
  (as today).
- No layout word in any signature: no table, column, row or cell type appears.
- Crossing: `validate` once per request; inside it, `check`, `kind_vocabularies`, `judge` and at most one `locate`, each
  once per request. Never per file, step, row or cell. `dyn` only on the three ports, each crossed once per query (form
  C). No table import: `Uncompilable`'s span is built as ryoql's `QuerySpan` and converted by ryoql (needs ryoql to list
  `QuerySpan`'s fields and `ByteOffset`).
- Review criteria applied: 2 (one path: validate lowers nothing; the plan judges), 3 (6 items), 6 (one `ValidateReport`
  in the core; the SDK re-exports it, decision 5), 7 (byte identity: decision 2 states its one change; decision 6 the
  re-export's), 12 (`From` for the refusal conversion, `std::error::Error` on the error).

## 10. Decisions for the owner              (each: the example from the code; why; what we get; my recommendation)

1. **The language port stays (review B, "Language port").** Example: validate calls one of `LanguagePort`'s ten
   methods, `self.language.kind_vocabularies()` (tip use case line 51), on every call. Why: contracts are not dropped
   for having one caller. What we get: main's shape, one more import (outbound/language), the language fake in the
   restated tests. **Settled: `ValidatePorts.language: Arc<dyn LanguagePort>`.**
2. **What `Uncompilable` means now.** Example: main builds it when the compiler refuses a correct query (use case line
   63); the tip never builds it, a lowering refusal leaves as `Refused` with a 0..0 span (typecheck use case line 144),
   yet the SDK (`schemas.rs:229`) and the command line (`remedy.rs:65`) still map it. Why: a designed variant with no
   producer is hollow; dropping it is the owner's call. What we get by filling it from plan's `Unplanned`/`MissingEmit`:
   main's meaning back; one stated byte change at the SDK, the span of such a refusal becomes the whole text (`fn
   invalid`, "it is wrong as a whole, so the span is the text"), proved by a new oracle row. **Recommend: fill it, with
   the row.** (The other way: keep the tip's bytes and delete the variant from three crates.) Accepted (owner: accept
   all picks for now): `Uncompilable` is built again from the plan's refusals, with the whole text as its place, plus a
   new oracle case.
3. **Lint's refused-rule wording goes through lint's `RefusalPort`.** Example: the lint session calls validate to word
   a rule the executor refused (`entry.rs:200`). Why: once the session is `inbound/lint`, it may not import
   `inbound/validate`; calling ryoql and plan itself would be a second validate. What we get: lint asks its
   `RefusalPort` during the run, only for a rule lowering refused; the SDK edge implements that port over validate,
   and the command line over its own composition for `query run`. A lint load only lowers each rule and runs no typed
   check; `ryo query validate` always runs the full check (owner D3: a lint load only lowers; the typed checks run only
   to word a refusal). **Settled: the lint sheet confirms it (`RefusalPort`, `LintError::Rule`).**
4. **The report's operator words.** Example: the oracle's accepted SIM201 row reports `OperatorName("join")`, while
   the plan crate lowers a join into `Select` sources, so a name read from the plan has no `Join`. Why:
   `ValidateReport.operators` lists what the query writes (ryoql's `operators_used` over the written program), and
   without a written `join` the report changes. **Settled by the review: operators keeps `OperatorName::Join` as a
   written name with no kernel. The report keeps the written operator words, through `OperatorCatalog::word`, not the
   bytes: `OperatorName` is a fieldless enum, so the report prints `Join` where build 139 printed
   `OperatorName("join")`, and the oracle's 2 accepted rows are translated, proved equal by word
   (validate_contract.rs:101, :137-138).**
5. **The SDK's second family of validate types: the SDK re-exports this crate's (review B, "SDK wins").** Example: the
   SDK defines its own `StepCount` and `ValidateReport` (`sdk/src/resources/query/validate/types.rs:10,15`),
   `ValidateRequest`, a six-variant `ValidateError`, and 318 lines of `schemas.rs` mapping core's to its own. Why: one
   definition per concept (criterion 6). The SDK sheet's decision 1 agrees:
   `ryo::query::{ValidateRequest, ValidateReport, ValidateError}` re-export this crate's types and `StepCount`
   re-exports operators'; the 318 lines of mapping go. Cost: Tastemaker's matched `UnknownRelation` becomes
   `ValidateError::Refused { error }` and its `Catalog` arm goes, as no catalog refusal has a producer (sdk sheet
   section 8). **Recommend: re-export.** Accepted
   (owner: accept all picks for now): the SDK re-exports this crate's types; each old answer is proved equal in meaning
   (kind, message, span, origin) by the oracle's generator.
6. **Byte identity of `ryo::query::validate` under decision 5.** Example: the oracle row for `declarations-prose`
   `#replace8` prints today ``ERR Invalid { span: QuerySpan { start: ByteOffset(34), end: ByteOffset(66) }, message: "no
   column named `zzz` here" }`` (validate_contract.rs:119); with the SDK re-exporting this crate's error it prints
   `ERR Refused { error: RefusedQuery { kind: Invalid, message: RefusalMessage(..), span: .., origin: .. } }`. Two meanings
   move too: the SDK hid an origin at `<query>` with no trace (schemas.rs:207-222), and printed an unlocated
   `UnknownKind` or `Uncompilable` as `Invalid` over the whole text (schemas.rs:229-260). Why: review criterion 7 asks
   byte identity; one definition per concept (criterion 6) asks the re-export; both cannot hold for the 29 refusal rows.
   What we get: (a) re-export, and the oracle's generator translates each old row to its new form and proves the kind,
   message, span and origin equal (the `<query>` origin now shown, the whole-text span now `Uncompilable`'s own), or (b)
   keep the SDK's 318 lines as its presentation, bytes kept, a second error family kept. **Recommend (a): the gate is
   semantic identity row for row, checked by the generator, not by eye.** Accepted (owner: accept all picks for now):
   semantic identity row for row, checked by the generator (message, span and origin equal).
7. **A request with observations.** Example: the Ruff benchmark validates RUF100 with python linked and its
   observation given (authored_queries_test.rs:71-99); build 139 skipped the kind check for it and counted the older
   checks' steps (typecheck use_case.rs:141-160). What we get: validate hands it to `judge` as any request, with the
   linked vocabularies; `judge` runs no kind check for it and answers its own step count (domain/plan REQ-PLAN-8 and
   section 10 row 11). **Made: a reading of the code (the kind skip is build 139's; the count follows ryoql decision
   1, Settled).**
8. **`PlanError::UnplannedPack` in validate's match.** Example: plan lists a fifth variant for an observing rule's
   pack, made only by `lower`. What we get: mapped as `Unplanned`, to `Uncompilable` over the whole root text; `judge`
   never answers it. **Made: structure (the match over `PlanError` is exhaustive).**
9. **When the kinds are asked.** Example: `typecheck_kinds(asked, &self.language.kind_vocabularies())` (tip use case
   line 51) asks the kinds before any check, on every call. What we get: the same order, so the crossings and answers
   are build 139's. **Made: a reading of the code.**

## 11. Not checked

- `HostedRelation`, `RelationName` and `KindVocabularies` are defined by the relations listing and named by this
  listing, ryoql's, plan's and language's as `ryo_relations::..`; check-types.py's "defined nowhere" pass checks all
  three.
- `OperatorName::Join` (decision 4) and operators' `StepCount(pub u64)` (review B3) are on their listings. Needs
  edges/cli: `query validate` composes `new(ValidatePorts { check: Arc::new(factory::ryoql(..)), judge:
  Arc::new(factory::plan(..)), language, instruments })` (the cli sheet composes it so; `fit.rs` `composed` compiles
  it).
- Whether ryoql's `CheckedQuery.reads`/`.operators` equal the tip's `relations_read`/`operators_used` over the linked
  program in order and duplicates (the report says "each once"); re-read: build 139 computes both over the linked
  program (`link_with_observations`, typecheck use_case.rs:84) in step order, each name once at its first use
  (`contains` before `push`: `relations_read`
  `@2a207464c:crates/ryo/crates/query_language/src/domain/syntax/service.rs:286` to :318, `operators_used` :336-353),
  and the report maps them to names (use_case.rs:162-169); ryoql's `syntax/service.rs` takes those functions (its moves
  row), so `CheckedQuery.reads`/`.operators` are they, in the same order.
- `QueryView` from plan's `KindWord`: `KindWord(pub Box<str>)` (relations) and `QueryView<'a>(pub &'a str)` (ryoql),
  so `QueryView(&word.0)`; compiled in `fit.rs` (`moved_validate`).
- The SDK's `schemas.rs` mapping line by line (318 lines; lines 140-260 read for B2 and decision 6), and whether
  decision 2 changes any of the 31 oracle rows (none of them is a plan refusal by its text). Read: `schemas.rs` (318
  lines at 2a207464c) holds `RyoQlQuery` from text (:33), the module source and catalog (:52, :73), the host
  declarations (:131), the refusal mirror (`invalid` :154, span :178, `refused` :189, `located` :207,
  `From<ValidateErrorSchema>` :225), the report (:274) and the request, error and report conversions (:294-318); with
  sdk decision 1 the mirror goes and the host and query conversions stay. Decision 2 changes none of the 31 answers:
  none of the 29 refusals is a plan refusal by its text (at least 16 carry texts of the older lowering, which plan's
  `judge` answers as `PlanError::Refused`, mapped to `Refused`), and the 2 accepted rows were lowered with their steps,
  284 and 2 (`@2a207464c:crates/ryo/crates/sdk/tests/validate_contract.rs:137` and :138).
- The cost of a validate call and of rebuilding its composition per SDK call: not measured.
- Tastemaker specs or templates that might name `ryo_core::inbound::use_cases::validate` paths outside
  `crates/ryo/tastemaker.toml`: searched: no file under `crates/tastemaker` names that path at 2a207464c (`git grep -l`:
  10 files, all in the command line and the SDK; Tastemaker's `ValidateUseCase` is its own `tastemaker_core` one).
- Build 133: not read for this crate (main and the tip carry the same contract): build 133's validate use case equals
  main's: `git diff --shortstat` to the tip of `core/src/inbound/use_cases/validate` is the same from f0219b3b3 and from
  f4ae3bd802 (4 files, +22 -531).

## Reconciled with the other crates

Applied to this crate from the other crates' "Needs other crates" lists; the lines above agree with it.

- ryoql lists `RyoQlQuery::root` (item 1). The row `validate_accepts_each_operator_example` moved to
  edges/sdk/tests.tsv, its owner (item 2). edges/cli's sheet composes `ValidateUseCaseImpl::new(ValidatePorts { check,
  judge, language, instruments })` (item 3).

## Profiling (spec.md section 9; PATTERN.md section 9)

Takes the kit: `ValidateUseCaseImpl::new` (api.txt). Points: one `<Crate>Point` enum on the listing with `From<..> for
PointName`:

- `validate.validate` (`Validate`)
- `validate.validate.kinds` (`Kinds`)
- `validate.validate.check` (`Check`)
- `validate.validate.judge` (`Judge`)
- `validate.validate.locate` (`Locate`)

No point here (one line per place: per cell, per row, per element or per token; measured out of process by crate):

- tokens and grammar inside the check: none: per-token

Swappable parts injected through `new`: the check adapter over ryoql; the judge adapter over plan; the language port.
