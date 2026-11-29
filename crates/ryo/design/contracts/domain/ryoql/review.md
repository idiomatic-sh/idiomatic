# domain/ryoql: re-review against REVIEW-CHECKLIST.md (29 Nov 2026, bead ryo-fmx3.1.13.23.4.146)

Brief: briefs/rereview.md. Read: REVIEW-CHECKLIST.md, PATTERN.md, mechanisms.md, checks/review-prechecks.md, dataflow.md,
leaks.md, gate-outcome.md and this crate's sheet.md, api.txt, summary.md, brief.md, moves.tsv, tests.tsv; code read at
2a207464c (build 139) in /workspaces/idiomatic-public-benchmark. Scripts run from the contracts folder, before and after:
check-plain, check-types, check-quotes, check-graph, check-di, check-files, check-workorders, coverage, tests-coverage, leaks,
dataflow, decisions, check-ledger. Not run (brief): checks/stub-workspace.py and cargo. A4, A5, B4, I5 and K3 are judged from the
last stub-compile.md result (29 Nov re-run after the describe drop: 0 errors, 0 warnings, probe included) and my own reading; the
listing changed after that run, so the reconcile pass's stub compile and probe are what confirm them now.

Every change is tagged `[changed: REVIEW 29 Nov: <check>: ..]` (or `[new: REVIEW 29 Nov ..]`) in api.txt, sheet.md (new section
5r and the 5t Files tree), summary.md, brief.md, moves.tsv and tests.tsv.

## The table

