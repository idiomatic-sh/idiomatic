# inbound/validate: re-review against REVIEW-CHECKLIST.md (29 Nov, bead ryo-fmx3.1.13.23.4.158)

Read: REVIEW-CHECKLIST.md, PATTERN.md, mechanisms.md, checks/review-prechecks.md (no failure for this crate), dataflow.md,
leaks.md, gate-outcome.md, and this crate's sheet.md, api.txt, summary.md, brief.md, moves.tsv, tests.tsv. Code read at
f4ae3bd802 and 2a207464c in /workspaces/idiomatic-public-benchmark (git show/grep only).
Scripts run from the contracts folder, before and after the fixes: check-plain, check-types, check-quotes, check-graph,
check-di, check-files, check-workorders, coverage, tests-coverage, leaks, dataflow, decisions, check-ledger. None prints
a line for inbound/validate, before or after (check-di, check-files and check-workorders exit 1 on other crates only).
Not run, per the brief: stub-workspace.py and the compiler. A4, A5, B4, I5 and K3 are judged from stub-compile.md and
from reading. stub-compile.md was re-run on 29 Nov after the describe drop: 29 crates, idiomatic-sh-ryo-validate among
them, a cold check of all targets with `-D warnings`, 0 errors 0 warnings, and the composition probe asserts validate.
No signature in this listing changed in this review, so that result still covers it. The reconcile pass reruns the
compile and the probe. That pass must also confirm ryoql's `RyoQlQuery::root`: see "Needs other crates" 1. It sits in
the body (sheet 5c), not in a signature of this listing.

