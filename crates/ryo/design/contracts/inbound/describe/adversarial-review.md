DROPPED 29 Nov (owner: "crate? delete both.")
# Adversarial review: inbound/describe (bead ryo-fmx3.1.13.23.4.69, 28 Nov 2026)
Reviewer: fresh, wrote nothing here. Read: COMMON.md, this sheet.md and api.txt in full, review.md, perf-gains.tsv,
domain/table/spike.md, and the listings this one names (operators, relations, language, table, plus sdk and cli as
callers). Code read at TIP 2a207464c with `git show` only. Checks before edits: quotes 1560/0, graph 21/0, types 577 with
1 pre-existing failure (`Corpus`, lint vs corpus, not this sheet).

## Blocking

**X1. An operator's written word is defined on no sheet, and the draft depends on it twice.**
`OperatorSummary.name` (api.txt:61) and `ryo_operators::OperatorDescription.name` (operators api.txt:130) are now the
typed enum `ryo_operators::OperatorName`, but no listing gives its text. Today the text comes from two crate-private
functions in query_language, `operator_name(QueryOperator) -> &'static str` and `operator_named(&str) ->
Option<QueryOperator>` (2a207464c `query_language/src/domain/syntax/constants.rs:25` and `:66`); the tip's
describe_operator matches text against text (`.find(|description| description.name == request.name)`,
`describe_operator/use_case.rs:30`). Without the word, `describe_operator` cannot resolve a request and no edge can
print `ryo operator list` byte for byte. The sheet treated this as "for now `Box<str>`, settled", which hides a missing
contract. Fix (here): the sheet states it as a precondition of the build, the request line and decision 2 name the two
calls. Fix (operators): see "Needs other sheets" 1.

**X2. Resolving by `named` alone would describe `base`.** `OperatorName` has 35 names: the 34 a query writes plus `Base`
(operators api.txt:118), and `CatalogUseCase::operators` answers the 34 (operators api.txt:27). The tip's lookup runs over
`OPERATORS` (`values/src/domain/query_operators/constants.rs:14`, 34, no base), so `ryo operator describe base` is
`UnknownOperator` today. If `named` covers all 35 names, the draft would hand `Base` to `CatalogUseCase::describe`, which
has no description for it at the tip. Fix (applied): resolve as `OperatorName::named(text)` kept only when
`catalog.operators()` contains it, the same shape as `resolve` (`known.contains`); new proof row `base_is_refused`.

**X3. `Send + Sync` does not hold for the operator pair as drafted.** The four use-case traits are `Send + Sync` (kept,
api.txt:23-30); `ryo_operators::CatalogUseCase` has no such supertrait (operators api.txt:25). `impl<C: CatalogUseCase>
ListOperatorsUseCase for ListOperatorsUseCaseImpl<C>` does not compile without `C: Send + Sync`. Fix (applied): the two
structs are bounded `C: ryo_operators::CatalogUseCase + Send + Sync` (`CatalogUseCaseImpl` is a unit struct, so the bound
costs no caller anything). The relation pair is fine: `LanguagePort: Send + Sync` (language api.txt:119).

