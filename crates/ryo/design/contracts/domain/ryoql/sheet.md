# domain/ryoql

Evidence sheet for the ryoql crate: what the code does today on main, on the perf branch (build 139) and on build 133,
and what the drafted interface (api.txt) keeps. spec.md states the crate; this sheet is the evidence behind it.

The crate has three concepts: `syntax/` (the `Syntax` port and `SyntaxService`), `parse/` (`Parse`, the lint path's
front end) and `check/` (`Check`, the front checks validate and `query run` call). There is no `describe/` concept and
no grammar description (`Syntax::grammar` and its types are not built); the crate-private grammar rows stay for
`grammar-lists-every-parser` and the examples test. Sections below that name `describe`, `Describe` or `Grammar` are the
record of the code, not the design. The older lowering is deleted; the typed checks are plan's (section 5p,
domain/plan/spec.md). `ObservationBindingName`, `ObservationColumn`, `ObservationName`, `RyoQlQuery`,
`QueryModuleCatalog` and `CatalogContent` are defined here; the front checks read operator words through
`ryo_operators::OperatorCatalog::find`/`word` on the catalog `CheckEnv::Operators` hands in, and `ParameterName` is
operators'. The changes other sheets needed are applied
on those sheets.

## 1. Owns

RyoQL text in, checked query out. One thing: reading RyoQL, whose steps are the syntax, the parse and the front
checks (names, links, declarations, parameter types: refusals a person reads, with their place in the text). It does
not own lowering to the plan, the step count of the plan that runs, or
the check of a kind word against the linked languages; at the tip it holds all three, and that is where it is drawn
wrong (section 4, decisions 1 and 2).

Revisions: MAIN = f4ae3bd802, TIP = 2a207464c, B133 = f0219b3b3. Q = `crates/ryo/crates/query_language/src`.
Lines "without tests" exclude `*_test.rs`, `*_test/`, `tests/`, `fixtures`, `cases.rs`; counted with `git show | wc -l`.

## 2. On main (f4ae3bd802)

