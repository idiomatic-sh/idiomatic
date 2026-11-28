# Adversarial review: inbound/validate (bead ryo-fmx3.1.13.23.4.68, 28 Nov)
Read: COMMON.md, this sheet.md and api.txt in full, review.md, perf-gains.tsv, domain/table/spike.md, the ryoql, plan,
relations, language, operators, sdk and cli listings (and the ryoql and plan sheets and adversarial reviews where they
speak of validate). Code at TIP 2a207464c and MAIN f4ae3bd802, read with `git show` only.

## Blocking
**B1. A query with observations whose check is `Deferred` has no route out** (sheet 5c lines 181-186; api.txt:27).
The tip answers the held check error: `Checked::Deferred(error) => return Err(error),` (typecheck use_case.rs:159),
which validate maps to `Refused`. In the draft `check` succeeds with `outcome: Deferred(e)`, plan's `judge` answers only
`PlanError` (plan api.txt:25, 81-84: no variant holds a `CheckError`), and validate maps only `PlanError`. A builder
must invent either a `PlanError` variant or a rule. ryoql's review N6 flagged it for plan and validate; neither answered.
Fix (applied): validate, after `check`, refuses `Refused { error: e.into() }` when `observations` is non-empty and
`outcome` is `Deferred(e)`, exactly the tip's branch; `judge` is never handed that case (plan states the precondition:
needs other sheets). With no observations `Deferred` is ignored, as on the tip (the plan that runs judges it).

**B2. `Uncompilable`'s `RefusedQuery` cannot be built from the listings** (sheet 5b line 178, 5c line 185; api.txt:36).
`RefusedQuery.span` is relations' `Span` (ryoql api.txt:92), which relations retires for `ryo_table::ByteSpan`
(relations api.txt:311, table api.txt:76): building it directly would make validate import the table crate, UNPROVEN
until the spike passes, for one span. And decision 2's "the span is the whole text" is today the SDK's `fn invalid`
(sdk `schemas.rs:154`), which decision 5 deletes with the 318 lines of mapping, so nothing would produce it.
Fix (applied): validate keeps the root text's length before it moves the request (`RyoQlQuery: AsRef<str>`, ryoql
api.txt:99) and builds `CheckError::Invalid { span: QuerySpan { 0..len }, message: plan_error.to_string() }`, turned
into the `RefusedQuery` by ryoql's own `From<CheckError>` (kind `Invalid`, origin `Unlocated`). No table import.
Needs ryoql to list `QuerySpan`'s fields and `ByteOffset` (the sdk listing, api.txt:198, already calls them ryoql's).