| Check | Before | Rests on | Fix | After |
|---|---|---|---|---|
| A1 three sections then NO LONGER PUBLIC | PASS | api.txt `# USE CASES`, `# PORTS`, `# FACTORIES (not a contract)`, `# NO LONGER PUBLIC` | none | PASS |
| A2 one trait one method per use case; nothing else public but what signatures reach | FAIL | api.txt: `Syntax` (4 methods) under USE CASES, called by no crate outside ryoql; `Parse` 2 methods, `Check` 3; `CatalogContent` public while `content()`, its one maker, was private; `ObservationName` reached by no listed signature | `Syntax` to PORTS (A3); `content()` public; the written program listed, so `WrittenObservation.name` reaches `ObservationName`; `Check` gains `check/fixtures/contract.rs` beside `Parse`'s (use-case-methods' contract exception, tm-violations V31 wording) | PASS, read as use-case-methods reads it for a domain interface: owner decision DECISIONS.md 6.7 |
| A3 ports declared by the crate that uses them | FAIL | api.txt PORTS said "none: this crate needs no port" while `ParseService<S: Syntax>` and `CheckEnv::Syntax` need `Syntax` | `Syntax` under PORTS with its adapter `SyntaxService` and the fixture | PASS |
| A4 everything an implementer or consumer needs is public | FAIL (stub compile passed: stub bodies are `todo!()` and read no field, so it cannot see this) | plan's lowering, moved from plan_lowering, reads `WrittenProgram`, `FragmentProgram`, `LetStep`, `Expression`, `Select`, `Call`, `Filter`, `ImportDeclaration`, `QueryOrigin` and 21 more field by field (2a207464c plan_lowering imports 30 names from values program/query_syntax/query_tokens, e.g. expansion/service.rs:30, :114, :124, :137-145); all were opaque or unlisted. `PlanParameter.kind: ParameterType` private while plan's `judge` reads it; `ParsedModules::fragments` private while expansion reads the map (expansion/service.rs:38); plan builds `QuerySourceId` from a module path (:333-334), no constructor | the vocabulary listed verbatim with fields and variants (96 lines); `ParameterType` and the declaration types public; `fragments()` public; `From<QueryView> for QuerySourceId`; `QueryTrace` value for `QueryOrigin.trace` | PASS by reading; reconcile stub compile to confirm |
| A5 everything else private, each with a reason | FAIL | api.txt NO LONGER PUBLIC: `content` ("no caller outside needs it": the benchmark tool calls it, 2a207464c benchmark/src/outbound/engine/adapters/local/schemas.rs:71), `fragments`, `ParameterType`, `ParameterDeclaration`, `DeclaredType`, `TypeName`, `WrittenParameter` ("named by no signature": reachable as above) | those made public; `identity`, `CatalogIdentity` dropped (no reader left); `sources` reason restated (read by `ParseService::modules`); `BareWord`, `QuerySpelling` private with reasons; `CatalogSource` renamed | PASS by reading; reconcile stub compile to confirm |
| A6 one factory per adapter, only edges call | PASS | no factory function; `SyntaxService::new`, `ParseService::new`, `CheckService::new` are built only by the entries `Linter::new`, `query::run`, `query::validate`, `resources::run` (dataflow.dot n3, n5, n6, n13) | none | PASS |
| A7 built API will equal api.txt | FAIL | moves.tsv rows 195, 200, 202 move query_syntax, query_tokens 101-241 and query_bindings 1-49 path-only (every item `pub`), none listed: listing-diff.py would print each | each item listed public with its fields, private, or left behind (query_bindings' four types: no reader); `StepSpelling`'s text conversions dropped | PASS |
| B1 no public `Option` | PASS | check-plain: 0 | none | PASS (check-plain 0) |
| B2 no bare primitives | PASS | check-plain: 0 | none | PASS (check-plain 0; the vocabulary's names are newtypes) |
| B3 one definition per concept | PASS | check-types 0 | after adding the vocabulary, `AliasName`, `Expression`, `ColumnReference` collided with operators' REVIEW 29 Nov lines; `AliasName` is now operators' (`Alias::Written(ryo_operators::AliasName)`: operators is below ryoql and the plan's `SourceAlias` names it); operators renamed its two to `PlanExpression` (the tip's name) and `ExpressionColumn` in its own review | PASS (check-types: 826 types, 0 defined twice) |
| B4 every enum its variants, every struct its fields | FAIL | api.txt: `WrittenProgram`, `FragmentProgram`, `QueryOrigin` (types.rs plain data) and `PlanParameter` listed with no field | fields listed verbatim (program/types.rs:15-127, query_tokens/types.rs:223-241, query_bindings/types.rs:50-58) | PASS by reading; reconcile stub compile to confirm |
| B5 no layout word in a signature | PASS | no rows, cells or slots | the vocabulary brings `Columns` (RyoQL's written select list) and `Condition::Any(Vec<Vec<Condition>>)` (an `or` of conjunctions): syntax words, not storage layout; said in their tags | PASS |
| C1 long-lived deps through `new` | PASS | `SyntaxService::new(E::Operators)`, `CheckService::new(E::Syntax, E::Catalog)`, `ParseService::new(S)` | none | PASS |
| C2 no store across a method | PASS | check-di prints nothing for ryoql | none | PASS |
| C3 methods take only what they act on | PASS | `check(QueryRequest)`, `check_parsed(QueryRequest, &ParsedModules)`, `locate(&CheckedQuery, QueryView)`, `modules(&QueryModuleCatalog)`, `rules(&[&RuleText])` | none | PASS |
| C4 generic parameters; env trait when holding another crate's service | FAIL | api.txt `pub struct ParseService<S: ryo_ryoql::Syntax>`: a bound on the struct (PATTERN.md 7, form A: "no bound on the struct, the impls state it") | `ParseService<S>` | PASS |
| C5 `dyn` only at a once-per-call boundary | PASS | no `dyn` on any line | none | PASS |
| C6 only edges name concrete implementations | PASS | no concrete collaborator named in the crate | none | PASS |
| C7 a fixture in a few lines; a test drives the crate through fakes | FAIL | tests.tsv named no test driving `CheckService` or `ParseService` through a fixture; no fixture `Check` | tests.tsv: `check_through_fixtures`, `parse_through_fixture`, `check_contract` (with the fixture Check) | PASS |
| D1 spec matches namespace | PASS | tm-entries.md 65-67: `crate-ryoql`, `domain-ryoql` (`idiomatic.arch/domain`), allowlist | none | PASS |
| D2 destination files named by primitive | FAIL | check-files: moves.tsv:142-143 `src/check/acceptance.{feature,rs}` | the scenarios under the crate's tests/ (`tests/check/acceptance.*`, run by tests/bdd.rs); tests.tsv row moved with them | PASS (check-files prints nothing) |
| D3 behaviour one trait in interface.rs, impl in service.rs, no I/O | PASS | sheet 5t: syntax/, parse/, check/ each `interface.rs` + `service.rs` | none | PASS |
| D4 no file over the length rule; no catch-all names | FAIL | brief section 2 and sheet 5t put the tip's eight front modules (about 1,860 lines without tests) in `check/service.rs`; `syntax/service.rs` takes adapter.rs 1,160 + domain/syntax/service.rs 353; `syntax/constants.rs` 376 + 291; `syntax/types.rs` the vocabulary, about 750. The tip's adapter.rs is already over (asymptote lock: "has 596 lines, over the file-length limit") | the open choice in sheet 5t ("that split is the builder's") removed; the split put to the owner with a pick: private sibling concepts named for the tip modules, the vocabulary in three private concepts re-exported flat (no public item changes) | FAIL until DECISIONS.md 6.6 is answered (PATTERN.md has no primitive for a concept larger than one file except a private sibling concept with an interface) |
| D5 imports only what directions allow; IMPORTS = MAY IMPORT | PASS | check-graph 0; sheet 9 `IMPORTS: table, relations, operators` = brief 3 | none (the vocabulary names `ryo_relations::Integer`, `ryo_table::ColumnName`, `ryo_operators::AliasName`, all allowed) | PASS |
| E1 no open tm-violations row | PASS | V8, V21, V37, V38, V67, V68, V74, V82 FIXED; section 3's re-point row met by tm-entries 65-67, 242-243 | none | PASS |
| E2 `crate-ryoql` and spec entry at the new path | PASS | tm-entries.md 65, 66 | none | PASS |
| E3 old-path rules have new versions | PASS | tm-entries.md 242 (grammar-lists-every-parser), 243 (relation-columns-by-name) | none | PASS |
| E4 every new rule relied on is drafted | FAIL | tests.tsv row 39 relies on `lint-path-never-checks`, drafted nowhere (tm-entries.md has no such line); env-beside-struct, static-domain-interfaces, no-cell-copies, test-only-features, domain-dependencies are drafted | drafted in sheet 5t with intent, globs and a planted fault | PASS (tm-entries.md must carry it: Needs other crates) |
| F1 every live gain names a listed item that keeps it | FAIL | sheet 7 and brief 5: row 8 kept "under `QueryModuleCatalog::identity`", row 10 by `identity` and `sources`: both private | row 8 restated on `Parse::modules` once per `PackSource` (programs D9), `read_fragment`, `ParsedModules`, the catalog's `Eq`; row 10 is none of ryoql's (lint keys per rule text, decision 3) | PASS |
| F2 hot data stays in the store | PASS | no table type crosses (sheet 9) | none | PASS |
| F3 allocation and crossing tests where hot data is touched | PASS | brief 4: no call per file, row or cell (sheet 9) | none | PASS |
| F4 PERF TO HOLD | PASS | brief 5: gate cells, bar-cell rule (NF from nf139, medians of three, build 139 re-measured), G1 +0.2%, gate-outcome.md's "one lowering per load" (rows 1, 8) with the Python start-up estimate | none | PASS |
| G1 benchmarks still build and measure the same | FAIL | the benchmark tool calls `QueryModuleCatalog::content()` through the SDK (schemas.rs:71); it was private | `content()` public | PASS |
| G2 stderr keys and tracing events | PASS | ryoql emits none (sheet 8) | none | PASS |
| H1 owns one thing | PASS | api.txt and sheet 1: "RyoQL text in, checked query out" | none | PASS |
| H2 perf levers change inside the crate | PASS | sheet 7 aim 3: `read_fragment` and the parse half of row 40 alone; row 8's parse half here | none | PASS |
| I1 no open choice; DONE WHEN lines are commands | FAIL | check-workorders: brief.md:76; sheet 5t "that split is the builder's"; brief still listing describe/ (`-> src/describe/*`, DescribeService) | line 76 replaced by the two gate commands; the split sentence removed; describe lines removed; counts recomputed (253 moves rows, 196 listing lines, 43 test rows) | PASS (check-workorders prints nothing) |
| I2 moves cover every file, real ranges | PASS | coverage: 0 failures | three new rows (query_trace) | PASS (coverage 0 failures) |
| I3 tests carried or why not; contract tests per port adapter | PASS | tests-coverage prints nothing; Syntax contract run by SyntaxService and the fixture (tests.tsv 13-14) | new rows for Check's contract and the fakes | PASS |
| I4 DONE WHEN commands run as written | FAIL | brief.md:76 prose | `PRICE_BY_CRATE=1 MECH_PROJECT=<project> python3 .../price-root-split.py <tag>` and `bash .../window-nine.sh <tag> <spec> <rev> startup`, each with its expected result (the gate's own placeholders, as execute's brief writes them) | PASS |
| I5 contracts compile together | PASS (stub-compile.md, 29 Nov: 0 errors 0 warnings) | stub-compile.md lines 3-6 | not re-run (brief); new notations the stub generator must take: the `::{..}` variant groups (listing-diff.py documents them), `impl From<QueryView<'_>>`, `BTreeMap` field, `ryo_operators::AliasName` | to the reconcile pass |
| J1 quotes match code | PASS | check-quotes: 0 failures | none | PASS (1677 quotes, 0 failures) |
| J2 ledger fates | PASS | check-ledger: 0 failures | none | PASS |
| J3 summary matches listing | FAIL | summary.md showed `Syntax::grammar`, `Describe`, `DescribeService`, `QueryRequest.modules`, no `check_parsed`, `SyntaxService<O>`, `CheckService<S, C>`, `identity`/`sources` as the catalog's | API section rewritten from api.txt; decisions 6 and 7 added | PASS |
| K1 nodes and edges match listing | PASS | dataflow.dot n186-n196: Check, CheckEnv, CheckService, Parse, ParseService, Syntax, SyntaxEnv, SyntaxService and the three `new`; implements 592-594, calls 740-742, 792-794, builds 809-811 | `Syntax` is a port now: dataflow.py reads the sections (it counts 32 ports after) | PASS |
| K2 dataflow.py passes | PASS | 0 failures | none | PASS for ryoql (its 14 failures now are execute, programs, scheduler, cli lines changed by their own reviews today) |
| K3 composition probe | PASS (stub-compile.md section 1: probe asserts `LoadService<ParseService<SyntaxService<..>>, ..>: Load`, `CheckService<..>: Check`) | stub-compile.md | not re-run | to the reconcile pass |
| L1 no language concept | PASS | leaks: 0 | none | PASS (leaks: 0) |
| L2 no rule or linter concept | PASS | leaks: 0 | `WrittenTest`'s 17 comparison words are public now (`IntegerSuccessor`, `NaturalLessThan`, `FloatTextGreaterThanOrEqual` among them): the grammar's keywords (adapter.rs:816, :857, :893), no rule id; leaks.py passes them | PASS |
| L3 relations and words declared by languages | PASS | leaks: 0; ryoql names no relation (relations' `Catalog` answers them) | none | PASS |
| L4 benchmark packs read by no crate | PASS | leaks: 0; check-graph 0 | none | PASS |

Fails before: 16 (A2, A3, A4, A5, A7, B4, C4, C7, D2, D4, E4, F1, G1, I1, I4, J3).
Fails after: 1 (D4, owner decision 6.6); A2 passes subject to owner decision 6.7; I5 and K3 wait for the reconcile pass's stub
compile and probe.

## Needs other crates (for the reconcile pass)

1. **domain/programs**: `RuleRefusal` has no variant for a module catalog that does not read. The tip refuses every rule of the
   catalog with `module {id}: {error}` (executor check_session/query.rs:93, check_session.rs:330). Add
   `RuleRefusal::Module(ryo_ryoql::UnreadFragment)`, printed through ryoql's new `Display for UnreadFragment`.
2. **domain/plan**: reads the vocabulary now listed (`WrittenProgram` .. `Linking`, `ParsedModules::fragments`,
   `From<QueryView> for QuerySourceId`, `QueryOrigin { source_id, span, trace: QueryTrace }`, `QueryTrace::from(Vec<QueryTraceSite>)`).
   Its sheet should name these where its moved plan_lowering reads them, and its `SourceFrame` should make the trace with
   `QueryTrace::from`.
3. **tm-entries.md**: add `lint-path-never-checks` as drafted in ryoql sheet 5t (intent, globs, planted fault).
4. **edges/sdk**: re-exports `ryo::query::CatalogContent` and `QueryModuleCatalog` "with `try_new` and `content`": now true again.
   Nothing to change unless its sheet repeats the SURFACE pass's claim that `content` is private.
5. **reconcile stub compile and probe** (I5, K3): the new lines, including the two `::{..}` variant groups (`WrittenTest`,
   `WrittenFunction`), `impl From<QueryView<'_>> for QuerySourceId` and the `BTreeMap` field of `WrittenProgram`.
6. Done by domain/operators in its own review (no action): `AliasName` is operators'; its `Expression` and `ColumnReference` are
   `PlanExpression` and `ExpressionColumn`, so ryoql's written syntax keeps the tip's names.

## Owner questions (DECISIONS.md, in summary.md "Open")

- **6.6 File length** (D4). Pick: the tip's front modules, the parser's parts and the three vocabulary modules become private
  sibling concepts, code moved verbatim, re-exported flat; no public item changes.
- **6.7 A2 for a domain interface.** Pick: `Parse` (2 methods) and `Check` (3) stay, each beside its `fixtures/contract.rs`, and
  A2 reads for domain crates as Tastemaker's use-case-methods reads it.