**Where.** The crate `query_language` (package `idiomatic-sh-ryo-query_language`, library `ryo_query_language`):
282 `.rs` files, 31,409 lines with tests, 15,553 without. 112 `#[test]`, 5 scenarios in 3 features
(compile 2, describe 1, typecheck 2), 438 `CaseName(` rows (198 of them in `compile`'s seam suite). Its Cargo
description says what it was:
`description = "RyoQL parsing and planning for source queries"  @f4ae3bd802:crates/ryo/crates/query_language/Cargo.toml:9`.
On main this crate **was the planner**: there is no `finish_plans` module and no `plan_lowering` anywhere on main
(`git ls-tree` finds neither). The lowering was this crate's `domain/assembling` plus 13 optimizer passes
(capture_pushing, cutting, distinctness, fusing, inlining, lineage, narrowing, pruning, pushing, regrouping,
selection_pushing, walking, widths: 8,503 lines with tests, 4,814 without), behind `CompileUseCase`, producing
`pub struct Plan {  @f4ae3bd802:crates/ryo/crates/values/src/domain/plans/types.rs:23`.

**Public items: 21, plus 8 trait methods** (`lib.rs` keeps the domain private:
`mod domain;  @f4ae3bd802:crates/ryo/crates/query_language/src/lib.rs:7`).
The five traits, verbatim:

```text
/// Main's compile use case: turned a query into main's old plan; its job is plan's now, so ryoql keeps none of it.
pub trait CompileUseCase: Send + Sync {  @f4ae3bd802:crates/ryo/crates/query_language/src/inbound/use_cases/compile/interface.rs:8
/// Compiled one query request into a report or a compile error; the planner ryoql no longer is.
fn compile(&self, request: QueryRequest) -> Result<CompileReport, CompileError>;  @f4ae3bd802:crates/ryo/crates/query_language/src/inbound/use_cases/compile/interface.rs:14
/// Main's validate entry: checked a query and reported its steps; ryoql keeps only the checking half, as `Check`.
pub trait TypecheckUseCase: Send + Sync {  @f4ae3bd802:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/interface.rs:8
/// Checked a query and answered a validate report (steps, headings); the report moves to plan, the checks stay here.
fn typecheck(&self, request: QueryRequest) -> Result<ValidateReport, TypecheckError>;  @f4ae3bd802:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/interface.rs:15
/// Main's describe use case: answered the grammar description; dropped, so ryoql has no describe concept.
pub trait DescribeUseCase: Send + Sync {  @f4ae3bd802:crates/ryo/crates/query_language/src/inbound/use_cases/describe/interface.rs:7
/// Answered the grammar as a report that could not fail; dropped with the describe capability.
fn describe(&self) -> Result<DescribeReport, DescribeError>;  @f4ae3bd802:crates/ryo/crates/query_language/src/inbound/use_cases/describe/interface.rs:13
/// Main's parser port: RyoQL text to a written program; it becomes ryoql's `Syntax` port.
pub trait SyntaxPort: Send + Sync {  @f4ae3bd802:crates/ryo/crates/query_language/src/outbound/syntax/interface.rs:9
/// Read one query text into a written program, or a placed syntax error; kept as `Syntax::read`.
fn read(&self, text: QueryView<'_>) -> Result<WrittenProgram, SyntaxError>;  @f4ae3bd802:crates/ryo/crates/query_language/src/outbound/syntax/interface.rs:15
/// Read a query's root and its modules together; kept as `Syntax::read_bundle`.
fn read_bundle(&self, bundle: &QueryBundle) -> Result<ParsedQueryBundle, SyntaxError>;  @f4ae3bd802:crates/ryo/crates/query_language/src/outbound/syntax/interface.rs:22
/// Read only a query's root when its modules were already parsed; kept as `Syntax::read_root` for `check_parsed`.
fn read_root(&self, bundle: &QueryBundle) -> Result<WrittenProgram, SyntaxError>;  @f4ae3bd802:crates/ryo/crates/query_language/src/outbound/syntax/interface.rs:30
/// Answered the grammar description for describe; dropped, while the grammar rows stay crate-private.
fn grammar(&self) -> Grammar;  @f4ae3bd802:crates/ryo/crates/query_language/src/outbound/syntax/interface.rs:33
/// Main's relation catalog port: listed the relations a query may read; removed, ryoql reads relations' `Catalog`.
pub trait CatalogPort: Send + Sync {  @f4ae3bd802:crates/ryo/crates/query_language/src/outbound/catalog/interface.rs:7
/// Answered every relation or a catalog error; relations' catalog cannot fail, so the error goes too.
fn relations(&self) -> Result<Relations, CatalogError>;  @f4ae3bd802:crates/ryo/crates/query_language/src/outbound/catalog/interface.rs:13
```

The other 13: `CompileReport` (
`pub plan: Plan,  @f4ae3bd802:crates/ryo/crates/query_language/src/inbound/use_cases/compile/types.rs:12`),
`CompileError`,
`TypecheckError` (
`pub enum TypecheckError {  @f4ae3bd802:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/errors.rs:7`,
seven variants),
`DescribeReport`, `DescribeError`, `Relations`, `CatalogError`, `SyntaxError`, three `*UseCaseImpl` with their `new`,
and the two factories
`pub fn winnow() -> impl crate::outbound::syntax::interface::SyntaxPort {  @f4ae3bd802:crates/ryo/crates/query_language/src/outbound/syntax/factory.rs:8`
and
`pub fn language() -> impl crate::outbound::catalog::interface::CatalogPort {  @f4ae3bd802:crates/ryo/crates/query_language/src/outbound/catalog/factory.rs:8`.
Plus 24 items behind the `fixtures` feature (test support, "not a public API" by its Cargo comment).

**Implementors.** One each: `CompileUseCaseImpl`, `TypecheckUseCaseImpl`, `DescribeUseCaseImpl`, the winnow adapter, the
catalog adapter (fakes behind `fixtures`). Both checks read the same front: `read_bundle` (or `read_root` when the
session's modules are given:
`let (root, modules) = if request.modules.0.is_empty() {  @f4ae3bd802:crates/ryo/crates/query_language/src/inbound/use_cases/compile/use_case.rs:43`),
links, validates, then
lowers; `typecheck` counted the steps of the very plan that ran:
`steps: StepCount(plan.steps.len()),  @f4ae3bd802:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/use_case.rs:115`.

**Callers** (files naming `ryo_query_language::` outside the crate). Production: sdk 6 (`lint/composition.rs`,
`query/{run,validate,describe}/composition.rs`, `describe/{entry,schemas}.rs`), execution 3 (its
`outbound/query_language` adapter, types, factory), cli 2 (`query/{run,validate}/composition.rs`). Tests: execution 9,
core 4, cli 2. The planner was reached through execution's port:
`pub trait QueryLanguagePort: Send + Sync {  @f4ae3bd802:crates/ryo/crates/execution/src/outbound/query_language/interface.rs:11`
(`validate`, `compile`, `compile_parsed`), and the kind check lived in `execution`'s metadata use case, over the old
plan, called from core's validate after a second compile:
`.compile(&request.text, &request.hosted, &request.observations)  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:61`.

**Proof.** 112 `#[test]`: compile 44 (its seam suite: 22 sub-suites, 198 case rows), the 13 optimizer passes 23,
typecheck 3, describe 1, syntax 3, catalog 3, the rest one case-table harness per domain module. 5 scenarios.
`benches/performance.rs` is an empty divan main (8 lines).

**Tastemaker** (`crates/ryo/tastemaker.toml` at main): line 23 (internal-package allowlist: language, relations,
values), 78 (`grammar-lists-every-parser` over the winnow adapter), 79 (`relation-columns-by-name`), 129
(`crate-query-language`), 190 (`nu-hex-query-language`, nothing exposed).

## 3. On the perf branch (2a207464c)

**Where.** Same crate, 197 `.rs` files, 20,838 lines with tests, 14,188 without (the plan's 14,184 differs by my
filter). 51 `#[test]`, 3 scenarios (describe 1, typecheck 2), 180 case rows. The Cargo description now says
"RyoQL parsing, checking and lowering to the plans the executor runs". Three different things live here:

| Part | Modules (without tests) | Lines |
|---|---|---|
| the front: read, link, validate | `outbound/syntax` 1,634, `outbound/catalog` 79, `domain/{expanding, binding, checking, linking, remapping, rooting, validation, observation_inputs, syntax}` 2,991 | 4,704 |
| **the older lowering** (main's lowering without its optimizer) | `domain/{assembling, calling, combining, comparing, idioms, iterating, joining, lowering, planning, refusing, rendering, reshaping, resolving, rewriting, selecting, spanning, substituting, traversing}` (18) | 5,625 |
| the plan's lowering (from build 133's `engine`) and the kind check | `domain/plan_lowering` 2,951, `domain/kind_check` 197 | 3,148 |
| the use cases | `typecheck` 538 (with `keeper.rs` 63), `describe` 115 | 653 |

**Public items: 41, plus 10 trait methods.** The domain was opened:
`pub mod domain;  @2a207464c:crates/ryo/crates/query_language/src/lib.rs:7`,
`pub mod kind_check;  @2a207464c:crates/ryo/crates/query_language/src/domain.rs:15`,
`pub mod plan_lowering;  @2a207464c:crates/ryo/crates/query_language/src/domain.rs:16` (17 items in
plan_lowering, 6 in kind_check). The four traits:

```text
/// Build 139's validate entry: checks, then lowers through the running plan; ryoql keeps only the checks.
pub trait TypecheckUseCase: Send + Sync {  @2a207464c:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/interface.rs:9
/// Checked and lowered a query to count its steps; the counting needs the plan, so it moves to plan.
fn typecheck(&self, request: QueryRequest) -> Result<ValidateReport, TypecheckError>;  @2a207464c:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/interface.rs:16
/// The same report checked against the linked languages' kinds; the kind check moves to plan.
fn typecheck_kinds(&self, request: QueryRequest, kinds: &KindVocabularies) -> Result<ValidateReport, TypecheckError>;  @2a207464c:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/interface.rs:23
/// The front checks alone, answering `Checked`; it becomes `Check::check`, answering `CheckedQuery`.
fn check(&self, request: QueryRequest) -> Result<Checked, TypecheckError>;  @2a207464c:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/interface.rs:30
/// Build 139's describe use case; dropped, so it has no successor in ryoql.
pub trait DescribeUseCase: Send + Sync {  @2a207464c:crates/ryo/crates/query_language/src/inbound/use_cases/describe/interface.rs:7
/// Build 139's parser port, `read_fragment` added; it becomes ryoql's `Syntax`.
pub trait SyntaxPort: Send + Sync {  @2a207464c:crates/ryo/crates/query_language/src/outbound/syntax/interface.rs:9
/// Read one module text named by its id; the lint path reads each module once through it (perf row 8).
fn read_fragment(  @2a207464c:crates/ryo/crates/query_language/src/outbound/syntax/interface.rs:29
/// Build 139's catalog port with one adapter over relations; removed in favour of relations' `Catalog`.
pub trait CatalogPort: Send + Sync {  @2a207464c:crates/ryo/crates/query_language/src/outbound/catalog/interface.rs:7
```

(`read`, `read_bundle`, `read_root`, `grammar`, `relations`, `describe` unchanged from main, at
`syntax/interface.rs:15,22,41,44`.) Also public:
`pub enum Checked {  @2a207464c:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/types.rs:7`
and
`pub fn refused(mut error: TypecheckError) -> ryo_values::domain::program::types::RefusedQuery {  @2a207464c:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/service.rs:89`.

**What each method really does** (this decides the cut):

- `typecheck` is `typecheck_kinds` with no languages:
  `self.typecheck_kinds(request, &KindVocabularies(Vec::new()))  @2a207464c:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/use_case.rs:136`.
- `typecheck_kinds` runs the checks, then **lowers through the plan that runs** to count its steps and refuse what
  it refuses, then runs the kind check over that plan:
  `let (plan, steps) = keeper::lowered_plan(root, modules)  @2a207464c:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/use_case.rs:143`,
  `&& let Some(word) = unknown_word(&plan, kinds)  @2a207464c:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/use_case.rs:148`,
  with
  `use crate::domain::plan_lowering::service::{lowered, mark_through};  @2a207464c:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/keeper.rs:4`.
  So both validate-report methods need the plan, not only the second (the plan's first draft says only the second).
- `check` runs only the checks and stops:
  `self.checked(&request).map(|(checked, ..)| checked)  @2a207464c:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/use_case.rs:176`.
  `checked` builds four things and `check` keeps one:
  `) -> Result<(Checked, WrittenProgram, ParsedModules, WrittenProgram), TypecheckError> {  @2a207464c:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/use_case.rs:67`.
  Its outcome comes from the older lowering:
  `let checked = match lower_with_observations(  @2a207464c:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/use_case.rs:120`,
  and
  `Err(error) if computed(&error) => Checked::Deferred(unresolved(error)),  @2a207464c:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/use_case.rs:127`
  (a computed column the older lowering cannot follow; the plan judges it).

**Callers** (production only; no test file outside the crate names it at the tip). executor 7:
`lower.rs` (parses with the winnow factory, lowers with `lowered`/`mark_through`/`passed`),
`check_session/query.rs` (parses fragments), `check_session/kinds.rs`
(
`use ryo_query_language::domain::kind_check::service::{asked, names_kind};  @2a207464c:crates/ryo/crates/executor/src/check_session/kinds.rs:5`),
`check_session.rs`, `check_session/shared.rs`, `replay/batch.rs`, `request_input.rs` (plan_lowering types).
sdk 5: `query/describe/{composition,entry,schemas}.rs`, `query/validate/composition.rs`, and `query/run/schemas.rs`,
the one caller of `check`, for the headings of `query run`:
`.check(ryo_values::domain::query_requests::types::QueryRequest {  @2a207464c:crates/ryo/crates/sdk/src/resources/query/run/schemas.rs:26`.
core 1: validate holds the use case and asks the kinds:
`.typecheck_kinds(asked, &self.language.kind_vocabularies())  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:51`.
cli 1: `query/validate/composition.rs`. The lint session also reaches validate, through the SDK, to word a rule the
executor refused:
`match validate(linked, ValidateRequest { query, hosted, observations: Vec::new() }) {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:200`.
So the spanned refusal a `lint` user reads comes from the older lowering, via validate.

**The lint path parses and lowers and never runs the checks.**
`pub fn parsed(texts: &PackTexts, context: RuleContext) -> PackPrograms {  @2a207464c:crates/ryo/crates/executor/src/lower.rs:26`
calls the factory itself (`let syntax = winnow();  @2a207464c:crates/ryo/crates/executor/src/lower.rs:27`, again
at `check_session/query.rs:87`) and drops a fragment it cannot read with a print:
`Err(e) => println!("unread fragment {stem}: {e}"),  @2a207464c:crates/ryo/crates/executor/src/lower.rs:35`.
That print never runs in production. Both callers hand `parsed` no fragments (again at line 134) and splice in a
catalog parsed elsewhere (again at line 140):

```text
let mut texts = PackTexts { rules: vec![(rule.into(), Some(text.into()))], fragments: Vec::new() };  @2a207464c:crates/ryo/crates/executor/src/lower.rs:93
programs.fragments = modules;  @2a207464c:crates/ryo/crates/executor/src/lower.rs:111
```

The catalog is read once per catalog per round (the cache is cleared by `finish_preparation`, line 278), and one module
that does not read refuses every query of its catalog:

```text
/// The executor's own parse of a query's module catalog, failing the catalog on one bad module; becomes `Parse::modules`.
pub fn parse_modules(&self) -> Result<ParsedModules, String> {  @2a207464c:crates/ryo/crates/executor/src/check_session/query.rs:83
.map_err(|e| format!("module {name}: {e}"))?;  @2a207464c:crates/ryo/crates/executor/src/check_session/query.rs:93
Some(sources) => self.module_catalogs.entry(sources).or_insert_with(|| group[0].0.parse_modules().map_err(Refusal::from)).clone(),  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:330
```

The lint session reaches a query's catalog only through the SDK's crate-private bundle, and keys it by the shared
map's address, so its digest is computed once per catalog (row 10):

```text
let modules = query.clone().into_bundle().modules;  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/modules.rs:21
/// The SDK's per-round key for a catalog (its address); dropped with the call cache that read it.
pub(super) fn identity(&self) -> usize { std::sync::Arc::as_ptr(&self.0) as usize }  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/modules.rs:12
```

**Three plan types** at the tip: the older lowering's
`pub struct PlanStep {  @2a207464c:crates/ryo/crates/values/src/domain/plans/types.rs:21`
(with `pub enum Operation {  @2a207464c:crates/ryo/crates/values/src/domain/plans/types.rs:30`; main's `Plan` struct is
gone and nothing outside `query_language` reads `values::plans` at the tip), the plan lowering's
`pub struct FinishPlan {  @2a207464c:crates/ryo/crates/values/src/domain/finish_plans/types.rs:33`, and the
executor's own `pub struct Plan {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:490`.

**Proof.** 51 `#[test]`: typecheck 3 (14 case rows, all through `.typecheck`, none through `.check`), describe 1,
syntax 3 (28 rows), catalog 3, plan_lowering 6 (7 rows), the front and the older lowering one harness each
(refusing 3). 3 scenarios. `benches/performance.rs` still empty.

**Tastemaker** (tip `crates/ryo/tastemaker.toml`): line 20 (allowlist now language, matching, relations, values),
70 (`fact-reads-through-lookup` over `plan_lowering/**`), 73 (`grammar-lists-every-parser`), 74
(`relation-columns-by-name`), 119 (`crate-query-language`), 180 (`nu-hex-query-language`).

## 4. What changed between them

Main has had no commit on this crate since the branch point `f4a32acb56`; everything below is the perf branch.

- **Added `read_fragment`** to `SyntaxPort` (bdd9c5fc54, "perf(lowering): reuse step dependencies and read
  pack fragments directly"): each fragment parsed once for the pack.
- **Moved in the plan lowering** from build 133's `engine` (04f8f4ec1b, +3,350 lines in this crate):
  `pub fn lowered(pack: &PackPrograms, stage: PlanningStage) -> FinishPlan {  @2a207464c:crates/ryo/crates/query_language/src/domain/plan_lowering/service.rs:25`.
- **Deleted the planner** (fd6122c42a, "one front end: the checks, then the executor's plan lowering; the
  optimizer, the compile use case, compile_rules, rule_compilation and the query-language port are deleted"; 149
  files, -16,108 in this crate). That is the ~12,000 lines gone since build 133 (33,580 -> 20,838, net -12,742):
  the 13 optimizer passes (9,229 with tests at build 133, 23 tests), the compile use case and its seam suite
  (inbound/use_cases 8,110 -> 1,071; 44 tests, 198 rows, 2 scenarios), trims to `assembling` (-121) and `planning`
  (-82); against +3,419 `plan_lowering` and +197 `kind_check`. Start-up measured 341.3 -> 317.9 ms across builds
  138-139 (plan section 10.3 row 1).
- **Added `check`, `Checked` and `keeper.rs`** (fd6122c42a), **`typecheck_kinds` and `kind_check`** (f0db2d155a,
  "the kind check once, over the plan that runs; validate and the executor both ask it"), **`located`**
  (6e8b89c94e), and **headings from the checks** (551980284c).
- **Dependencies added**: `ryo_matching` (for `names_kind`) and `hashbrown`. `ryo_language` was already there on main,
  for one import:
  `use ryo_language::domain::semantics::types::RenderContext;  @2a207464c:crates/ryo/crates/query_language/src/domain/rendering/service.rs:21`.
- **Lost that should not have been.** (1) The compile seam's proof: 44 tests, 198 case rows and 2 scenarios that
  pinned how each RyoQL construct lowers, deleted with `CompileUseCase`, while the lowering that now runs has 6 tests
  and 7 rows. (2) The closed domain: main exposed 21 items; the tip opens `domain` and exposes the plan's lowering as
  free functions the executor calls into (6 executor files name `ryo_query_language::domain`). (3) `read_root` and
  `QueryRequest.modules` lost their only reader
  (the compile use case): the "parse the modules once per session" path is dead code at the tip.
- **A recorded finding this contradicts**: CRATES-AND-CONTRACTS.md line 352 says `validate` uses neither `plan` nor
  `execute`. At the tip validate lowers through the plan's lowering on every call (keeper.rs).

## 5. The drafted public interface        (explains every line of api.txt that is changed or new)

The listing is `api.txt` beside this sheet: 43 public items plus 10 trait methods. The starting claim was plan
The plan's first draft (`ParseUseCase`, `CheckUseCase`, `DescribeUseCase`, `SyntaxPort`, `CatalogPort`, with typecheck and
typecheck_kinds moving to `inbound/validate`). Checked against the code, three corrections: both validate-report
methods need the plan, not one (section 3); they cannot go to `inbound/validate`, because the lint path reaches
validate (`entry.rs:200`) and inbound crates may not import each other, and they cannot stay in ryoql, because ryoql
sits below plan; so they go to `domain/plan` (decision 2). And `parse` cannot take the plan's `RuleContext` or return
the plan's `PackPrograms` (both are lowering inputs), and today it returns no error at all (5b).

### 5p. Domain pattern

Applied from PATTERN.md, the domain pattern and domain/plan/spec.md (its ryoql half). Every change,
with why:

- **Four concepts, one interface each.** `CheckUseCase` -> `check::interface::Check`, `ParseUseCase` ->
  `parse::interface::Parse`, `DescribeUseCase` -> `describe::interface::Describe`, `SyntaxPort` ->
  `syntax::interface::Syntax`. A domain interface is named for its directory with no kind suffix (kind-suffix 0.2.0,
  kind `concept`; V21, V37, V38); a domain crate has no port, and the syntax is not an outside system but this crate's
  own grammar, so it is a concept beside the others. Methods unchanged.
- **Services, generic.** `CheckUseCaseImpl::new(Arc<dyn SyntaxPort>, Arc<dyn CatalogPort>)` -> `CheckService<S: Syntax,
  C: ryo_relations::Catalog>::new(S, C)`; `ParseUseCaseImpl`/`DescribeUseCaseImpl` ->
  `ParseService<S>`/`DescribeService<S>` (`new(S)`); the factory `syntax::winnow()` -> `SyntaxService::new(instruments)`
  (V67: no factory; the parser looks no operator up), and `CheckService::new(syntax, catalog, operators, instruments)`:
  the front checks are where build 139 looks operators up (validation/service.rs:256-263, syntax/service.rs:280, :344;
  ledger L29). Each service carries one `impl <Interface> for <Dir>Service` line. Why: callers take an interface
  as a type parameter (static-domain-interfaces); the `dyn` was free (one call per text, section 9) but it is the one
  pattern, and no `Arc` is left in a public line.
- **`CatalogPort`, its adapter `catalog::language()`, `Relations`, `CatalogError`, `CheckError::Catalog` removed.** The
  adapter only ever answered relations' `all()` (5c); `check` reads the catalog through relations' `Catalog` interface,
  which cannot fail, so the failure variant, `RefusedKind::Catalog` and the typecheck failing-catalog row go with it.
- **The older lowering is deleted** (domain/plan/spec.md, decision 1 settled): `Checked` and its two variants
  leave; `CheckedQuery` drops `outcome` and gains `source: QuerySourceId` (the root's id: the frame plan's expansion
  places a typed refusal in) and `hosted: Vec<HostedRelation>` (plan's typing reads hosted columns, as the old Builder
  did). `steps` and `headings` are plan's `JudgedQuery`; a typed refusal is plan's `PlanError::Refused(CheckError)`,
  printed through this crate's `From<CheckError> for RefusedQuery`, so validate and `query run` keep their bytes.
- **Parameter types resolved by `check`, after validation.** `ParameterDeclaration.kind` stays the written
  `TypeName`, because a root and a fragment declaration read it against different vocabularies (syntax/constants.rs:
  221-265; checking/service.rs:73-78). `check` resolves the linked program's declarations as the tip's
  assembling/service.rs:44-52 did, refuses the first unknown one as `CheckError::Invalid` at the declaration's span with
  the older lowering's text, "no parameter type `{name}`" (`UnknownParameterType`, never wrapped): the one
  older-lowering refusal that is a front check; and it fills `CheckedQuery.parameters` from the same pass, so plan reads
  each kind without ryoql's private `parameter_kind_named`. `TypeName` and `WrittenParameter` are listed now that a
  listed type names them (moved vocabulary, unchanged).
- **`RefusedQuery.span: ryo_table::ByteSpan`**: the unqualified `Span` the line carried is relations' `Span`, which the
  relations listing now names `ryo_table::ByteSpan`.
- **Values own their checked construction** (V74, V82): `RyoQlQuery` (`TryFrom<QueryText>`, `Display`, `modules`,
  `with_modules`; error `QueryBundleError` in its `errors.rs`), `QueryModuleCatalog`, `QueryModuleSource`,
  `QuerySourceId`, `ParsedModules`, `SharedProgram` sit in `<concept>/<value>/value.rs`; concept 0.2.0 places
  `validation-at-edges` on the concept's own files, never a value's.
- **The 18 older-lowering modules leave no line here** (none was public): their 26 kept texts and `ArgumentFault`'s 25
  move verbatim to plan's `typing/errors.rs`; `plan_orders::OrderBound` and syntax/constants.rs:147-218, :284-291
  (the direction, bound and side words and three rendering constants) are left behind, their readers being the older
  lowering alone; values' `plans`, `written_rows`, `lineage` are deleted; ryoql's edge to `ryo_language`
  (`RenderContext`) goes with `rendering`, so "move RenderContext down" is no longer ryoql's. The subsections below keep
  the names they were written with; read each old name through this list.

### 5a. `Check` (changed)

```text
/// The front checks validate and `query run` call; read, link and check one query and hand on what was read.
pub trait Check: Send + Sync {  @new
/// Checks one query, parsing its modules itself; answers the checked query or a placed refusal.
fn check(&self, request: QueryRequest) -> Result<CheckedQuery, CheckError>;  @new
/// Checks one query whose modules are already parsed, reading only the root; equal to `check` for one bundle.
fn check_parsed(&self, request: QueryRequest, modules: &ParsedModules) -> Result<CheckedQuery, CheckError>;  @new
/// Finds the one place a query compares `kind` with a word, so an unknown-kind refusal can point at it.
fn locate(&self, query: &CheckedQuery, word: QueryView<'_>) -> Attribution;  @new
```

The trait is the tip's `TypecheckUseCase` renamed for the one method it keeps.

- `check` is the tip's `check` (line 30). It returns `CheckedQuery` instead of `Checked` so that plan's validate can
  lower and judge **without parsing again**: the tip already computes `root`, `modules` and the linked program (use
  case line 67) and throws three away; `reads` and `operators` are what `typecheck_kinds` computes today from the linked
  program with ryoql's own private `relations_read`/`operators_used`. `outcome` is the tip's `Checked`, unchanged.
- `parameters` and `observations`: plan's `judge` makes a placeholder for each declared parameter from its kind,
  which only ryoql can resolve (`keeper.rs:33` calls the crate-private function below), and branches on whether the
  request had observations (use case line 141), which `check` consumes. `parameters` is values::query_bindings'
  public `PlanParameter { name, kind }` with the kind the checks resolved; `observations` moves out of the request.

```text
/// Build 139's private lookup from a written type to a parameter kind; `check` calls it after validation.
pub(crate) fn parameter_kind_named(declared: &str) -> Option<ParameterType> {  @2a207464c:crates/ryo/crates/query_language/src/domain/syntax/constants.rs:221
let steps = if request.observations.is_empty() {  @2a207464c:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/use_case.rs:141
```

- `locate` is
  `pub fn located(program: &WrittenProgram, word: &str) -> Option<(QuerySpan, Placed)> {  @2a207464c:crates/ryo/crates/query_language/src/domain/kind_check/location.rs:34`:
  where a query writes a word, which only the written program knows. The rest of the kind check reads the plan and
  leaves (decision 2). The word is a `QueryView`, the crate's existing word for a piece of query text.
  It answers `Attribution` (already this crate's, `RefusedQuery.origin`), not
  `Option<QueryOrigin>`: `Located(origin)` when exactly one comparison of `kind` with the word exists in the linked
  program and its step has an origin (every root step has one: rooting/service.rs:94-112); `Unlocated` otherwise. The
  tip's "no place" cases are no comparison and more than one, and its one caller folds both into the root-wide
  refusal:
  `let origin = crate::domain::kind_check::location::located(&program, &word).and_then(|(_, origin)| origin);  @2a207464c:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/use_case.rs:150`.
  `Placed` (`pub type Placed = Option<QueryOrigin>;`) goes. Applied (reconcile): inbound/validate's
  `UnknownKind.origin` is `Attribution`.
- `CheckError` is main's `TypecheckError` verbatim, seven variants. The tip's eighth, `UnknownKind`, is produced only by
  `typecheck_kinds` and leaves with it.
- `From<CheckError> for RefusedQuery` replaces the free function `refused` (tip `service.rs:89`, called by core's
  validate and the SDK's `query run`): a conversion is `From` (review criterion 12).

### 5b. `Parse` (new): two methods, as the code does it

```text
/// The lint path's front end, handed to programs' load; parses without running the checks.
pub trait Parse: Send + Sync {  @new
/// Parses every module of one catalog once; one unreadable module refuses the whole catalog.
fn modules(&self, catalog: &QueryModuleCatalog) -> Result<ParsedModules, UnreadFragment>;  @new
/// Parses every rule text of a load in order; an unreadable or missing text comes back as `Unread`.
fn rules(&self, rules: &[&RuleText]) -> Vec<RuleProgram>;  @new
```

The lint path's own front end, today in the executor in two places (section 3): `Query::parse_modules`
(`query.rs:83-97`), once per catalog per round, and the rule loop of `parsed` (`lower.rs:38-51`). Kept as two calls so
the caller can keep one catalog's answer for every load of the round, as `module_catalogs` does today (row 8); one call
over the whole pack (the first draft) would read the catalog again on every load. Neither takes `RuleContext`
(parameters, context tables, observations: lowering inputs, the plan's) or rule ids (`RuleId` is the request's): rules
are answered in the order given, and plan pairs them. A rule that does not parse is `RuleProgram::Unread`, as today
(`plan_lowering/types.rs:144`, moved here because it is a parse result). A module that does not parse fails the catalog
with `UnreadFragment`, as today (`query.rs:93`), and the caller refuses every rule of that catalog with it; the first
draft's "unread list beside a partial catalog" would have let rules that do not import the bad module run and given
those that do plan's `UnknownFragment` instead: a behaviour change. `RuleProgram::Parsed` holds an `Arc` instead of a
`Box` (`Parsed(Box<WrittenProgram>), @2a207464c:crates/ryo/crates/query_language/src/domain/plan_lowering/types.rs:146`)
so one parse of a text can serve both the pack's lowering and a rule's re-lowering (section 7, the RUF100 cost). The
executor's `pub struct PackTexts { @2a207464c:crates/ryo/crates/executor/src/lower.rs:21` goes: rules are handed as
`&[&RuleText]` (programs holds `&RuleText` in each `RuleSource`), the catalog as the user's `&QueryModuleCatalog`.
`RuleText` and `UnreadFragment` are new; `FragmentText` is in no ryoql signature and not on the listing (programs'
`PackSource` takes `&QueryModuleCatalog`; NO LONGER PUBLIC).

### 5c. `DescribeUseCase`, `SyntaxPort`, `CatalogPort` (main)

All carried as on main, plus the tip's `read_fragment`. `read_root` has no production caller at the tip (only main's
compile called it); it is kept, not dropped, because it is half of the designed "modules parsed once per session" path,
`Check::check_parsed(request, &modules)` (decision 4); `QueryRequest` has no `modules` field. `CatalogPort` has one
adapter that returns `ryo_relations::...::all()`; kept, a designed seam with a fake behind it. The factory name
`language()` is main's; it reads ryo's own catalog, not a language, and could be renamed (not proposed: no caller reads
the name).

### 5d. How it is built

 Before:
Edges call `SyntaxService::new(instruments)` and pass relations' unit `CatalogService` (no
`catalog::language()`) and operators' `OperatorCatalogService`, then
`CheckService::new(syntax, catalog, operators, instruments)`,
`ParseService::new(syntax)`, `DescribeService::new(syntax)`, as they do today for the first and last. The
executor stops calling the factory (`lower.rs:27`, `query.rs:87`): it is handed a `Parse` ("only edges call
factories"). Constructors keep main's `Arc<dyn ..>`: every call is per request (section 9), none per file or row.

### 5e. The types that cross it

ryoql becomes the home of the RyoQL vocabulary now in `values`: `program` (28 public items at the tip),
`query_syntax` (22), `query_tokens` (27), `query_bindings` (6), `query_requests` (1), the grammar's four types from
`descriptions` (`Grammar`, `Production`, `ProductionName`, `ProductionForm`) and `QueryText` from `plan_parts`
(`pub struct QueryText(pub Box<str>);  @2a207464c:crates/ryo/crates/values/src/domain/plan_parts/types.rs:7`), which
`query_tokens` imports (
`use crate::domain::plan_parts::types::QueryText;  @2a207464c:crates/ryo/crates/values/src/domain/query_tokens/types.rs:3`).
api.txt names the ones its own signatures use (`QueryBundle` under its new name `RyoQlQuery`, 5h). Imported, not
owned: `Relation`, `RelationName`, `HostedRelation` from
relations; `OperatorName`, the rest of `plan_parts` and `query_operators` from operators (both below ryoql; the
architecture review's B1 sends `plan_parts` and `query_operators` to operators). `ValidateReport`, `StepCount`,
`KindVocabularies` leave ryoql's signatures entirely (plan's).

### 5f. What stops being public

Named in api.txt `# NO LONGER PUBLIC`: 22 of the tip's 41 items and 2 of its 10 methods (all of `plan_lowering`
but `RuleProgram`/`UnreadQuery`, all of `kind_check`, `refused`, `typecheck`, `typecheck_kinds`), and `domain`
closes again as on main. Main's four compile items are not restored (decision 1).

### 5g. The counts

| Side | Public items (+ trait methods) | Traits |
|---|---|---|
| main `f4ae3bd802` | 21 (+8) | 5: Compile, Typecheck, Describe, Syntax, Catalog |
| tip `2a207464c` | 41 (+10), of which 23 are the plan's lowering and the kind check | 4: Typecheck, Describe, Syntax, Catalog |
| drafted | 43 (+10), of which 13 are moved vocabulary | 5: Check, Parse, Describe, Syntax, Catalog |
| after the adversarial review | 99 listing lines (+11 trait methods): `PackTexts`, `ParsedPack` gone; `rules`/`modules` for `parse`; `RyoQlQuery::modules`, `QueryModuleCatalog::{identity, sources}` and its `Eq`; `PlanParameter`, `ParameterType`, `RefusedKind`, `RefusalMessage`, `Attribution` (3 lines) moved from values | 5, unchanged |

Counted as `pub fn|struct|enum|trait|type` reachable from the crate root, without `pub mod` lines and without the
`fixtures` feature (main 24, tip 8). The drafted count rises only by vocabulary that moves in from `values`.
The review round adds 20 listing lines moved from `values` and the SDK (5h); 89 listing lines in all.

### 5h. Added in the review round (review B1, SDK decision 5)

Names other sheets used and no listing defined; each now has its line, all moved, none invented:

- `ObservationName(pub Box<str>)`: `values::observations` (tip `observations/types.rs:10`), named by plan, programs,
  lint and the SDK; the SDK's second copy (`sdk/domain/observation/types.rs:5`) folds in. Decision 5's recommendation,
  now in the listing.
- `Production { name, form, example }`, `ProductionName`, `ProductionForm`: `values::descriptions` (tip
  `descriptions/types.rs:180-194`), already named by `Grammar`. `example` is `ryo_operators::Example`, the one type for
  RyoQL example text, which operators' `OperatorDescription` also holds (operators is below ryoql, so this import is
  the allowed way round).
- `RyoQlQuery` is values' `QueryBundle` (tip `query_tokens/types.rs:79`, two public fields) renamed to the name users
  write, with its fields made private as the SDK's newtype kept them (`sdk/domain/query/types.rs:96`). One type
  instead of two. Its makers move with it from the SDK: `TryFrom<&str>` (refusing a blank text), `with_modules(root_id,
  root_text, &QueryModuleCatalog)`, and `Display`/`AsRef<str>` for the root text. `TryFrom`'s error is
  `QueryBundleError` (its `BlankRootText` is exactly that refusal), so the SDK's `RyoQlQuerySchemaError` goes.
- `QueryModuleSource::try_new(id, text)`, `QueryModuleCatalog::try_new(modules)` and `content() -> CatalogContent`,
  `QueryBundleError { BlankSourceId, BlankRootText, DuplicateSourceId { id } }`: the SDK's (`sdk/domain/query/types.rs`,
  `errors.rs:57`, `query/validate/schemas.rs`), called by all three linter benchmarks, the lint images, the command
  line and Tastemaker (SDK sheet section 8). A query and its modules are made where they are checked; the SDK
  re-exports. `QueryBundleError` replaces the SDK's translation of values' `ProgramError` (`from_internal`).
