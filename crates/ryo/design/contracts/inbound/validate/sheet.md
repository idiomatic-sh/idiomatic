# inbound/validate

Revisions: MAIN = f4ae3bd802 (release 0.2.0, live). TIP = 2a207464c (perf branch, build 139). Read only through
`git -C /workspaces/idiomatic-public-benchmark show|grep|ls-tree|log`. Every quote is one line, two spaces,
`@rev:path:line`. Short paths below: `core/` = `crates/ryo/crates/core/src/`, `C/` = `crates/ryo/crates/`.

## 1. Owns

The verdict on one RyoQL query. The verdict is `ValidateReport` (relations read, operators used, the judge’s typed or
runnable step count) or `ValidateError` (why the query is not valid against ryo's relations, the host's relations or
the linked languages' kinds).
 It does not read text (ryoql), lower or judge the plan (plan), or know a language (it asks the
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
/// Main's step count, a usize in values; it becomes operators' `StepCount (u64)`.
pub struct StepCount(pub usize);  @f4ae3bd802:crates/ryo/crates/values/src/domain/descriptions/types.rs:174
```

`ValidateRequest { observations, text: QueryBundle, hosted: Vec<HostedRelation> }`; `ValidateError::{Refused { error:
RefusedQuery }, Uncompilable { error: RefusedQuery }, UnknownKind { reason: String, origin: Option<QueryOrigin> }}`;
`ValidateReport { relations: Vec<RelationName>, operators: Vec<OperatorName>, steps: StepCount }`.

**Implementor.** One, `ValidateUseCaseImpl`, over two ports:

```text
/// Main's implementor over two ports; replaced by `ValidateUseCaseImpl<E>` over `ValidatePorts`.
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
/// Build 139's oracle test over the first 30 recorded answers; it moves to the benchmark tool as external integration evidence.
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

The listing is `api.txt` beside this sheet: 11 public types, traits and free factories across 38 public lines.
The claim it starts from, ("`ValidateUseCase` [exists] ... composes ryoql's `check`, plan's `lower` and
`unknown_kind`, with the languages' kind vocabularies handed in"), holds for the trait; two corrections: it composes
plan's **`judge`** (the plan sheet folds lower-then-kind-check into that one call, its decision 3), and ryoql's
**`locate`** for the place of an unknown kind.

### 5a. The call (main, unchanged)

`ValidateUseCase::validate(&self, ValidateRequest) -> Result<ValidateReport, ValidateError>` is main's and the tip's,
word for word. Kept because it already is the smallest surface: one call, per request.

### 5b. The types

- ValidateRequest carries text, hosted relations, observations and explicit named relation schemas. It remains the
  SDK’s use-case input. QueryRequest carries the ordered named schemas to the checker. Request, report and error derive
  `Clone`, `Debug`, `PartialEq` and `Eq`. Display writes the inner text and, for a named source or
  nonempty trace, appends " in query source `{source}` at byte {offset}" exactly once using origin.span.start.
  Unlocated and anonymous roots with empty trace print only the inner text. CLI renders the core diagnostic.
- `ValidateReport` moves here from values with its fields verbatim; the plan sheet sends it here (its decision 3: "the
  report ... is assembled by inbound/validate"). `steps` is `ryo_operators::StepCount`, which leaves values for
  domain/operators (plan's `JudgedQuery.steps` names it there; domain/plan/api.txt:90); review B3 makes it one type of
  width `u64` (execute's counts use it too), where values' was `usize`. The number printed is the same; a caller that
  did arithmetic with `usize` converts.
- `ValidateError` keeps main's three variants. `Refused` is filled from ryoql's `CheckError` through ryoql's drafted
  `From<CheckError> for RefusedQuery` (today's free fn `refused`). `UnknownKind { reason, origin, span }`: `reason` is
  the
  Display of plan's `PlanError::UnknownKind` (today `unknown_message`), `origin` is ryoql's `locate`. `origin` is
  ryoql's `Attribution`, the type `RefusedQuery.origin` already uses, so each case is named: `Located(QueryOrigin)`
  when the linked program compares the word with `kind` exactly once and that step has an origin, in a module or in
  the root (every root step gets a root origin, rooting/service.rs:94-112; the origin's span is the comparison's,
  location.rs:41-46); `Unlocated` when it is compared nowhere or more than once (the tip's `located` answers `None`).
  ryoql's `locate` answers `Attribution` on its listing, so validate passes it through. `Uncompilable` is filled again,
  from plan’s `Unplanned` and `MissingEmit` (decision 2), and `UnplannedPack`, which `judge` never answers
  (decision 8). For a named or traced unknown kind use origin.span, otherwise 0..root byte length. Its `RefusedQuery`
  is made by
  ryoql's `From<CheckError>` from `CheckError::Invalid { span: QuerySpan { 0..root text length }, message: <PlanError
  Display> }`. Admission keeps its own step span and origin. QuerySpan retains usize offsets through RefusedQuery,
  including the whole root length:

```text
/// the fn `invalid` at build 139 (schemas.rs:154): the whole-text refusal this crate takes over.
fn invalid(text: &str, message: String) -> ValidateError {  @2a207464c:crates/ryo/crates/sdk/src/resources/query/validate/schemas.rs:154
```

### 5c. What the implementation does (one path; nothing else lowers or checks)

```text
kinds = language.kind_vocabularies()                                          (first, on every call, as use_case.rs:51)
whole = QuerySpan from zero to the root byte length, both ByteOffset::from(usize)
named = merge explicit declarations and each connections() walk’s named_declarations() in registration order
        preserve column names and kinds, forward every schema; Check resolves requested names after parsing and linking
check.check(QueryRequest { text, hosted, observations, named }) -> CheckedQuery or Refused
judge.judge(&checked, &kinds) -> JudgedQuery or PlanError
on Refused(e) -> Refused { error: e.into() }
on UnknownKind(u) -> effective span from named/traced origin, otherwise whole; retain origin separately
                  -> UnknownKind with the plan’s text and check.locate(&checked, QueryView::from(u.word.as_ref()))
on Admission -> Uncompilable preserving original step span, origin and fault
on Unplanned, MissingEmit, UnplannedPack -> Uncompilable over whole, with the plan’s text
success: move check.summary(&checked).relations and .operators from one summary into the report with judged.steps
```

With observations, propagate the deferred typed error or count the typed checked steps; otherwise count runnable steps.
Forward explicit schemas first, then linked declarations in registration order. A named read uses the first match.
Kinds are asked first on every query. Judge skips the kind check with observations. Typed faults precede plan faults.

### 5d. How it is built (changed)

The edge hands a ValidateEnv to ValidateUseCaseImpl::new. Its ValidatePorts<C,J,L,I> contains the concrete check
and judge adapters, Arc<L> and the kit. Both adapter factories take the wrapped service and an injected kit.
Check, Locate, Summary and Judge measure only their adapter method; Kinds and Validate belong to the use case.

### 5e. What stops being public, and the counts

Listed in api.txt `# NO LONGER PUBLIC`: both `new` signatures, values' `ValidateReport` (moved) and `StepCount` (to
domain/operators), and what validate called that its neighbours' sheets retire (`typecheck_kinds`, `refused`, main's
`QueryLanguagePort`, main's `kind_refusal`).

| Side | Public items (+ methods, variants) | Where |
|---|---|---|
| main | 7 (+1, 3) | core 5, values 2 |
| tip | 7 (+1, 3; `Uncompilable` never built) | core 5, values 2 |
| drafted | 11 (38 public lines: 10 USE CASES, 6 PORTS, 22 FACTORIES) | this crate: the use case, its request, report and error; the two ports; the service, its environment trait, its ports struct and the two adapter factories; `StepCount` to domain/operators |

### 5t. Tastemaker

Every line obeys the rules of tm-entries.md section 5.14 that reach this crate (`crate-validate`, `nu-hex-validate`, the
`sdk` entry's re-exports, `idiomatic-rust`; tm-entries.md): rows V25, V51 FIXED and the error line the owner's rule
adds.

- **Full path** (`import-directions`, V25): `ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase`,
  `ryo_validate::inbound::use_cases::validate::use_case::ValidateUseCaseImpl`.
- **Form B.** ValidateEnv supplies the four statically dispatched dependencies.
- `UnknownKind.reason: ryo_ryoql::RefusalMessage` (errors too, owner).

**Files.**

```text
├── Cargo.toml                          # the manifest of item 1
├── src/                                # the library's source
│   ├── lib.rs                          # modules and public re-exports
│   ├── cases.rs                        # the private validate case runner (#[cfg(test)])
│   ├── inbound.rs                      # mod lines only
│   ├── inbound/                        # the use case the crate offers
│   │   ├── use_cases.rs                # pub mod validate;
│   │   └── use_cases/                  # one folder per use case
│   │       ├── validate.rs             # mod lines only
│   │       └── validate/              # the validate use case
│   │           ├── interface.rs        # ValidateUseCase
│   │           ├── use_case.rs         # ValidateUseCaseImpl, ValidatePorts
│   │           ├── constants.rs        # four typed verdict outcomes
│   │           ├── types.rs            # ValidateRequest, ValidateReport, ValidatePoint
│   │           ├── errors.rs           # ValidateError
│   │           └── use_case_test.rs    # the restated verdict tests over the fakes
│   ├── outbound.rs                     # pub mod check; pub mod judge;
│   └── outbound/                       # the ports the crate needs, each with its adapter
│       ├── check.rs                    # mod lines only
│       ├── check/                      # the check port and its RyoQL adapter
│       │   ├── interface.rs            # CheckPort
│       │   ├── factory.rs              # ryoql(C, I)
│       │   ├── adapters.rs             # mod lines only
│       │   ├── adapters/               # one folder per adapter
│       │       ├── ryoql.rs            # mod lines only
│       │   │   └── ryoql/              # the adapter over RyoQL's check
│       │           ├── adapter.rs      # CheckRyoqlAdapter, passes Check::check and Check::locate through
│       │           └── adapter_test.rs # direct adapter forwarding tests
│       ├── judge.rs                    # mod lines only
│       └── judge/                      # the judge port and its plan adapter
│           ├── interface.rs            # JudgePort
│           ├── factory.rs              # plan(L, I)
│           ├── adapters.rs             # mod lines only
│           ├── adapters/               # one folder per adapter
│               ├── plan.rs             # mod lines only
│           │   └── plan/               # the adapter over the plan's lower
│                   ├── adapter.rs      # JudgePlanAdapter, passes Lower::judge through
│                   └── adapter_test.rs # direct adapter forwarding tests
```

The bench and test targets sit outside src. See the annotated target tree in brief item 1.

**Surface.** ValidatePoint stays inside validate. The two factories hide their adapters. See api.txt for all 38 public lines.

JudgePort is the result of the edge judge factory. ValidateEnv and its associated types constrain public new.
The SDK and CLI compose both factories. Their signatures keep these contracts public.
The crate has no Cargo features and exports only product code. Unit tests, point tests and benches own their mocks.

## 6. Proof it brings

- **Restated (not carried):** main's `use_case_test.rs` (3 tests, 24 rows) and `acceptance.{feature,rs}` (2 outlines, 5
  rows), deleted at fd6122c42a, come back as seam tests over fakes of `CheckPort` and `JudgePort`
  in use_case_test.rs and local ScriptedLanguage (main faked `QueryLanguagePort`,
  which is gone, and the language port, which stays; its "no language linked" rows hand a fake with empty vocabularies).
  The operator examples belong to SDK integration. Here a local check supplies each summary or refusal, and a local
  judge supplies the step count or fault. Compare ValidateReport and ValidateError directly, including both span
  endpoints and the supplied origin. An admission fault in a module retains the step range 7..12.
  Planted bugs each catches: a check refusal mapped to the wrong variant; a judge refusal swallowed; the unknown kind's
  origin dropped; `reads`/`operators` taken from the wrong program; `steps` not `JudgedQuery.steps`; a
  misclassified typed error, lost admission origin or incorrect effective span.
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
  plan's `judge` after check success for one query, so it neither needs nor blocks "once per pack"; the gains live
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
| The validate oracle (`sdk/tests/validate_contract.rs`, evidence `build/ports/stage2/validate-oracle/`) | `ryo::query::validate` | restated at `tools/benchmark/tests/validate_contract.rs` (benchmarks owns it: it reads benchmark packs, checks/leaks.py): the 29 refusals and the 2 accepted rows change form under decisions 4 and 5, proved equal in kind, message, span and origin (decision 6) and the reports by word; the benchmark-owned integration result |

```text
"query/validate",  @2a207464c:crates/ryo/cli/benches/performance/query/validate/bench.rs:6
{ tool = "performance", benchmark = "query/validate", measure = "cpu-ms", best = 0.022 },  @2a207464c:crates/ryo/.asymptote/operations/bf77391cafe13abc33089896880bbefe47a32fa08ae5c587cf7e93da3d1d3c80.lock:7
{ tool = "performance", benchmark = "query/validate", measure = "cpu-ms", best = 0.022 },  @f4ae3bd802:crates/ryo/.asymptote/operations/bf77391cafe13abc33089896880bbefe47a32fa08ae5c587cf7e93da3d1d3c80.lock:7
let answer = ryo::query::validate(&super::prepared_engine_test::python_310(), request);  @2a207464c:crates/ryo/languages/python/benchmarks/linters/ruff/engine_test/authored_queries_test.rs:99
```

No benchmark reaches an internal name of validate; all go through the SDK's free function or the command line.
What they write changes only through decision 5's re-export (field and variant names), never through this crate's call.

## 9. Checks

IMPORTS: table, relations, operators, ryoql, plan, language, instrumentation

CROSSED: per request

- Directions: inbound may import domain and outbound; relations, operators, ryoql and plan are domain, language is
  outbound (its `LanguagePort`, decision 1). No application import, no other inbound crate. Outside crates: `thiserror`
  (as today).
- No layout word in any signature: no table, column, row or cell type appears.
- Crossing: kinds and connections once, check once after collecting declarations, judge once after check success.
  UnknownKind alone asks locate. Judge success alone asks summary. The crate imports table for schema construction.
- Review criteria applied: 2 (one path: validate lowers nothing; the plan judges), 3 (6 items), 6 (one `ValidateReport`
  in the core; the SDK re-exports it, decision 5), 7 (byte identity: decision 2 states its one change; decision 6 the
  re-export's), 12 (`From` for the refusal conversion, `std::error::Error` on the error).

## 10. Decisions for the owner              (each: the example from the code; why; what we get; my recommendation)

1. **Language port (Settled).** Ask kinds first and connections once per request. Append language-named declarations
   independently of the kinds. Tests share a call log with the local scripted language.
2. **What `Uncompilable` means now.** Example: main builds it when the compiler refuses a correct query (use case line
   63); the tip never builds it, a lowering refusal leaves as `Refused` with a 0..0 span (typecheck use case line 144),
   yet the SDK (`schemas.rs:229`) and the command line (`remedy.rs:65`) still map it. Why: a designed variant with no
   producer is hollow; dropping it is the owner's call. What we get by filling it from plan’s
   `Unplanned`/`MissingEmit`:
   main's meaning back; one stated byte change at the SDK, the span of such a refusal becomes the whole text (`fn
   invalid`, "it is wrong as a whole, so the span is the text"), proved by a new oracle row. **Recommend: fill it, with
   the row.** (The other way: keep the tip's bytes and delete the variant from three crates.) Accepted (owner: accept
   all picks for now): `Uncompilable` is built again from the plan's refusals, with the whole text for
   Unplanned/MissingEmit and the original site for Admission, plus a
   new oracle case.
3. **Lint's refused-rule wording goes through lint's `RefusalPort`.** Example: the lint session calls validate to word
   a rule the executor refused (`entry.rs:200`). Why: once the session is `inbound/lint`, it may not import
   `inbound/validate`; calling ryoql and plan itself would be a second validate. Lint asks its
   `RefusalPort` during the run, only for a rule lowering refused; the SDK edge implements that port over validate,
   and the command line over its own composition for `query run`. A lint load only lowers each rule and runs no typed
   check; `ryo query validate` always runs the full check (owner D3: a lint load only lowers; the typed checks run only
   to word a refusal). **Made, reading of the code (D3).** Owner: "3. not following".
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
   section 8). The SDK Display preserves the named/traced source suffix. CLI uses the inner core diagnostic.
   **Re-export.** Accepted
   (owner: accept all picks for now): the SDK re-exports this crate’s types; each old answer is proved equal in meaning
   (kind, message, span, origin) by the oracle's generator.

6. **Oracle representation (Accepted).** Compare all 29 refusals by kind, message, query-sized span and origin,
   including the module source, offset and trace. Compare the two accepted reports by ordered relations, written
   operator words through the SDK and step count. The SDK Display cases exercise the source suffix separately.

7. **A request with observations (Made, reading of the code).** With observations, propagate the deferred typed error
   or count the typed checked steps; otherwise count runnable steps.
   Build 139 typecheck/use_case.rs:141–160 skips the kind check here.

8. **`PlanError::UnplannedPack` in validate's match.** Example: plan lists a fifth variant for an observing rule's
   pack, made only by `lower`. What we get: mapped as `Unplanned`, to `Uncompilable` over the whole root text; `judge`
   never answers it. **Made: structure (the match over `PlanError` is exhaustive).**
9. **When the kinds are asked.** Example: `typecheck_kinds(asked, &self.language.kind_vocabularies())` (tip use case
   line 51) asks the kinds before any check, on every call. What we get: the same order, so the crossings and answers
   are build 139's. **Made: a reading of the code.**

10. **Test collaborators (Accepted, D8).** Owner: "Every single crate needs to be self-contained."
    Validate tests its adapters with local Check, Lower, LanguagePort and Instruments implementations.
    Validate keeps all test cases and helpers private. It consumes only production interfaces.

## 11. Not checked

- `HostedRelation`, `RelationName` and `KindVocabularies` are defined by the relations listing and named by this
  listing, ryoql's, plan's and language's as `ryo_relations::..`; check-types.py's "defined nowhere" pass checks all
  three.
- `OperatorName::Join` (decision 4) and operators' `StepCount (u64)` (review B3) are on their listings. Needs
  edges/cli: `query validate` composes `new(ValidatePorts { check: factory::ryoql(check, kit.clone()), judge:
  factory::plan(lower, kit.clone()), language, instruments })` (the cli sheet composes it so; `tests/fit.rs` `composed`
  compiles
  it).
- On success only, summary walks the linked steps in first-use order. Include catalog and language-named reads;
  exclude ordinary hosted and observation reads. Move both vectors into the report.
- QueryView::from(word.as_ref()) borrows the unknown kind spelling.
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
- `validate.validate.summary` (`Summary`)
- `validate.validate.locate` (`Locate`)

No point here (one line per place: per cell, per row, per element or per token; measured out of process by crate):

- Walk each linked connection in registration order.
- Copy each named declaration into the request.
- Copy each column name and kind into its declaration.
- tokens and grammar inside the check: none: per-token

Swappable parts injected through `new`: the check adapter over ryoql; the judge adapter over plan; the language port.