| # | Before | Rests on | Fix | After |
|---|---|---|---|---|
| A1 | PASS | api.txt: `# USE CASES`, `# PORTS`, `# FACTORIES (not a contract)`, `# NO LONGER PUBLIC` | none | PASS |
| A2 | PASS | api.txt USE CASES: one trait `ValidateUseCase`, one method `validate`. The other lines are its request, report and error, and their 3 impls | none | PASS |
| A3 | PASS | `CheckPort` and `JudgePort` are declared here, the one crate using them. `LanguagePort` is outbound/language's, shared by project, lint and validate (stub-compile.md round 3) | none | PASS |
| A4 | PASS | stub-compile.md, 29 Nov re-run: 0 errors. Every type on the PORTS lines is public in ryoql (QueryRequest 101, CheckedQuery 100, CheckError 118, QueryView 57, Attribution 102), plan (JudgedQuery 95, PlanError 102) and relations (KindVocabularies 155) | none | PASS |
| A5 | PASS | No SURFACE-private line is needed: everything else is private by construction (the adapters are `pub(crate)`, moves rows 23 and 33). The NO LONGER PUBLIC lines each give a reason | none | PASS |
| A6 | PASS | One factory per adapter: `factory::ryoql` builds `CheckRyoqlAdapter`, `factory::plan` builds `JudgePlanAdapter`. Only edges call them (dataflow.dot: n6 and n13 build n249, n250, n248) | none | PASS |
| A7 | PASS | brief DONE WHEN line 1 runs listing-diff.py. The COUNT line was stale ("6 public items"): see J3 | COUNT made 23 lines | PASS |
| B1 | PASS | check-plain: 0 | none | PASS |
| B2 | PASS | check-plain: 0. Sheet 5c had `reason: u.to_string()` and `message: e.to_string()`, bare Strings into fields typed `RefusalMessage` | sheet 5c wraps each text in `RefusalMessage(..)` | PASS |
| B3 | PASS | check-types: 725 types, 0 defined twice | none | PASS |
| B4 | PASS | stub-compile.md: every enum and struct is written out with its variants and fields | none | PASS |
| B5 | PASS | No table, row, column or slot type in a signature (sheet 9) | none | PASS |
| C1 | PASS | `ValidateUseCaseImpl::new(ValidatePorts)`: the three ports go in once | none | PASS |
| C2 | PASS | check-di: nothing for validate | none | PASS |
| C3 | PASS | `validate(ValidateRequest)`, `check(QueryRequest)`, `locate(&CheckedQuery, QueryView)`, `judge(&CheckedQuery, &KindVocabularies)` | none | PASS |
| C4 | FAIL | The listing uses form C (`Arc<dyn ..Port>`, crossed once per query; PATTERN.md section 7; Tastemaker `use-case-ports`, V51 FIXED). But sheet 5d still described the generic `ValidateUseCaseImpl<C, L, G>::new(check, lower, language)`, and sheet 9 said "No `dyn` (generic impl)": the sheet contradicted the listing | sheet 5d rewritten to the listing; sheet 9 states where `dyn` is | PASS |
| C5 | PASS | `dyn` only on CheckPort, JudgePort and LanguagePort, once per query. None is a domain trait | sheet 9 wording (C4) | PASS |
| C6 | PASS | The factories are generic over `ryo_ryoql::Check` and `ryo_plan::Lower`. No concrete type is named | none | PASS |
| C7 | PASS | tests.tsv: `use_case_test.rs` runs over the CheckPort and JudgePort fakes (`fixtures/fake.rs`) and the language fake. Each fake passes its contract | none | PASS |
| D1 | PASS | tm-entries.md:162-164: `crate-validate` and `nu-hex-validate` (`idiomatic.arch/nu-hex`), plus the allowlist | none | PASS |
| D2 | PASS | check-files: nothing for validate (`src/cases.rs` is the allowed harness, check-files.py:17) | none | PASS |
| D3 | PASS | use case: `interface.rs` + `use_case.rs`. Each port: `interface.rs` + `factory.rs` + `adapters/<a>/adapter.rs`. No domain concept, no I/O | none | PASS |
| D4 | PASS | The largest file is `use_case.rs`, about 60 lines. No catch-all name | none | PASS |
| D5 | PASS | check-graph: 0. Sheet 9 IMPORTS (relations, operators, ryoql, plan, language) equals brief 3 MAY IMPORT | none | PASS |
| E1 | PASS | tm-violations.md V25 and V51 FIXED. The "missing crate-validate" row (197) is answered by tm-entries.md:162-163. Row 223 is allowed (errors.rs) | none | PASS |
| E2 | PASS | tm-entries.md:162-163 point at `crates/inbound/idiomatic-sh-ryo-validate` | none | PASS |
| E3 | PASS | No rule hard-codes a validate path. The `sdk` spec's re-exports and the lock files' `sdk/.../validate/types.rs` entries are edges/sdk's | none | PASS |
| E4 | PASS | This crate relies on no new rule: no cell is crossed, no env, no test-only feature beyond `fixtures` | none | PASS |
| F1 | PASS | perf-gains.tsv: no row names inbound/validate (sheet 7) | none | PASS |
| F2 | PASS | No hot data: no table type crosses this crate | none | PASS |
| F3 | PASS | No allocation test, with the reason given (brief 4, sheet 9). The crossing test is `each_collaborator_is_crossed_once_per_request` | none | PASS |
| F4 | PASS | brief 5 names G1 (`ryo_validate::` +0.2%) and G3, and the `query/validate` ratchet. It states the bar-cell rule as gate-outcome.md words it, and says "none of its own" and "EXPECTED IMPROVEMENTS: none" (gate-outcome.md assigns none) | none | PASS |
| G1 | FAIL | Sheet 8 placed the validate oracle in `sdk/tests/validate_contract.rs`. LEAK 29 Nov moved it to `tools/benchmark/tests/validate_contract.rs` (benchmarks/moves.tsv:1188) | sheet 8 row re-pointed | PASS |
| G2 | PASS | Validate emits no stderr key or tracing event (no `tracing` in the tip's use_case.rs) | none | PASS |
| H1 | FAIL | api.txt Owns: "the verdict on one RyoQL query: valid against the linked languages, and what a valid one uses". Sheet 1 also joined two things with "and" | both made "the verdict on one RyoQL query"; what it holds follows | PASS |
| H2 | PASS | No perf lever is carried | none | PASS |
| I1 | PASS | check-workorders: nothing for validate. By reading, two open choices remained: brief DONE WHEN "rustdoc JSON ... may stand in", and moves row 3 "restates or copies" | both settled | PASS |
| I2 | PASS | coverage: 0 failures, validate 5 own files plus the shared rows | none | PASS |
| I3 | FAIL | (a) tests.tsv rows 12-13 put the oracle at the SDK; LEAK 29 Nov moved it to tools/benchmark. (b) Main's 17 operator-example rows of `succeeds` had no destination: sheet 6 said only "belong at the SDK seam". The operator descriptions their texts came from were dropped with describe. (c) The SDK's schemas_test `succeeds` and `fails`, restated here by edges/sdk/tests.tsv:82-83, were not acknowledged | (a) rows re-pointed to tools/benchmark (benchmarks/tests.tsv:418-419). (b) new row `validate_accepts_each_operator_example` (SDK seam; texts copied as literals from f4ae3bd802 execution_domain operator/constants.rs `describe`). (c) noted in the `succeeds`/`fails` rows. Also added the SDK's neutral `validate_refuses_each_construct_from_its_own_query` row | PASS (b needs edges/sdk) |
| I4 | FAIL | brief 7: "passes the 11 tests" (there are 9 test functions; the 2 outlines are rows). The SDK `validate_contract` line ran "both oracle tests" in the wrong crate. The `cargo tree` line said "exactly the five crates" (its first line is the crate itself). Brief 4 counted 13 tests.tsv rows (there were 14). Sheet 5c used `request.text.as_ref()`, which `RyoQlQuery` does not list | names the 9 tests; the oracle command is now the benchmark tool's, plus the SDK's two; cargo tree output stated; row count 16; 5c reads `request.text.root()` | PASS (5c needs ryoql) |
| I5 | PASS | stub-compile.md 29 Nov: 0 errors, 0 warnings | none | PASS |
| J1 | PASS | check-quotes: 1666 quotes, 0 failures | none | PASS |
| J2 | PASS | check-ledger: 0 failures | none | PASS |
| J3 | FAIL | summary: "The three type parameters are fixed at build time"; "a query with observations whose check stopped early" (route gone); oracle "beside the SDK"; "sheet.md (366 lines) and api.txt (54 lines)". api.txt COUNT "6 public items" and "`StepCount` is plan's" (it is `ryo_operators::StepCount`, plan api.txt:171). Sheet 5b, 5e, 6, 7, 10.5 and 11 also said plan's StepCount, the generic form, or fakes of `Check`/`Lower` | each corrected and tagged `REVIEW 29 Nov` | PASS |
| K1 | PASS | dataflow.dot n243-n250: use case, two ports, impl, `new` and the two factories. Edges: n247 implements n246; n247 calls n244, n245, n65 (LanguagePort); n249 and n250 implement n244 and n245 and call n186 (Check) and n147 (Lower); n248 builds n247; the edges n6 and n13 build all three and call n246 | none | PASS |
| K2 | PASS | dataflow.py: 0 failures | none | PASS |
| K3 | PASS | stub-compile.md 29 Nov: the probe asserts validate, 0 errors, 0 warnings | none | PASS |
| L1 | PASS | leaks.py: 0. Language names appear only in sheet prose naming the benchmarks that reach the crate (section 8, G1) | none | PASS |
| L2 | PASS | leaks.py: 0. Rule codes (RUF100, SIM201) appear only in sheet prose citing oracle rows, never in a listing, fenced code or moved file | none | PASS |
| L3 | PASS | leaks.py: 0. Validate names no relation or kind. `kind_vocabularies()` comes from the language port | none | PASS |
| L4 | FAIL | This crate's work order ran the pack-reading oracle as an SDK test (brief 7, tests.tsv 12-13), so a Ryo crate read benchmark packs | re-pointed to tools/benchmark | PASS |

Fails before: C4, G1, H1, I3, I4, J3, L4 (7). Fails after: none in this crate's files. Two fixes depend on other crates
(below): I3(b) needs edges/sdk to carry one row, and I4/sheet 5c needs ryoql to list one accessor.

## Needs other crates (for the reconcile pass)
1. **domain/ryoql**: list `pub fn ryo_ryoql::syntax::ryo_ql_query::value::RyoQlQuery::root(&self) -> ryo_ryoql::QueryView<'_>`,
   the borrow of the root text, beside `modules()` (api.txt:72). Validate needs the root text's length before the request
   moves into `check`, for `Uncompilable`'s whole-text span (sheet 5c; decision 2; the SDK's `fn invalid`, schemas.rs:154,
   which had the `&str`). `RyoQlQuery`'s fields are private and it lists only `Display`, `modules` and `with_modules`.
   The other ways are `to_string().len()` (one allocation per call, against G3) or a counting `fmt::Write` (an always-`Ok`
   `fmt::Result` to discard).
2. **edges/sdk**: add to tests.tsv the row `validate_accepts_each_operator_example` with destination
   `crates/ryo/crates/edges/idiomatic-sh-ryo-sdk/tests/validate_contract.rs`. It holds main's 17 `Text::ExampleOf(<operator>)`
   rows of validate's `succeeds` (f4ae3bd802 core validate/use_case_test.rs:118 on). Their texts are copied as literals
   from `f4ae3bd802:crates/ryo/crates/execution_domain/src/domain/operator/constants.rs` (`describe`, line 47), because
   describe and `Example` were dropped (domain/operators api.txt:3). Also name the row in the SDK's DONE WHEN line for
   its `validate_contract` test target. Validate's tests.tsv already carries the row as owned by edges/sdk.
3. **edges/cli** (already noted in sheet 11): `query validate` composes `ValidateUseCaseImpl::new(ValidatePorts { .. })`,
   not `new(check, lower, languages)`. Confirm the cli sheet says so.

## Owner questions
None. C4's wording ("injected types are generic parameters") reads against form C, but PATTERN.md section 7 settles it.
That section admits `Arc<dyn ..Port>` at a boundary crossed once per call, and Tastemaker's `use-case-ports` asks for it
here, so this crate follows the pattern.