- What this does to the surface: 89 listing lines against 69 before the round; the 20 are user-facing makers the SDK
  had, so the product's surface does not grow (they leave the SDK's own definitions).
- Added by the adversarial review: `RyoQlQuery::modules(&self) -> &QueryModuleCatalog`,
  `QueryModuleCatalog::identity(&self) -> usize` and `sources(&self)` (texts lent as `&Arc<str>`), and `Eq` on the
  catalog. With the fields private, these are the only way the lint path, outside ryoql, groups rules by catalog
  (row 8), digests a catalog once (row 10, `call_cache.rs:230-233`) and hands the catalog to `Parse::modules`.
  All three exist today as the SDK's crate-private `into_bundle`, `ModuleSources::identity` and `::sources`.

### 5s. System review

- `ObservationBindingName(pub Box<str>)` and `ObservationColumn { name: ColumnName, kind: CellKind }` are defined here
  (moved from inbound/lint), so `BoundObservationInput { name, columns, scope: StepScope }` lists its fields; lint and
  the SDK import them (benchmarks A3b). IMPORTS gains `table` (`ColumnName`, `CellKind`).
- `QuerySpan { start: ByteOffset, end: ByteOffset }`, `ByteOffset(pub usize)` (validate B2); `Check: Send +
  Sync` (validate B5).