**X4. The SDK's re-export of these types breaks the one product caller.** sdk api.txt:152 and :157 re-export
`ryo_describe::{..}` under today's SDK names. With a typed `OperatorSummary.name`, Tastemaker's
`CatalogName(operator.name.0)` (2a207464c `tastemaker/.../adapters/ryo/adapter.rs`, the operators arm) and
`name: ryo::query::OperatorName(name.0.clone()),` (`adapter.rs:209`) stop compiling; and `Reading`, `Reason`, `Choice`,
`Requirement` do not exist in ryo_describe (here: `RelationReadability`, `AbsenceReason`; `OptionLine` and
`FieldRequirement` are the operators'), and `OperatorDescription`, `Purpose`, `Example`, `FieldDescription`,
`FieldName` are ryo_operators', not ryo_describe's. Not fixable here: "Needs other sheets" 2.

## Not blocking

**N1. `LanguageName` is the relations listing's** (relations api.txt:190), not the language listing's: api.txt's owner
footer and sheet 5d and 9 said language. Fixed.
**N2. `NameText` is ryo_table's** (table api.txt:90; `reason_name` answers `ryo_table::NameText<'static>`, relations
api.txt:149). Sheet 9 said it was symbols'. Fixed: no `symbols` import, and `table` is already imported.
**N3. The import list missed what the code calls**: `kind_name` (values `descriptions/service.rs:41` via relations
api.txt:214), `NameRef` (relation_lookup `service.rs:20`), `Class` (describe_relation `use_case.rs:59`), and from the
language listing `RelationList`, `RelationAnswer`, `Absence`. Fixed in sheet 9.
**N4. "Crossed once per request" is wrong for `tm explain`'s export.** `explain/use_case.rs:349-361` (tip) calls
`catalogued` per catalog entry: 80 relation describes and 34 operator describes in one command, each re-listing the
catalog; at the tip each operator describe builds all 34 descriptions to find one (about 1,156 per export). Off every
timed path (no benchmark runs `tm explain`), so not a perf row; but the sheet's crossing line now says so, and the
typed lookup (X1/X2) makes it one description per call.
**N5. `RelationAnswer` is listed with no fields** (language api.txt:208), yet this crate reads `language`, `absence`,
`unknowns` (describe_relation `use_case.rs:70-79`). "Needs other sheets" 3.
**N6. Decision 4 wrote `CatalogUseCase::operators().len()`**, a method without an instance; now
`CatalogUseCaseImpl::new().operators().len()`.

## Performance
perf-gains.tsv: 54 rows, none names inbound/describe in `crate`, none names a file of this concept in
`files_on_the_tip` (re-checked by grep for `use_cases/list`, `use_cases/describe`, `metadata`, `descriptions`,
`relation_lookup`, `resources/relation`, `resources/operator`). The spike's lesson (anything read or built per cell
through a contract is a cost) does not reach this crate: no table, column, row or cell crosses its interface;
`ColumnName` is a written name in a report. Tastemaker reaches it only from `explain` and `list`
(`git grep` of `.relations(`/`.operators(`/`.relation(`/`.operator(` in tastemaker core at the tip: explain, list and the
adapter's contract fixture), never from `tm check`, so rows 2, 17 and 52 are untouched. Generic over `L` and `C` means no
`dyn` crossing; the cost is per request (N4 aside), no allocation per row or cell. No measured gain is lost.

## Needs other sheets
1. **domain/operators**: add `pub fn ryo_operators::OperatorName::word(self) -> &'static str` and
   `pub fn ryo_operators::OperatorName::named(&str) -> Option<ryo_operators::OperatorName>`, moved from query_language's
   crate-private `operator_name`/`operator_named` (`syntax/constants.rs:25`, `:66`), so the word exists once; the words
   must be byte-identical to today's (`join`, `group-count`, ...). Say whether `named` answers `Base` (this crate filters
   by `operators()` either way). Optionally make `CatalogUseCase: Send + Sync` (then X3's bound can drop).
2. **edges/sdk**: api.txt:152/157 cannot re-export ryo_describe's types under today's names: either keep the SDK's own
   schema types and translate (as `schemas.rs` does today; the name printed through `OperatorName::word`), or rename
   and update Tastemaker's adapter. Fix the names that do not exist in ryo_describe (`Reading`, `Reason`, `Choice`,
   `Requirement`) and point the five operator description types at ryo_operators.
3. **outbound/language**: list `RelationAnswer`'s fields (`language: ryo_relations::LanguageName`, `absence: Absence`,
   `unknowns: &'static [ryo_relations::UnknownName]`) and `Absence`'s variants (`Reads`, `Because(AbsenceCause)`).
4. **domain/ryoql**: its parser names operators through operators' `OperatorName::named`/`word` (item 1), not a private
   copy.

## Applied to sheet.md and api.txt
X2, X3, N1, N2, N3, N4, N6 fixed in place, marked "ADV"; X1 recorded as a build precondition (decision 2 rewritten);
X4 and N5 left to the sheets above.