**B3. The oracle is not "carried as it is"; it is restated** (sheet 6 lines 219-220, 8 line 250). Its rows compare
the `Debug` of the SDK's own error (`validate_contract.rs:100-102`): 29 rows print `Invalid { span: QuerySpan .. }`,
`Located { origin, error }`, `Syntax`, `Type` or `UnknownRelation` (lines 109-136). Under decision 5 the SDK re-exports
this crate's `ValidateError`, which prints `Refused { error: RefusedQuery { kind, message: RefusalMessage(..), span,
origin } }`; the SDK sheet already says "restated" (sdk sheet.md:264). Two observable changes ride along: the SDK's
`located` hid an origin at `<query>` with no trace (schemas.rs:207-222), and an unlocated `UnknownKind` or
`Uncompilable` printed as `Invalid` over the whole text (schemas.rs:229-260). The 2 accepted rows keep their bytes
(same field names). Fix (applied): sections 6 and 8 corrected; decision 6 added for the owner (the gate as semantic
identity, proved row for row by a mechanical translation).

**B4. "Unchanged" for the benchmarks is false** (sheet 8 lines 245, 247; aim 2). Under decision 5 every caller edits:
the Ruff benchmark's `authored_queries_test.rs:36` and `:94-95` write `ValidateRequest { query, hosted:
Vec<HostDeclaration> }` (field becomes `text`, hosted becomes relations' `HostedRelation`); Tastemaker's
`adapter.rs:91-102` matches `ValidateError::Catalog` and `UnknownRelation` (become `Refused` by `RefusedKind`); the
replay test `sdk.rs:219,231` matches `Invalid`. Behaviour (accept/refuse) is the same. Fix (applied): the table names
the edits at each call site.

**B5. The impl line does not compile as listed** (api.txt:27). `ValidateUseCase: Send + Sync`, so the impl needs
`Self: Send + Sync`; `LowerUseCase` and `LanguagePort` carry `Send + Sync` (plan api.txt:24, language api.txt:127) but
ryoql lists `pub trait ryo_ryoql::CheckUseCase` without it (ryoql api.txt:20), while the tip's trait has it
(typecheck interface.rs:9). Fix (applied): the impl bounds `C: CheckUseCase + Send + Sync`, as plan's own impl bounds
its `C` (plan api.txt:30). Needs ryoql to restore the supertrait (then the bound is redundant, harmless).

## Not blocking
- N1. Stale text: api.txt:23 "two domain use cases and one value" and api.txt:43 "the generic `new(C, L,
  KindVocabularies)`" predate the review round's return of the port. Fixed to the port `G`.
- N2. `G` is taken by value. The SDK's `query::validate(&Languages, ..)` then clones `Languages` per call, as the tip
  already does (`entry.rs:22`, `languages.0.clone()`). A blanket `impl<T: LanguagePort + ?Sized> LanguagePort for &T`
  on the language listing would let an edge pass `&Languages`. Unmeasured, not a recorded gain; listed below.
- N3. Main asked `kind_vocabularies()` first and compiled only when it was non-empty (main use_case.rs:55-58); the tip
  and the draft always lower (the step count needs it). No change from the tip; noted in 5c.
- N4. Proof: a planted bug "a `Deferred` check with observations accepted" added to section 6's restated seam tests,
  and a row for it at the SDK seam.

## Performance (live rows; the spike's lesson: anything per cell through a contract is a cost)
No live row names inbound/validate. Each row touching what it composes, traced through the fixed draft:
| Row | Path through the draft | Survives? |
|---|---|---|
| 1, 8, 40 | the pack's lowering is `LowerUseCase::lower`, once per load, on the lint path; validate calls `judge` once per request over one query, as the tip's `keeper::lowered_plan`; it shares nothing with and blocks nothing on the pack path | yes |
| 17 | lint batches; Tastemaker's verdict step calls `ryo::query::validate` once per unproven definition (tm `use_case.rs:225`), serially, as today | yes (not on it) |
| 52 | the edge forgets composed services; `ValidateUseCaseImpl` holds two use cases and a port, no store, cache or pool | yes |
Crossings per request: `check` (inside it ryoql's one `dyn SyntaxPort` read per text, as today), `kind_vocabularies`
(one owned `KindVocabularies` built per call, as on the tip), `judge`, at most one `locate`; plus B1's match on
`outcome`, which reads a field. Nothing per file, step, row or cell; no table type crosses; no `dyn` in validate's
own types. Measured gains lost by the draft: none.

## Needs other sheets
- domain/plan: state `judge`'s precondition: it is never handed a `CheckedQuery` with observations whose `outcome` is
  `Deferred` (validate refuses that case first, B1); or give `PlanError` a variant holding the check's error.
- domain/ryoql: list `QuerySpan { pub start: ByteOffset, pub end: ByteOffset }` and `ByteOffset(pub usize)` (B2);
  restore `CheckUseCase: Send + Sync` as on the tip (B5).
- edges/sdk: the restated `validate_contract.rs` rows follow decision 6; the Ruff test, Tastemaker adapter and replay
  test edits of B4 are the sdk sheet's migration list.
- outbound/language (optional, N2): `impl<T: LanguagePort + ?Sized> LanguagePort for &T`, so an edge lends its
  `Languages` instead of cloning it per call.