- The front checks name operators through `OperatorCatalog::find`/`word` on the catalog `CheckEnv::Operators` hands
  `CheckService` (no Option: `find` answers `OperatorLookup::{Named(name), Unknown}`, the "no operation" refusal on
  `Unknown`, where `operator_named` answered an `Option`); query_language's private `operator_name`/`operator_named`
  go. The parser looks no operator up, as at build 139 (ledger L29).
- `PlanParameter.name` is `ryo_operators::ParameterName`.

### 5t. Tastemaker

No bare primitive, `Option` or `Arc` is left in a public line (owner: "no public contracts have plain types", errors
included).

- Error texts: every `message: String`/`reason: String` of `CheckError`, `CatalogError`, `SyntaxError` is
  `RefusalMessage` (the type `RefusedQuery.message` already is); `UnknownRelation.name` is
  `ryo_relations::RelationName`; `DuplicateSourceId.id` is `QuerySourceId`.
- `Checked::Lowered { headings: Vec<ryo_table::ColumnName>, steps: ryo_operators::StepCount }` (V8).
- `QueryModuleCatalog::identity -> CatalogIdentity(pub usize)`; `sources -> impl Iterator<Item = QuerySource<'_>>` with
  `QuerySource { id, text: QueryView }` (V8, V68: no tuple, no `Arc` in the signature).
- `QueryModuleSource::try_new(QueryView, QueryView)` (the id, then the text) and
  `RyoQlQuery::with_modules(QueryView, QueryView, &catalog)`; `TryFrom<QueryText> for RyoQlQuery`; `AsRef<str>` goes
  (`Display` gives the text). Where these
  validations are written (V74) is part of the pending layout.
