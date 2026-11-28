# Adversarial review: domain/ryoql (bead ryo-fmx3.1.13.23.4.56, 28 Nov 2026)
Reviewer: fresh; wrote nothing here. Read: COMMON.md, ryoql sheet.md and api.txt, review.md, perf-gains.tsv,
table/spike.md, and the sheets the interface names or that call it (relations, operators, plan, programs,
inbound/validate, inbound/lint, edges/sdk, edges/cli). Code read at TIP 2a207464c (MAIN f4ae3bd802 for the claims about
main), only through `git show`/`git grep`. Checks before the fixes: quotes 1,510 / 0, types 552 / 0, graph 21 / 0.

## Blocking
**B1. The lint path cannot reach a query's module catalog.** api.txt:104 makes `RyoQlQuery`'s fields private and offers
only `AsRef<str>`/`Display` (the root text). Today the lint session reads the catalog through the SDK's crate-private
`into_bundle` (`sdk/src/domain/query/types.rs:108`; `lint/session/modules.rs:21`
`let modules = query.clone().into_bundle().modules;`) and keys it by the Arc's address
(`modules.rs:12` `identity()`; `call_cache.rs:230-233`, the digest computed once per catalog: live row 10). Once the type
moves to ryoql, inbound/lint and the SDK are outside the crate: they cannot group rules by catalog (row 8), cannot hash
a catalog once (row 10), and cannot fill programs' `PackSource.fragments` at all. Fix (applied):
`RyoQlQuery::modules(&self) -> &QueryModuleCatalog`, `QueryModuleCatalog::identity(&self) -> usize` (the SDK's) and
`QueryModuleCatalog::sources(&self)` (the SDK's `ModuleSources::sources`, `Arc<str>` lent, no copy), `impl Eq`.

**B2. `ParseUseCase::parse(&PackTexts) -> ParsedPack` (api.txt:22, sheet 5b) is drawn from dead code.** Both production
calls of `parsed` pass no fragments (`lower.rs:93`, `:134`: `fragments: Vec::new()`) and splice in a catalog parsed
elsewhere (`lower.rs:111`, `:140`: `programs.fragments = modules;`). That catalog is parsed by
`Query::parse_modules` (`check_session/query.rs:83`), once per catalog per round (`module_catalogs`,
`check_session.rs:330`, `:354`, cleared at `:278`), and one unreadable module refuses every query of the catalog
(`query.rs:93`: `format!("module {name}: {e}")`). The `println!` at `lower.rs:35` (sheet 3, 5b, decision 3) never runs
in production. The draft (a) forces the catalog to be re-read on every call, losing row 8's sharing whenever two loads
of one round share a catalog, and (b) invents partial-catalog semantics: rules that do not import the bad module would
now run and rules that do would get plan's `UnknownFragment` instead of today's module refusal. Fix (applied): two
methods mirroring the code, `modules(&QueryModuleCatalog) -> Result<ParsedModules, UnreadFragment>` (parse_modules)
and `rules(&[&RuleText]) -> Vec<RuleProgram>` (the rule loop of `parsed`); `PackTexts` and `ParsedPack` go.

**B3. plan's `judge` cannot be written from `CheckedQuery`** (plan api.txt:24; ryoql api.txt:48). (a) Its placeholder
parameters need each declared parameter's kind: `keeper.rs:33` calls `parameter_kind_named`, which is
`pub(crate)` in ryoql (`domain/syntax/constants.rs:221`); the plan sheet's own section 11 flags it. (b) It branches on
whether the request had observations (`use_case.rs:141` `if request.observations.is_empty()`), and `check` consumes the
request. Fix (applied): `CheckedQuery` gains `parameters: Vec<PlanParameter>` (values::query_bindings' public
`PlanParameter { name, kind: ParameterType }`, the kind resolved by ryoql's checks; `parameter_kind_named` stays
private) and `observations: Vec<BoundObservationInput>` (moved out of the request, no copy).

**B4. `RefusedQuery` is listed without its fields** (api.txt:82), yet inbound/validate builds one for `Uncompilable`
from plan's errors (validate api.txt:36), and `From<CheckError>` must fill `kind`, `message`, `span`, `origin`
(tip `service.rs:112`). Fix (applied): the fields and `RefusedKind`, `RefusalMessage`, `Attribution` listed (all
public in values::program/query_tokens at the tip, moved whole). `span` is relations' `Span`, which no listing defines
(needs relations).

## Not blocking
- N1. Decision 1 says "headings taken from the plan per B8" while api.txt:47 keeps `Checked::Lowered.headings`. The
  line is right to stay (a caller reads it today, `sdk/.../query/run/schemas.rs:26`; contracts are not dropped for
  losing a caller without the owner) but the recommendation contradicted the listing. Fixed: kept until lint's
  `rows` is proved to give the same headings on the 45 frozen answers; their removal is in decision 1 for the owner.
- N2. Live row 45 ("RyoQL lets a rule be written as a per-candidate check") depends on ryoql's grammar and checks and
  was missing from section 7. It survives: the syntax adapter and the checks are carried unchanged; it is at risk only
  if decision 1 deletes the older lowering, which then must accept the 22 rewritten rules identically. Added.
- N3. Parked row 13 needs the parse outputs Send + Sync: `RuleProgram::Parsed(Arc<..>)`, `ParsedModules(Arc<..>)`; no
  `Rc`/`RefCell`/`Cell` in values' program, query_syntax, query_tokens, query_bindings (grep at the tip). Holds; noted.
- N4. "Crossed once per request" (5b, 9) was wrong for fragments: the catalog is read once per catalog per round, the
  rules once per load. Corrected; CROSSED stays "per request" (the coarsest of the two; nothing per file, row or cell).
- N5. One concept twice: `FragmentText` (new) and `QueryModuleSource` (the SDK's) are both "a module's id and text".
  After B2 ryoql's signatures no longer use `FragmentText`; it stays on the listing only because programs names it
  (api.txt:33) and is marked to go (needs programs).
- N6. `Checked::Deferred` with observations: today `typecheck_kinds` answers the held `CheckError` (`use_case.rs:159`);
  plan's `judge` answers `PlanError`. Who refuses that case is unstated on plan and validate (needs other sheets).
- N7. `ParameterName` (`values::plan_parts`, to operators by review B1) is defined only as `ryo_programs::ParameterName
  [new]` (programs api.txt:37); ryoql (below programs) cannot name it, so `PlanParameter` is listed without field types.

## Performance trace (live rows touching ryoql; the spike's lesson: nothing per cell)
| Row | Hot path through the fixed draft | Survives? |
|---|---|---|
| 40 | winnow adapter behind `SyntaxPort`, in process, typed programs to plan; one `dyn` call per text at load (about 413 rules + modules for Python), each doing a whole parse | yes |
| 8 | `ParseUseCase::modules` once per catalog (cached by `identity()` per round, as `module_catalogs`), `rules` once per load; `ParsedModules` an `Arc` map shared by every rule | yes after B1, B2; the drafted single `parse` lost the per-round sharing |
| 10 | catalog digest computed once per catalog, keyed by `identity()` | yes after B1; lost as drafted (no access to the catalog) |
| 1 | the lint path calls `modules`/`rules`, never `check` | yes |
| 45 | grammar and checks carried unchanged | yes; at risk only under decision 1's deletion |
| 13 (parked) | Arc-shared, no Rc | yes |
No ryoql call is per file, step, row or cell; no table type crosses it, so the spike does not gate it.

## Needs other sheets
- domain/programs: `PackSource.fragments` becomes `&ryo_ryoql::QueryModuleCatalog`; load calls `ParseUseCase::modules`
  (once per catalog per round, keyed by `QueryModuleCatalog::identity`) and `rules`; on `Err(UnreadFragment)` every
  rule of the pack is refused `Unread { reason }` with today's text `module {id}: {error}`; then ryoql drops
  `FragmentText`. Import `ParameterName` from operators instead of defining `ryo_programs::ParameterName`.
- domain/plan: `judge` reads `CheckedQuery.parameters` (no call into ryoql privates) and `.observations`; state what
  it answers for observations with `outcome: Deferred(error)` (today: the held error).
- inbound/validate: the same Deferred case; builds `Uncompilable`'s `RefusedQuery` from ryoql's listed fields.
- domain/relations: `Span` (and its `Offset`) on its listing: `RefusedQuery.span` names it.
- domain/operators: `ParameterName` (values::plan_parts, review B1) on its listing.
- inbound/lint, edges/sdk: replace `modules.rs`/`call_cache.rs`'s crate-private access with `RyoQlQuery::modules()`
  and `QueryModuleCatalog::{identity, sources}`.