- Shared parse results keep their sharing behind private fields, so no public signature names `Arc`
  (`no-sync-in-public-api`): `RuleProgram::Parsed(SharedProgram)` with `SharedProgram::program`, `ParsedModules` with
  `fragments()`, `QuerySourceId` with `text()`.
- Rows V21 (root re-export of the use-case traits), V37 and V38 (`Check`, `Parse` methods), V74 (where the validations
  are written) and V82 (inherent calls) of tm-entries.md section 5.15 are PENDING: logic-crate pattern; the listing
  keeps its shape for them.

**Files.** The concept tree (the domain pattern; every file named by its primitive):

```text
crates/domain/idiomatic-sh-ryo-ryoql/src/
├── lib.rs                    # the three concept `mod` lines and the flat `pub use` of every listed item
├── syntax.rs  # module file: its `mod` lines
├── syntax/  # the `syntax` folder
│   ├── interface.rs          # Syntax (a port of this crate: ParseService and CheckService need it)
│   ├── service.rs            # SyntaxService<E>, SyntaxEnv, impl Syntax (the winnow parsers: grammar-lists-every-parser's `parsers`); identity_of, identified
│   ├── service_test.rs  # the concept's service tests
│   ├── fixtures.rs, # fixtures/contract.rs                 the fixture Syntax; the cases every Syntax implementer runs
│   ├── constants.rs          # the GRAMMAR rows (grammar-lists-every-parser's `grammar`), crate-private
│   ├── types.rs              # the written program and its vocabulary as api.txt lists it (WrittenProgram .. Linking), ParsedQueryBundle,
│   │                         QuerySpan, ByteOffset, QueryText, QueryView, QueryOrigin, QueryTraceSite, Attribution, CatalogContent,
│   │                         ParameterDeclaration, ParameterType, TypeName, WrittenParameter; crate-private
│   │                         CatalogSource, BareWord, QuerySpelling
│   ├── errors.rs             # SyntaxError
│   ├── ryo_ql_query.rs  # module file: its `mod` lines
│   ├── ryo_ql_query/{value.rs, # value_test.rs, errors.rs}     RyoQlQuery; QueryBundleError
│   ├── query_module_catalog.rs  # module file: its `mod` lines
│   ├── query_module_catalog/{value.rs, # value_test.rs}        QueryModuleCatalog
│   ├── query_module_source.rs  # module file: its `mod` lines
│   ├── query_module_source/{value.rs, # value_test.rs}         QueryModuleSource
│   ├── query_source_id.rs  # module file: its `mod` lines
│   ├── query_source_id/{value.rs, # value_test.rs}             QuerySourceId
│   ├── query_trace.rs  # module file: its `mod` lines
│   └── query_trace/{value.rs, # value_test.rs}                 QueryTrace
├── parse.rs  # module file: its `mod` lines
├── parse/  # the `parse` folder
│   ├── interface.rs          # Parse
│   ├── service.rs            # ParseService<S, I>, impl<S: Syntax, I: Instruments> Parse
│   ├── service_test.rs  # the concept's service tests
│   ├── types.rs              # RuleProgram, RuleText, UnreadFragment (+ Display), UnreadQuery
│   ├── fixtures.rs, # fixtures/contract.rs                     the fixture Parse; the Parse contract every implementer runs (section 6)
│   ├── parsed_modules.rs  # module file: its `mod` lines
│   ├── parsed_modules/{value.rs, # value_test.rs}              ParsedModules
│   ├── shared_program.rs  # module file: its `mod` lines
│   └── shared_program/{value.rs, # value_test.rs}              SharedProgram
├── check.rs  # module file: its `mod` lines
├── check/  # the `check` folder
│   ├── interface.rs          # Check
│   ├── service.rs            # CheckService<E>, CheckEnv, impl Check (syntax, names, links, declarations, parameter types: the
│   │                         front checks, calling the nine front concepts below with &E::Catalog, &E::Operators)
│   ├── service_test.rs  # the concept's service tests
│   ├── fixtures.rs, # fixtures/contract.rs                     the fixture Check; the cases every Check implementer runs
│   ├── types.rs              # QueryRequest, CheckedQuery, BoundObservationInput, ObservationBindingName, ObservationColumn,
│   │                         ObservationName, PlanParameter, RefusedKind, RefusalMessage, RefusedQuery (+ From<CheckError>)
│   └── errors.rs             # CheckError
│
├── binding.rs, # binding/{interface.rs, service.rs, service_test.rs, types.rs}                       (tip domain/binding)
├── checking.rs, # checking/{interface.rs, service.rs, service_test.rs, types.rs, constants.rs}       (tip domain/checking)
├── expanding.rs, # expanding/{interface.rs, service.rs, service_test.rs, constants.rs}               (tip domain/expanding)
├── linking.rs, # linking/{interface.rs, service.rs, service_test.rs, errors.rs}                      (tip domain/linking)
├── observation_inputs.rs, # observation_inputs/{interface.rs, service.rs, service_test.rs, errors.rs} (tip domain/observation_inputs)
├── remapping.rs, # remapping/{interface.rs, service.rs, service_test.rs, types.rs, constants.rs}     (tip domain/remapping)
├── rooting.rs, # rooting/{interface.rs, service.rs, service_test.rs}                                 (tip domain/rooting)
├── validation.rs, # validation/{interface.rs, service.rs, service_test.rs, types.rs, errors.rs}      (tip domain/validation)
├── operation_shapes.rs, # operation_shapes/{interface.rs, service.rs, constants.rs}                  (tip domain/syntax service and constants 8-291)
├── program_text.rs, # program_text/{interface.rs, service.rs}        (winnow adapter.rs 178-449: the whole text, modules, signatures)
├── program_line.rs, # program_line/{interface.rs, service.rs}        (adapter.rs 450-797: one line, the right side of a `let`)
├── conditions.rs, # conditions/{interface.rs, service.rs}            (adapter.rs 798-1160: conditions, operands, arguments, words)
├── program.rs, # program/types.rs              the written program's vocabulary (values program/types.rs 1-130, 135-200), re-exported flat
├── query_syntax.rs, # query_syntax/types.rs    (values query_syntax/types.rs), re-exported flat
└── query_tokens.rs, # query_tokens/{types.rs, constants.rs}   (values query_tokens/types.rs 1-25, 101-241; its constants), re-exported flat
```

Outside src/ (not under D2): the crate's tests directory holds bdd.rs (the cucumber runner, moves.tsv row 187), which
declares check/acceptance.rs, the steps of check/acceptance.feature (the two typecheck scenarios restated against
Check). The tip's `inbound/use_cases/{typecheck, describe}`, `outbound/{syntax, catalog}` and `domain/*` folders go
(no-hex-folders); the front's private parts (binding, checking, expanding, linking, remapping, rooting, validation,
observation_inputs) are crate-private sibling concepts, as are the parser's three parts and the grammar's operation
shapes, and the vocabulary is split by its three tip modules (`program`, `query_syntax`, `query_tokens`), so no moved
file is over the file-length rule and no public item changes (only the module path of the vocabulary's api.txt lines,
which listing-diff.py normalises). Rows V21, V37, V38, V67, V74, V82 of tm-entries.md section 5.15, PENDING above, are
resolved by this pattern (the domain pattern).

**Drafted rule `lint-path-never-checks`.** Intent: the lint path reads RyoQL through `Parse` only, so the front checks
(`Check`, about 62.5% of a one-file run when fused, perf row 48) never run per lint call (perf row 1). A workspace line
beside `static-domain-interfaces`, as RyoQL facts over the Rust provider: no path whose last segment is `Check`,
`CheckService`, `check` or `check_parsed` of `ryo_ryoql` in a file of `include =
["crates/inbound/idiomatic-sh-ryo-lint/src/**/*.rs", "crates/domain/idiomatic-sh-ryo-programs/src/**/*.rs",
"crates/application/**/src/**/*.rs"]`, `exclude = ["**/*_test.rs", "**/fixtures.rs", "**/fixtures/**"]`. Planted fault
for its proof: a `use ryo_ryoql::Check;` in programs' `load/service.rs` is refused; the same line in validate's use case
passes (not included). Needs tm-entries.md (reconcile).

### 5w. Enum variants listed

`ParameterType` (7) and `RefusedKind` (`Syntax`, `UnknownRelation`, `Type`, `Invalid`; `Catalog` went with
`CheckError::Catalog`) list the tip's variants (2a207464c, values `query_bindings/types.rs:59`,
`program/types.rs:201`). `DescribeError` is written `{}`: it has no variant on purpose, as the tip's `pub enum
DescribeError {}`; `describe` cannot fail and the SDK's pinned `ryo::query::describe() -> Result<.., DescribeError>`
keeps the name Tastemaker names.

**Surface.** Owner: "the ONLY contracts that we should see are the use cases". api.txt now has three sections. Public
lines: 121 before, 105 after (88 USE CASES, 0 PORTS, 17 FACTORIES). 21 lines are listed private, each with its reason.
USE CASES: `Syntax`, `Parse`, `Check`, `Describe` and their types. FACTORIES: the four services. Form B (PATTERN.md
section 7) is applied where its trigger holds: `SyntaxService<E: SyntaxEnv>` holds the kit and
`CheckService<E: CheckEnv>` relations' and operators' catalogs beside the parser, so each takes one environment
(`SyntaxEnv::Instruments`; `CheckEnv::Syntax`, `CheckEnv::Catalog`, `CheckEnv::Operators`), listed under FACTORIES as
wiring; `ParseService<S>`
and `DescribeService<S>` hold only this crate's parser, so they stay form A. Private: the parameter declaration types,
`CatalogIdentity`, `QuerySource`, and five value helpers no caller outside reads.

### 5L. Leaks

Owner: "we also need to prove that language concepts and benchmark rules have no leaked into any of the ryo crates";
"we dont want an engine built around rules we're benchmarking on". `checks/leaks.py` prints nothing over this crate's
listing, pages and every line its moves.tsv carries, read as the builder writes it (a row's `L<n> «old» -> «new»` and
`L<n> drop`).

- The grammar's help example uses neutral kinds (row 178); the import test uses a neutral module path (row 177).

### 5r. Review

Every check of REVIEW-CHECKLIST.md, with what changed:

- **`Syntax` is a port** (A2, A3): ParseService and CheckService need it; SyntaxService is its adapter, a fixture the
  other; no caller outside ryoql calls its methods. USE CASES keeps `Parse` and `Check`, each beside a
  `fixtures/contract.rs` (use-case-methods' contract exception; owner decision 7 asks whether A2 admits it for a domain
  interface).
- **The written program is listed** (A4, A7, B4): plan's lowering and typing read `WrittenProgram`, `FragmentProgram`,
  the steps, selects, calls, conditions and spans field by field (the tip's plan_lowering imports 30 of these names from
  values); the listing had them opaque, so plan could not be built against it and the built crate (moved path-only,
  every item `pub`) could not equal it. Now every reachable item is listed verbatim with its fields or variants
  (`ColumnName` the table's, `Integer` the relations', `AliasName` operators'). `QueryOrigin.trace` is the value
  `QueryTrace` (no `Arc` in a public line).
- **Four items public again** (A2, A5): `ParameterDeclaration`, `ParameterType`, `TypeName`,
  `WrittenParameter` (reachable from `WrittenProgram.parameters` and `PlanParameter.kind`, which plan's `judge` reads);
  `QueryModuleCatalog::content` (the benchmark tool calls it, G1: `if modules.content() ==
  ryo::query::CatalogContent::Empty` in crates/ryo/crates/benchmark/src/outbound/engine/adapters/local/schemas.rs);
  `ParsedModules::fragments` (plan's expansion reads the parsed modules:
  crates/ryo/crates/query_language/src/domain/plan_lowering/expansion/service.rs).
- **Added**: `From<QueryView> for QuerySourceId` (plan finds an imported module's fragment by its path), `Display` for
  `QuerySourceId` and `UnreadFragment` (today's "module {id}: {error}").
- **Dropped**: `QueryModuleCatalog::identity`, `CatalogIdentity` (no reader left); `StepSpelling`'s text conversions (TM
  no-bare-text); query_bindings' `ParameterBinding`, `BindingTable`, `BindingCell`, `RuleBindings` left behind (no
  reader in the new crates).
- **Renamed**: the catalog's private source view `QuerySource<'a>` is `CatalogSource<'a>`, since the written select
  source keeps the name `QuerySource`. `Attribution` sits in `syntax::types`, as moves.tsv already moved it.
- **Pattern**: `ParseService<S>` carries no bound on the struct (C4); the typecheck scenarios move to `tests/check/`
  (D2); the work order's last DONE WHEN lines are commands (I1, I4).

## 6. Proof it brings

- **Carried as they are:** syntax 3 tests / 28 rows and the winnow adapter's tests; catalog 3 / 3; describe 1 and its
  scenario; the front's harnesses (binding, checking 2, expanding 2, linking 2, remapping 2, rooting, validation 2,
  observation_inputs 2, syntax).
- **Restated:** typecheck's 3 tests and 2 scenarios. Its 14 rows all call `.typecheck` and compare a `ValidateReport`;
  the 9 front refusal rows (syntax span, unknown relation, undefined step, six observation rules) restate against
  `check` with the same errors; `type_mismatch_is_refused` and the 3 success rows restate on plan's `judge` (the Type
  refusal came from the older lowering, typecheck/service.rs:48-54); the `fails` row goes with `CatalogPort`.
- **Moves with the plan:** plan_lowering's 6 tests / 7 rows; the kind check has no test of its own at the tip.
- **New:** a fragment parameter row (`text` checks, `path` refused "unsupported fragment parameter type `path`");
  `unknown_parameter_type_refused` (`set<>` refused by `check` with "no parameter type `set<>`" at the declaration,
  byte-identical to validate_contract.rs's row and the 6 UnknownParameterType rows of oracle-span.tsv); a
  `CheckedQuery.source`/`hosted` row; a fixture `Syntax` per concept test.
- **Missing:** a `Parse` contract (the executor's `parsed` and `parse_modules` have no test; planted bugs
  to catch: a module that does not read not failing its catalog, rule order not kept, an unread rule not reported,
  a catalog read twice in a round); a `CheckedQuery.parameters` row table (every declared type to its
  `ParameterType`, an unknown type refused by the checks); a `locate` row table (one place, two places, a
  module's place); a seam test that `check` hands on the program `parse` would have read (no double parse).
- **Lost, for the owner:** the compile seam suite (44 tests, 198 rows) at fd6122c42a. Its rows assert old-plan steps,
  so nothing of it carries to ryoql; the refusal rows among them could be restated against `check`; how many is not
  counted. The rest is the plan sheet's question.

## 7. Perf gains it carries

Re-checked against `contracts/perf-gains.tsv` (first written before it existed; review section E names rows 1, 8, 40).
The TSV has no row whose crate column is `domain/ryoql` alone; these name it or depend on its parse (rows 10, 45 and
13 added by the adversarial review).

| Row | State | Gain (TSV figure) | Crate column | What in the draft keeps it |
|---|---|---|---|---|
| 40 | live | Rust lowering replaces the Python chain (pack preparation 8.0-8.8 -> 0.093-0.095 CPU-s) | plan; ryoql | the parse half is the winnow adapter behind `Syntax::read`: in process, into typed programs, no text plan between parse and lowering, no shipped pack |
| 8 | live | pack lowered once per request (fastapi lowering and parsing 888 -> 586 M instructions) | programs; plan | `Parse::modules` once per catalog; `rules` once per load over every rule, never per rule; each module read once (`read_fragment`, `ParsedModules` an `Arc` map shared by every rule); rules grouped by catalog through `RyoQlQuery::modules` and the catalog's `Eq`. The first draft's single `parse` re-read the catalog on every load and gave the lint path no way to group by catalog |
| 10 | live | per-request blake3 hashing and a whole-call cache (b640148be) | outbound/cache; inbound/lint | not this crate's: lint keys its kept runs itself (lint sheet row 10); `QueryModuleCatalog::identity` has no reader and is dropped (api.txt NO LONGER PUBLIC), rules group by the catalog's `Eq`, and `sources` stays crate-private (texts lent, not copied) |
| 1 | live | lowering moved in, one front end; partition indexes closed readers once (start-up 341.3 -> 317.9 ms) | plan; programs | holds while the lint path calls `modules`/`rules` and never `check` (the old fused line measured compile at 62.5% of a one-file run, row 48); the draft keeps `check` off the lint path |
| 45 | live | 21 rules and one fragment rewritten as per-candidate checks (19.93 -> 15.00 CPU-s on the operators engine) | languages/python | added: "RyoQL lets a rule be written as a per-candidate check" is ryoql's grammar and checks; both are carried unchanged. At risk only if decision 1 deletes the older lowering: the 22 rewritten texts must then pass `check` with the same answer |
| 13 | parked:89d13a19e | prepared set frozen once and shared by workers | programs; symbols; scheduler | parse outputs are Send + Sync: `Arc` in `RuleProgram::Parsed` and `ParsedModules`; no `Rc`, `RefCell` or `Cell` in values' program, query_syntax, query_tokens, query_bindings at the tip (grep) |

Not in the TSV: bdd9c5fc54, fragments read once each per pack (`read_fragment`); no figure found; kept by
`read_fragment` and `ParsedModules` staying an `Arc` map. Room to make: Python start-up spends 64 ms re-lowering one
rule (RUF100) because the executor re-parses all 410 producer texts it observes
(
`texts.rules.push((alias.clone(), Some(source.text.to_string())));  @2a207464c:crates/ryo/crates/executor/src/lower.rs:101`,
then `let mut programs = parsed(&texts, context);  @2a207464c:crates/ryo/crates/executor/src/lower.rs:110`;
build/ports/stage2/trial-1/summary.txt line 3); the parse share is not measured. Depends on
`RuleProgram::Parsed(Arc<..>)`, programs' producers by ordinal and `read_root` + `Check::check_parsed` (decision 4).
Rows 16, 20, 25 are code in `plan_lowering` and the executor: the plan and programs sheets'.

**Aim 3: which recorded changes would land inside this crate alone under the draft.** Alone: bdd9c5fc54 (`read_fragment`
is `Syntax`'s and its adapter's, both here) and the parse half of row 40 (the winnow adapter). Still crossing: row 8
(ryoql's `modules` and `rules`, plan's one lowering, programs' one load: three crates by nature, one call each per
load); row 10 is lint's and the cache's alone (no ryoql name); row 1 (plan and programs; ryoql only by staying off the
lint path); the RUF100 room (ryoql's `Arc`, plan's `RuleRole::Observed`, programs' producer ordinals).

## 8. Benchmarks that cover it

- `query_language/benches/performance.rs`: an empty divan main on both sides; it measures nothing. Proposed: a parse
  bench over the Ruff pack (413 rules) would give the parse share of start-up its own number; not written.
- The lint images (`vec`, `vec_ts`, `vec_rust`, `tm`) and `build/tm-int/scripts/window-nine.sh` measure start-up
  (Python 296 ms) through the SDK only; no ryoql name is reached, so the draft cannot break them.
- `build/one-engine/scripts/price-root-split.py` line 47 (evidence repo): its "lower" bucket matches
  `ryo_query_language|plan_lowering|assembling|cutting|...`, parse and lowering together. After the regroup it must
  match `ryo_ryoql` and `ryo_plan` as two buckets, or the start-up split goes blind.
- Asymptote ratchets: 7 lock files under `crates/ryo/.asymptote/operations/` hold path-keyed entries for
  `crates/query_language/**` (file-length, no-bare-bool), some for files deleted at fd6122c42a
  (`domain/inlining/service.rs`, `domain/pushing/service.rs`). They must be re-keyed to the new path.
- Tastemaker entries that name paths and must follow the move: `grammar-lists-every-parser` (winnow adapter paths),
  `crate-query-language`, `nu-hex-query-language`, the internal-package allowlist; `fact-reads-through-lookup`
  follows `plan_lowering` to the plan.

## 9. Checks

IMPORTS: table, relations, operators, measure

CROSSED: per request

- No `dyn`: the services hold `Syntax` and `Catalog` as type parameters; the edge to `ryo_language` goes with
  the older lowering's `rendering`, so ryoql imports table, relations and operators only.
- Directions: relations and operators are below ryoql in the agreed order. Today's wrong-way edges and their fix: ryoql
  -> plan through `kind_check/service.rs` (FinishPlan), `typecheck/keeper.rs` and `typecheck/use_case.rs` (gone: they
  move to plan); ryoql -> the `matching` crate (broken apart by the owner) through `names_kind` only (moves to
  operators); ryoql -> `ryo_language` (outbound) through `RenderContext` in `domain/rendering/service.rs:21` and
  `values::plans` (
  `context: ryo_language::domain::semantics::types::RenderContext,  @2a207464c:crates/ryo/crates/values/src/domain/plans/types.rs:374`):
  `RenderContext` is the render-syntax operator's
  argument and must move to operators. ryoql -> `runs` (`RuleId`) only in keeper and plan_lowering (both leave). plan ->
  ryoql edges (plan_lowering reads `program`, `query_syntax`, `query_tokens`; `finish_plans` reads `AliasName`:
  `use crate::domain::query_tokens::types::AliasName;  @2a207464c:crates/ryo/crates/values/src/domain/finish_plans/expressions/types.rs:5`)
  point the allowed way.
  `query_tokens` and `query_bindings` import `plan_parts`, which goes to operators: allowed.
- Smallest cut that leaves ryoql importing nothing above it: move out `domain/plan_lowering` (2,951),
  `domain/kind_check/service.rs`, `typecheck/keeper.rs`, the two report methods and `UnknownKind`; keep
  `kind_check/location.rs` (as `locate`); move `RenderContext` down. Nothing else in ryoql names `finish_plans` or
  `plan_lowering` (checked by grep of each module's imports at the tip).
- No layout word in any signature (no rows, columns, cells).
- How often: `check`, `locate`, `describe` once per request (validate, `query run` headings, a refused lint rule);
  `modules` once per catalog per round and `rules` once per load; inside them, `Syntax` once per rule and per module
  (413 + modules for Python), through a type parameter (no `dyn`), each call a whole parse, so the `dyn` dispatch is
  noise; at load, not per file. No call is per file, step, row or cell, and no table type crosses (the table spike's
  per-cell lesson does not reach this crate).

## 10. Decisions for the owner              (each: the example from the code; why; what we get; my recommendation)

1. [SETTLED, deleted; domain/plan/spec.md, applied in 5p. Its open items A (the computed-column stop) and D
   (start-up of `typing` on the lint path) are plan's.] **The older lowering: keep it as ryoql's private typed checks,
   or delete it.** Example: `check` gets its outcome
   from `lower_with_observations` (use case line 120): 18 modules, 5,625 lines, its own step type `PlanStep`/
   `Operation` in `values::plans` that nothing else reads; it is main's planner minus its optimizer. Why it matters:
   it is a second lowering beside the plan's ("one path"), but it is also the only source of spanned type refusals:
   `pub(crate) enum LoweringError {  @2a207464c:crates/ryo/crates/query_language/src/domain/lowering/errors.rs:8`
   has 33 variants with a span or origin; the plan's
   `pub enum PlanLoweringError {  @2a207464c:crates/ryo/crates/query_language/src/domain/plan_lowering/errors.rs:17`
   has 8 and none carries a span; and `query run`'s headings come from it. Deleting it changes refusal text that
   `lint` users read (via validate) and needs spans and headings added to the plan's lowering first: a rewrite, not a
   move. What we get by keeping: the build stays a move with identical refusals; `values::plans`, `plan_orders`,
   `written_rows`, `lineage` become private to ryoql. **The review (section C) calls keeping it "for this build" a
   half-way state the owner must rule on**, the same objection it makes to plan's two plan shapes (B4), so this is
   yours. Two consequences found in the review round narrow the choice: (a) B8 makes lint's `rows` answer the finished
   `query run` table, and the headings of that table are the output columns of the rule's emit, which operators'
   `PreparedProgram::shape(emit node)` already gives; so the one production reader of `Checked::Lowered.headings` (the
   SDK's `query/run/schemas.rs:26`) goes, and the older lowering is left with one job only, the 33 spanned type
   refusals; (b) deleting it in this build means the plan's lowering gains spans on its 8 `PlanLoweringError` cases and
   the refusals are proved byte-identical on the validate and typecheck suites before the 5,625 lines go, in the same
   landing. **Recommend (the draft is written to it): keep it, private, as the source of spanned refusals only; one
   bead, tracked under the build, ports the spans and deletes it. `Checked::Lowered.headings` stays on the listing
   (it has a production reader today) until lint's `rows` is proved to give the same headings from the plan on the
   45 frozen `query run` answers; it goes in that landing, on your word, not before. If you rule
   "no half-way state" here as in B4: the spans bead becomes part of this build, `Checked::Lowered` loses `headings`
   and `steps` (both plan's), and `check` answers `CheckedQuery` or a `CheckError`.**
2. [SETTLED, plan's (the domain pattern); `locate` stays as `Check::locate`.] **Where the validate report
   and the kind check go.** Example: `typecheck` and `typecheck_kinds` lower through the
   running plan (use case lines 136, 143) and run `unknown_word` over the `FinishPlan` (line 148); `names_kind`
   compares with glob, prefix, suffix and regex through `ryo_matching`. Why: in ryoql they make a cycle with plan;
   in `inbound/validate` the lint path (`entry.rs:200`) would import another inbound crate. What we get: ryoql below
   plan with no exception; the report computed in one place both validate and lint call. **Recommend: both methods
   with `keeper.rs` and `asked`/`unknown_word` go to `domain/plan` as one use case taking a `CheckedQuery` and the
   kind vocabularies; `names_kind` goes to operators (the comparison's own meaning, as the owner said of the kind
   check); `located` stays as `Check::locate`.**
3. [SETTLED, `Parse` is a concept of its own, 5p.] **`parse` as ryoql's own use case.** Example: the executor parses for
   itself with the factory (`lower.rs:26-53`, `query.rs:83-97`): modules once per catalog per round, failing the whole
   catalog on one bad module (`query.rs:93`), and rules once per load (the fragment loop with its print, `lower.rs:35`,
   is dead in production). Why: the lint path needs parsing without the checks; a domain crate calling a factory breaks
   "only edges call factories". What we get: one front end for the lint path, handed in, testable; today's refusals
   kept. **Recommend: `Parse::{modules(&QueryModuleCatalog) -> Result<ParsedModules, UnreadFragment>,
   rules(&[&RuleText]) -> Vec<RuleProgram>}` as drafted after the adversarial review, with
   `RuleProgram::Parsed(Arc<..>)`; the caller keeps one catalog's answer per round, as today.**
4. **`read_root` and `QueryRequest.modules`: dead at the tip.** Example: main's compile read only the root when the
   session's modules were given (main `compile/use_case.rs:43`, `:55`); at the tip no production code calls
   `read_root` and nothing in the crate reads `modules`. Why: a designed contract is not dropped for having no caller;
   and this pair is exactly the room for the RUF100 re-parse (section 7). What we get: modules parsed once per
   session, a measurable start-up cut. **Recommend: keep both; `check` honours `modules` again as main's compile did;
   the programs sheet decides whether the lint path uses it.**
   Accepted (owner: accept all picks for now): `read_root` is kept, and modules already parsed are a second call:
   `Check::check(QueryRequest)` parses the query's modules itself, `Check::check_parsed(QueryRequest, &ParsedModules)`
   reads only the root and takes the parsed modules; `QueryRequest` loses its `modules` field.
5. [SETTLED: applied in the review round, 5h.] **Which crate owns the request's declared inputs.** Example:
   `QueryRequest` carries `hosted: Vec<HostedRelation>` and `observations: Vec<BoundObservationInput>`; `HostedRelation`
   is a relation the host declares (a catalog entry), an observation is written in RyoQL (`observe <step> as <output>`)
   and read by the plan's lowering. Why: `values` is dissolving and "the lowest user" is not a placement rule
   (architecture review B11). What we get: each type with its concept. **Recommend: `HostedRelation` to relations;
   `BoundObservationInput` and `ObservationName` to ryoql (plan reads them from above); `QueryRequest` and the RyoQL
   syntax vocabulary to ryoql.** Applied in the review round: `ObservationName` is on the listing (5h); plan, programs,
   lint and the SDK name it.

6. **File length of the moved front, parser and vocabulary**. Example: the work order puts the tip's eight front modules
   (binding 235+36, checking 256+35+4, expanding 360+17, linking 56+16, remapping 259+10+5, rooting 250, validation
   400+83+25, observation_inputs 42+25 lines without tests) into one `check/service.rs` (about 1,860 lines), the winnow
   adapter (`adapter.rs` 1,160) and `domain/syntax/service.rs` (353) into `syntax/service.rs`, `constants.rs` 376 + 291
   into `syntax/constants.rs`, and values' program, query_syntax and query_tokens into `syntax/types.rs` (about 750);
   the tip's `adapter.rs` is already over the file-length rule under an asymptote lock (`idiomatic.arch/file-length`,
   "has 596 lines, over the file-length limit"). Why: PATTERN.md section 3 has one `types.rs` and one `service.rs` per
   concept, and its only way past one file is a private sibling concept, which needs an interface. What we get: files
   under the rule with no public item changed. **Recommend: each tip module a private sibling concept named for it (its
   `interface.rs` one `pub(crate)` trait whose methods are the module's `pub(crate)` entry functions; its code moved
   verbatim into `service.rs`), the parser's parts the same, and the vocabulary in three private concepts named for the
   tip modules it came from (`program`, `query_syntax`, `query_tokens`), re-exported flat.** Accepted (owner: "sure
   whatever those look fine"): each tip module becomes a crate-private sibling concept named for it (`binding/`,
   `checking/`, `expanding/`, `linking/`, `remapping/`, `rooting/`, `validation/`, `observation_inputs/`,
   `operation_shapes/`; the parser's parts `program_text/`, `program_line/`, `conditions/`), its `interface.rs` one
   `pub(crate)` trait, its code moved verbatim into `service.rs`; the vocabulary split by its three tip modules
   (`program`, `query_syntax`, `query_tokens`) re-exported flat; no file over the length rule, no public item changed.
7. **A2 (one method per use case) for a domain interface**. Example: `Parse` has `modules` and `rules` (as the executor
   does it, adv B2), `Check` has `check`, `check_parsed` (decision 4, accepted) and `locate`. Why: the checklist's A2
   says one method; Tastemaker's `use-case-methods` admits several beside a `fixtures/contract.rs`, and tm-entries.md
   section 5.15 V34 says it does not reach a domain crate. What we get: the shapes the code and decision 4 already have.
   **Recommend: keep both, each with its `fixtures/contract.rs` (Parse's drafted, Check's added in this review), and
   read A2 for domain crates as use-case-methods reads it.** Accepted (owner: "sure whatever those look fine"): `Parse`
   keeps two methods and `Check` three, each with its contract (`parse/fixtures/contract.rs`,
   `check/fixtures/contract.rs`); checklist A2 now reads several methods per use case, one trait per concept for a
   domain crate.

8. [MADE, a reading of the code, ledger L29.] **Where the operator catalog sits.** Example: build 139's parser has no
   operator lookup (`git grep operator` over `outbound/syntax/**` finds a grammar comment only); the front checks look
   operators up: `let Some(shape) = shape_named(&call.name) else {` (validation/service.rs:256), `operator_named`
   (syntax/service.rs:280), `operators_used` (:344). Outcome: `CheckEnv::Operators`,
   `CheckService::new(syntax, catalog, operators, instruments)`, `SyntaxService::new(instruments)`; `CheckService`
   builds `operation_shapes` and hands each private concept `&E::Catalog` and `&E::Operators` in place of
   `relation_named`, `name` and `operator_named`.
9. [MADE, the code's way.] **Where a declared parameter type is resolved.** Example: one parser production reads root
   and fragment declarations (`parameter_line.map(FragmentLine::Parameter)`, adapter.rs:348), and each reads the
   written type against its own vocabulary: `parameter_kind_named` (syntax/constants.rs:221) for the root,
   `fragment_scalar_kind_named` (:256, checking/service.rs:73) for a fragment. Outcome: `ParameterDeclaration.kind`
   stays the written `TypeName`; `check` resolves the linked program's declarations after validation, as
   `let kind = parameter_kind_named(&parameter.kind.0).ok_or_else(|| {  @2a207464c:crates/ryo/crates/query_language/src/domain/assembling/service.rs:46`
   did, refuses the first unknown one unwrapped as `Invalid` ("no parameter type `{name}`") and fills
   `CheckedQuery.parameters` from the same pass.
10. [MADE, the code's way, ledger L28.] **What a refusal prints.** Example:
    `impl std::fmt::Display for RefusedQuery {  @2a207464c:crates/ryo/crates/values/src/domain/program/types.rs:231`.
    Outcome: `Display for RefusedQuery` with that text less the Catalog arm; `Display for RefusalMessage` the text as
    is.
11. [MADE, structure.] **The older lowering's only words.** Example: `direction_named`, `bound_named`, `side_named`,
    their `_name` twins and the three rendering constants (syntax/constants.rs:147-218, :284-291) and values'
    `plan_orders::OrderBound` are read only by traversing, calling, joining and rendering. Outcome: left behind with
    the older lowering; `dead_code = "deny"` would refuse them moved.
12. [MADE, the code's way, ledger L32.] **Where `locate` places a comparison in the root.** Example:
    `.and_then(|identity| program.step_origins.get(&identity)).cloned();  @2a207464c:crates/ryo/crates/query_language/src/domain/kind_check/location.rs:42`,
    and rooting/service.rs:94-112 gives every root step an origin. Outcome: `Located` at the step's origin, root steps
    included; `Unlocated` only for none or more than one comparison.
13. [MADE, the code's way.] **The derives of the moved vocabulary.** Example:
    `let root = parsed.root.clone();  @2a207464c:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/use_case.rs:79`.
    Outcome: each listed type carries build 139's derives; `QueryRequest` carries build 139's `Clone, Debug, PartialEq`
    (query_requests/types.rs), and `CheckedQuery`, new, the same, the most its fields allow (`WrittenProgram` has no `Eq`).

## 11. Not checked

- Readers of the moved vocabulary outside ryoql (program, query_syntax, query_tokens, query_bindings, observations;
  the item counts in 5e include test-only items if any sit in those directories),
  listed at 2a207464c (`git grep -l` of `ryo_values::domain::{program, query_syntax, query_tokens, query_bindings,
  observations}` outside values and query_language): 22 files: cli 7 (`outcome/remedy.rs` and its test,
  `resources/query/validate/schemas.rs` and its test, `tests/fixtures/replay/tools.rs`,
  `tests/replay/{filesystem,manifests}.rs`), core 5 (`lint/{errors,types}.rs`, `validate/{errors,types,use_case}.rs`),
  executor 2 (`check_session.rs`, `lower.rs`), sdk 8 (`domain/observation/types.rs`, `domain/query/{errors,types}.rs`,
  `lint/session/{modules,sdk_request}.rs`, `query/run/schemas.rs`, `query/validate/schemas.rs` and its test);
  `query_syntax` has no reader outside query_language.
- Whether `plan_lowering/expansion` and ryoql's `expanding` (import linking, twice: once on the lint path, once in
  the checks) agree on every pack is not checked; it is a second implementation of fragment linking.
- Whether the plan's `FinishPlan` can give `query run` its headings (needed before decision 1's deletion) is not
  checked.
- Refusal rows of the deleted compile suite that could be restated against `check`: counted at fd6122c42a^ (the parent
  of the deleting commit; `git show` of the 32 `use_case_test` files under
  `crates/ryo/crates/query_language/src/inbound/use_cases/compile/`): 226 case rows, 97 of them refusals
  (`Word::Refuses` 96 with `Expect::Refusal` 86 and `Expect::Error` 11 between them, `Word::Fails` 1) and 129 values;
  the 198 counted only part of the files. Each of the 97 is a query and its refusal text, so each is restated against
  `check` where `check` refuses it with that text, else against plan's `judge` (the restate is the work order's; which
  side refuses each is a run, not a read).
- The parse share of Python start-up (inside the 95-98 ms batch lowering and the 64 ms RUF100 re-lowering) is not
  measured; no figure for bdd9c5fc54 was found.
- `HostedRelation`'s and `BoundObservationInput`'s other users, and where `ObservationName` belongs (decision 5): at
  2a207464c `HostedRelation` is named in core 1, query_language 2, sdk 1 files; `BoundObservationInput` in core 1,
  query_language 7, sdk 5; `ObservationName` in benchmark 2, executor 2, query_language 2, sdk 4 (and
  tastemaker.toml). On the listings `HostedRelation` is relations' (relations api.txt:141), `BoundObservationInput` is
  read by ryoql's `QueryRequest` and validate's `ValidateRequest`, and `ObservationName` by plan
  (`ContextObservation`, `ObservationProducer`), lint (`ProducerSelection`) and the SDK, all of which import ryoql:
  the lowest crate every user imports is ryoql (check-graph order), so decision 5 stands.
- `query_bindings` (parameter declarations and bindings) is moved whole on the strength of its users inside ryoql;
  its users in the executor and SDK: none: no executor or SDK file names `query_bindings` at 2a207464c; the SDK turns
  its own `ParameterValue` into a plan constant
  (`@2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:206` to :239) and the executor reads
  constants only; the one reader outside query_language is core's `lint/types.rs:245` (`BindingCell`, `BindingTable`,
  `ParameterBinding`).
- No `tm check` was run on the drafted names (nominal boundary types: `PackTexts` holds `Vec`s of named types;
  `CheckedQuery` holds `Vec<RelationName>`); no compile of the draft.
- Build 133's `CompileUseCase` and execution's `QueryLanguagePort::written`, compared: build 133's `CompileUseCase` is
  main's (`compile(QueryRequest) -> Result<CompileReport, CompileError>`, interface.rs the same at f0219b3b3 and
  f4ae3bd802; the compile directory differs by 27 files, +672 -9, tests); build 133's `QueryLanguagePort` adds
  `written(&QueryBundle, StepId) -> Option<WrittenStatement>`
  (`@f0219b3b3:crates/ryo/crates/execution/src/outbound/query_language/interface.rs:57` to :61), where a step was
  written, asked only by the work-allowance warning (core `file_analysis/noticing/service.rs:40`); build 139 has no
  `WrittenStatement`. Its fate is that warning's (application/execute decision 10).
- The Tastemaker benchmark project and the per-language benches, searched for ryoql names: no file under
  `crates/tastemaker` or the languages' `benches`/`benchmarks` names `ryo_query_language` at 2a207464c.

- Review round, changes other sheets need and this sheet cannot make: inbound/lint and inbound/validate already name
  `ryo_ryoql::RyoQlQuery` (revised in the same round); needs edges/sdk: drop the "NOT on the ryoql listing" notes on its
  seven re-exports and `RyoQlQuerySchemaError` (the `TryFrom` error is `QueryBundleError`); needs domain/relations:
  `HostedRelation`, `RelationName`, `Relation` (named here) on its listing (review B1).
- Adversarial review, changes other sheets need: programs (`PackSource.fragments` becomes
  `&QueryModuleCatalog`; `modules` cached per round by `identity`; an `UnreadFragment` refuses every rule of the pack
  with today's `module {id}: {error}`; then `FragmentText` leaves this listing; `ParameterName` imported, not
  defined), plan and validate (who refuses a query with observations whose `outcome` is `Deferred`; `judge` reads
  `CheckedQuery.parameters`), relations (`Span` for `RefusedQuery.span`), operators (`ParameterName`), lint and the SDK
  (the catalog through `RyoQlQuery::modules`), each applied on that sheet.
- Whether programs' load spans one request or one round of the Tastemaker check (row 17) is programs'; the split
  `modules`/`rules` keeps row 8 either way.
- Whether `PreparedProgram::shape(emit node)` gives exactly the headings `Checked::Lowered.headings` gives today (column
  names and order for every Ruff, Oxlint and Clippy rule) is not checked; decision 1 (a) assumes it.

## Reconciled with other crates

Applied to this crate from the other crates' "Needs other crates" lists. Where a line above says otherwise, this
section holds.

- `RyoQlQuery::root(&self) -> QueryView<'_>` listed beside `modules()` (validate's item 1). `Alias` is gone:
  `ColumnReference.alias` and `QuerySource.alias` are `ryo_operators::SourceAlias` (operators' item 5).
  `lint-path-never-checks` is placed (tm-entries.md 9d). The DONE WHEN oracle line is plan's command (plan's item 6).
  DECIDED 6.6 and 6.7.

## Profiling (spec.md section 9; PATTERN.md section 9)

Takes the kit: `SyntaxService::new`, `ParseService::new`, `CheckService::new` (api.txt). Points: one
`<Crate>Point` enum on the listing with `From<..> for PointName`:

- `ryoql.parse.modules` (`ParseModules`)
- `ryoql.parse.rules` (`ParseRules`)
- `ryoql.syntax.read` (`SyntaxRead`)
- `ryoql.syntax.fragment` (`SyntaxFragment`)
- `ryoql.syntax.bundle` (`SyntaxBundle`)
- `ryoql.syntax.root` (`SyntaxRoot`)
- `ryoql.check` (`Check`)
- `ryoql.check.parsed` (`CheckParsed`)
- `ryoql.check.link` (`CheckLink`)
- `ryoql.check.inputs` (`CheckInputs`)
- `ryoql.check.validate` (`CheckValidate`)
- `ryoql.check.locate` (`Locate`)

No point here (one line per place: per cell, per row, per element or per token; measured out of process by crate):

- Grammar productions (lines, steps, expressions): none: per-token
- Operator word lookup in the front checks (`OperatorCatalog::find`): none: per call written

Swappable parts injected through `new`: The parser (the winnow adapter behind `Syntax`).
