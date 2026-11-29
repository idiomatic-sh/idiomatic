DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
PICKS 29 Nov (owner: "sure whatever those look fine"; PENDING.md): Pick 2: the eight front modules, the parser's three parts (adapter.rs 178-449, 450-797, 798-1160), the grammar's operation shapes and the vocabulary's three tip modules become crate-private sibling concepts (moves.tsv, sheet 5t Files); no file over the length rule. Pick 3: `Parse` keeps two methods and `Check` three, each with its contract (A2 as reworded).
RECONCILE 29 Nov (bead ryo-fmx3.1.13.23.4.164; reconcile.md; sheet section "RECONCILE 29 Nov"): `RyoQlQuery::root` listed; `Alias` gone (`ryo_operators::SourceAlias`); the oracle DONE WHEN line is plan's command.
Owner, 29 Nov, on describe: "crate? delete both." (bead ryo-fmx3.1.13.23.4.131): the describe concept and the grammar description go; the moves.tsv, tests.tsv and api.txt lines that say `dropped: "crate? delete both."` are the instruction, and override any count or line below that still names them.

```
BEAD: ryo-fmx3.1.13.23.5.9            WORKTREE: /workspaces/ryo-build/ryoql   [changed: HANDOFF 29 Nov: was BEAD <id>, WORKTREE <the new branch's worktree>]
CRATE: crates/ryo/crates/domain/idiomatic-sh-ryo-ryoql
SHEET: build/ports/stage2/contracts/domain/ryoql/{sheet.md, api.txt, moves.tsv, tests.tsv}; design-ryoql-lowering.md  (evidence repository; C below)
1. MOVE (moves.tsv, 268 rows: 92 rewritten, 20 signature, 19 path-only, 137 left-behind; 30 rows are new files)  [changed: REVIEW 29 Nov: recounted]  [changed: RECHECK 29 Nov: I2: recounted from the file after pick 2's split, was 253 rows, 77 rewritten, 18 new]
   2a207464c  crates/ryo/crates/query_language/src/outbound/syntax/{interface, errors}.rs, adapters/winnow/{adapter, adapter_test,
              constants}.rs, fixtures/{contract, fake, fake_test}.rs  -> src/syntax/{interface, errors, service, service_test, constants}.rs,
                                                                          syntax/fixtures.rs, syntax/fixtures/contract.rs   signature / rewritten / path-only
   2a207464c  .../src/domain/syntax/*                                  -> src/syntax/{types, constants, service, service_test}.rs
   2a207464c  .../src/domain/{binding, checking, expanding, linking, observation_inputs, remapping, rooting, validation}/*
                                                                       -> src/{binding, checking, expanding, linking, observation_inputs, remapping, rooting, validation}/*
                                                                          (crate-private concepts that CheckService calls; each module's files as moves.tsv sends them)  [changed: RECHECK 29 Nov: I1: was "-> src/check/{service, service_test, types, errors, constants}.rs (private functions of CheckService)", which PICKS 29 Nov pick 2 (line 2 above), moves.tsv:42-142 and sheet 5t replaced]
   2a207464c  .../src/inbound/use_cases/typecheck/{interface 1-9, 25-31; use_case 1-51, 61-119, 130-133, 175-178; service 1-31, 89-113;
              errors; use_case_test; acceptance.*}                     -> src/check/{interface, service, types, errors, service_test}, tests/check/acceptance.*  [changed: REVIEW 29 Nov: D2]
   2a207464c  .../src/domain/kind_check/location.rs                    -> src/check/service.rs (Check::locate -> Attribution)
   2a207464c  .../src/domain/plan_lowering/types.rs 137-161            -> src/parse/types.rs (RuleProgram, UnreadQuery)
   (describe/* dropped: "crate? delete both."; left behind)  [changed: REVIEW 29 Nov: I1: was `-> src/describe/*`]
   2a207464c  crates/ryo/crates/executor/src/lower.rs 26-53, check_session/query.rs 83-97 -> src/parse/service.rs (ParseService::{rules, modules})
   2a207464c  crates/ryo/crates/values/src/domain/{program, query_syntax, query_tokens, query_bindings, query_requests}, observations/types.rs
              10-26 and 56-66, descriptions/types.rs 180-202, plan_parts/types.rs 6-7, plan_orders/types.rs
                                                                       -> syntax/types.rs and its four values, parse/parsed_modules, check/types.rs
   2a207464c  crates/ryo/crates/sdk/src/domain/query/{types, errors}.rs, resources/query/validate/schemas.rs 31-128, domain/observation/types.rs 1-21
                                                                       -> syntax/{ryo_ql_query, query_module_catalog, query_module_source}/value.rs,
                                                                          ryo_ql_query/errors.rs, syntax/types.rs, check/types.rs   rewritten (5h)
   LEFT BEHIND (design-ryoql-lowering.md: one lowering, plan's) every file of the 18 modules src/domain/{assembling, calling, combining,
               comparing, idioms, iterating, joining, lowering, planning, refusing, rendering, reshaping, resolving, rewriting, selecting,
               spanning, substituting, traversing} (64 files; their moved texts are domain/plan's rows: lowering/errors.rs 8-277,
               typecheck service.rs 32-88, assembling 170-280 and constants, planning's scope_of, comparing::constants::article);
               values/src/domain/{plans, written_rows, lineage} (10 files); typecheck/types.rs (Checked); use_case.rs 52-60 (computed),
               120-129 (lower_with_observations, Deferred); cases.rs 145-166 (lowering_builder); typecheck/keeper.rs and use_case.rs
               134-174 (typecheck, typecheck_kinds -> domain/plan, inbound/validate); outbound/catalog/** (CatalogPort removed, 5p);
               syntax factory.rs and fixtures/winnow.rs (V67); lower.rs 21-24 (PackTexts); every nu-hex module file.
               Not here: the rest of plan_lowering/** and kind_check/service.rs are domain/plan's rows.
2. BUILD TO api.txt (210 listing lines above NO LONGER PUBLIC: 189 USE CASES, 5 PORTS, 16 FACTORIES; counted as the non-comment,
   non-empty lines before `# NO LONGER PUBLIC`, 196 `pub` and 14 `impl` lines; RECHECK 29 Nov: I4: recounted after PROFILING 29 Nov
   added `RyoqlPoint` and the kit, was 196: 177, 5, 14). The built crate's generated listing must equal it: every moved vocabulary item
   (program, query_syntax, query_tokens) is public exactly as listed, with the fields and variants listed, or private as NO LONGER
   PUBLIC says. [changed: REVIEW 29 Nov: A4, A5, A7, B4: was 105 lines with the written program opaque]
   Files exactly as sheet 5t "Files": syntax/ (five values: ryo_ql_query, query_module_catalog, query_module_source,
   query_source_id, query_trace), parse/ (two values), check/; the front's eight modules (binding, checking, expanding, linking,
   observation_inputs, remapping, rooting, validation), the parser's three parts (program_text, program_line, conditions), the
   grammar's operation_shapes and the vocabulary's program, query_syntax, query_tokens are crate-private sibling concepts, each
   with its own tests, as sheet 5t lists them (DECIDED: PICKS 29 Nov, pick 2, ryoql 6.6). Services: SyntaxService<E: SyntaxEnv>
   (SyntaxEnv::Operators, SyntaxEnv::Instruments), CheckService<E: CheckEnv> (CheckEnv::Syntax, CheckEnv::Catalog,
   CheckEnv::Instruments), ParseService<S, I> (no bound on the struct; the impl bounds S: Syntax, I: Instruments); no Arc<dyn>.
   [changed: REVIEW 29 Nov: I1: describe/ and DescribeService gone; C4]  [changed: RECHECK 29 Nov: I1, C1, N49: was "the front's
   eight modules are private functions of check/service.rs .. (the file-length question is the owner's, DECISIONS.md 6.6; build to
   this until it is answered)", decided by pick 2 since; and the services without the kit (api.txt:268-285)]
3. MAY IMPORT: idiomatic-sh-ryo-table, idiomatic-sh-ryo-relations, idiomatic-sh-ryo-operators. Outside: winnow, thiserror, hashbrown.  [changed: PROFILING 29 Nov: + measure (idiomatic-sh-ryo-measure, the injected kit); dev: idiomatic-sh-ryo-measure with features ["fixtures"]]
   Not ryo_language (RenderContext goes with rendering), not matching (names_kind is operators' Compare), not values, not plan.
   Feature `fixtures` (the fixture Syntax, Parse and Check, and their contracts: syntax/, parse/, check/ fixtures.rs and
   fixtures/contract.rs), dev-only for callers. [changed: REVIEW 29 Nov: A2: Check gains its fixture and contract]
4. TESTS (tests.tsv, 44 rows, 2 of them dropped with describe: 10 carried, 6 restated, 26 new; RECHECK 29 Nov: I3: recounted from
   the file, the PROFILING row `ryoql_enters_every_point` included; the eight front harnesses run in their own concept's
   service_test.rs, pick 2; was "43 rows .. 11 carried .. 4 restated .. 18 new"). Carried: the eight front harnesses, syntax,
   winnow adapter 24 rows. Restated: the Syntax contract, typecheck's 10 refusal rows and 2 scenarios against check, the fixture
   Syntax, program's 5 rows on the values, the execution_domain `fails` row. New: DeclaredType rows, unknown parameter type refusal, CheckedQuery source/hosted/parameters, locate rows, no double
   parse, RefusedQuery bytes, Parse rows and contract with its planted bugs, the four values' rows, the 10 front rows of
   validate_contract.rs byte-identical, the oracle regenerated with the front's 30,543 answers unchanged, row 45's 22 texts; REVIEW
   29 Nov: check_through_fixtures and parse_through_fixture (the crate driven through fakes), check_contract, query_trace_rows,
   unread_fragment_text; the two Tastemaker rows, end to end, ryoql_enters_every_point. The typecheck scenarios run from tests/check/ under tests/bdd.rs. The
   older lowering's 20 tests / 85 rows are domain/plan's (restated against judge). No allocation or crossing test: no call is per
   file, row or cell and no table type crosses (sheet 9).
5. PERF TO HOLD: perf-gains.tsv rows 40 (parse in process into typed programs, no text plan), 8 (modules once per catalog per round,
   rules once per load, each module read once: Syntax::read_fragment per source, ParsedModules shared behind its private field;
   lint groups rules by the catalog's Eq through RyoQlQuery::modules), 1 (check stays off the lint path), 45 (grammar and checks
   unchanged), 13 (parse outputs Send + Sync). Row 10 is none of this crate's: lint keys per rule text and drops the whole-call
   memo (lint sheet row 10, decision 3). [changed: REVIEW 29 Nov: F1: rows 8 and 10 named `identity`/`sources`, which are not
   public (identity dropped)]
   Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139
   re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED.
   Gate cells: G1 instructions in ryo_ryoql and the program total no more than +0.2% against build 139 (fastapi, dagster, hono,
   ripgrep, root); the start-up cells (Python 317.9 ms, TypeScript, Rust) at build 139 or better beyond noise; G2 at build 139
   or better beyond noise, G3 no more than +0.5%; G4 holds. price-root-split.py's "lower" bucket split into ryo_ryoql and
   ryo_plan (sheet 8).
   EXPECTED IMPROVEMENTS this crate carries (gate-outcome.md): each module parsed once per load (row 8), part of the Python
   start-up cells, held at build 139 in this build (one admission, M48, and one lowering, M9, are later perf iterations)  [changed: PICKS 29 Nov: pick 14: one admission is a later perf iteration (mechanisms.md M48): was "start-up estimate (about 235 ms with one admission and one lowering)"].
6. TASTEMAKER (tm-entries.md): crate-ryoql, domain-ryoql, internal-package-allowlist (table, relations, operators),
   grammar-lists-every-parser (re-point of line 73: parsers = src/syntax/service.rs, src/program_text/service.rs, src/program_line/service.rs, src/conditions/service.rs, grammar = src/syntax/constants.rs; PICKS 29 Nov, pick 2),
   relation-columns-by-name (line 74 includes ryoql), static-domain-interfaces, env-beside-struct (SyntaxEnv, CheckEnv in
   service.rs), no-cell-copies, crate-layers (ryoql above operators, below plan). The asymptote lock entries keyed
   crates/query_language/** are re-keyed to the new path (sheet 8).
7. DONE WHEN (C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts):
   BUILDER (in the builder's worktree, against the generated stubs, BUILD.md section 2; these and only these finish the bead):  [changed: SCOPE-R1 29 Nov: S9: DONE WHEN split; the builder runs only the BUILDER half against the stubs]
      RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-ryoql --all-targets --all-features --offline   exits 0 with no warning
      cargo public-api -p idiomatic-sh-ryo-ryoql -sss > /tmp/ryo_ryoql.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_ryoql /tmp/ryo_ryoql.api   prints nothing (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations)
      cargo test -p idiomatic-sh-ryo-ryoql --features fixtures --no-fail-fast   every test that reaches no generated stub body passes, none ignored; each test that fails panics at a stub's `todo!()` (a path under the stub workspace), and build-notes.md lists it by name as STUB-GAP
   INTEGRATOR (bead .26 runs these in its per-layer check once this crate joins; the builder does not: they need real dependencies, the tree-built tm or images, domain/operators/trial.md:885):
      cargo test -p idiomatic-sh-ryo-ryoql --features fixtures    (the rows of tests.tsv whose destination is in this crate pass, by name; none ignored)
      cargo tree -p idiomatic-sh-ryo-ryoql --edges normal --depth 1 | grep -o 'idiomatic-sh-ryo-[a-z_-]*' | sort -u    prints exactly measure, operators, relations, ryoql, table  [changed: PROFILING 29 Nov: + idiomatic-sh-ryo-measure, the injected kit]
      git grep -n -E 'lower_with_observations|LoweringError|Checked::|Deferred|lowering_builder|keeper::|CatalogPort|winnow\(\)' -- crates/ryo    prints nothing
      git grep -n -E 'ryo_values::domain::(plans|written_rows|lineage|plan_orders)' -- crates/ryo    prints nothing
      cd /tmp && rm -rf ryo_plan_oracle && mkdir ryo_plan_oracle && cd - && cp C/../validate-oracle/oracle-span.tsv /tmp/ryo_plan_oracle/oracle-old.tsv && sed 's/ryo_sdk::/ryo::/g' C/../validate-oracle/zz_validate_oracle.rs > crates/ryo/crates/edges/idiomatic-sh-ryo-sdk/tests/zz_validate_oracle.rs && ORACLE_OUT=/tmp/ryo_plan_oracle/oracle-new.tsv cargo test -p idiomatic-sh-ryo-sdk --test zz_validate_oracle dump; rm crates/ryo/crates/edges/idiomatic-sh-ryo-sdk/tests/zz_validate_oracle.rs; cd /tmp/ryo_plan_oracle && python3 C/../validate-oracle/classify.py    prints `same` for every row but at most 707 `(a) computed -> keeper/other refusal` (decision A's 694 mutant + 13 plan rows) and the 20 `unplanned query` rows of validate decision 2 (design-ryoql-lowering.md section 3); the harness file is removed  [changed: RECONCILE 29 Nov (plan's REVIEW 29 Nov item 6): the same command as plan's brief, so both regenerate one oracle; was "python3 C/../validate-oracle/classify.py on the regenerated oracle    shows no change in the front's 30,543 answers"]
      tm check crates/ryo    passes the section 6 entries with no new violation
      for p in fastapi dagster hono ripgrep root; do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-root-split.py "$(git rev-parse --short=9 HEAD)" || echo "BREACH $p"; done   prints a CRATE ryo_ryoql line and the total within +0.2% of build 139 for each project and no BREACH line (gate-nocopy.md G1; run by the integrator)  [changed: RECHECK 29 Nov: I4, N12: was `MECH_PROJECT=<project> .. <tag>` with the projects in prose]
      bash /workspaces/ryo-poc-evidence/next/build/ports/images.sh $(git rev-parse HEAD) /workspaces/idiomatic-target/ryoql-landing-images && bash /workspaces/ryo-poc-evidence/next/build/codex/lane.sh window bash /workspaces/ryo-poc-evidence/next/build/tm-int/scripts/window-nine.sh gate-ryoql "b139=$REFERENCE_IMAGES@$REFERENCE_REVISION,new=/workspaces/idiomatic-target/ryoql-landing-images@$(git rev-parse HEAD)" startup && python3 /workspaces/ryo-poc-evidence/next/build/tm-int/scripts/window-table.py gate-ryoql-new   prints Python, TypeScript and Rust zero-file start-up at build 139 (gate-ryoql-b139, same window, medians of three) or better beyond nf139's noise floor (gate-outcome.md; run by the integrator)  [changed: REVIEW 29 Nov: I1, I4: was "gate-nocopy.md G1 (ryo_ryoql row) prints PASS; start-up within build 139 on the three languages"]  [changed: RECHECK 29 Nov: I4: was `window-nine.sh <tag> <spec> <rev> startup`: the arguments are now values, in window-nine.sh's list form (its usage, lines 4-8)]
8. DO NOT: keep or re-add any part of the older lowering; add a public item that is not in api.txt; parse in a domain crate other than
   through Syntax; call a factory; import plan, language, matching or values; hold Syntax or Catalog as `dyn`; change a refusal's text.
9. PROFILE (profiling.md; PATTERN.md section 9; REVIEW-CHECKLIST.md N; locked spec profiling-beads/6-ryoql.md)  [changed: PROFILING 29 Nov: new item]
   TAKES INSTRUMENTS: `SyntaxService::new`, `ParseService::new`, `CheckService::new`  [changed: RECHECK 29 Nov: N49, N56: + `ParseService::new(S, I)` (api.txt:272; profiling-beads/6-ryoql.md "Constructors after")]   each `I: ryo_measure::instruments::interface::Instruments` (generic, never dyn), or `E::Instruments` of its environment; the edge hands a clone of its kit (`ryo_measure::InstrumentsOff` in the product and gate images)  [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was `ryo_scheduler::GateKit` (every slot Off but RunCounters, O8); now `AllOff` in the product and every gate image, build 139's clock keys read in the measuring images (profiling.md 1.7)] [changed: SIMPLER 29 Nov: owner "simplify it"]
   POINTS: `ryoql.parse.modules` (`ParseModules`); `ryoql.parse.rules` (`ParseRules`); `ryoql.syntax.read` (`SyntaxRead`); `ryoql.syntax.fragment` (`SyntaxFragment`); `ryoql.syntax.bundle` (`SyntaxBundle`); `ryoql.syntax.root` (`SyntaxRoot`); `ryoql.check` (`Check`); `ryoql.check.parsed` (`CheckParsed`); `ryoql.check.link` (`CheckLink`); `ryoql.check.inputs` (`CheckInputs`); `ryoql.check.validate` (`CheckValidate`); `ryoql.check.locate` (`Locate`)
   NOT MEASURED AT A POINT: each place below is per cell, per row, per element or per token (or has no work of its own); measured out of process by crate
      Grammar productions (lines, steps, expressions): none: per-token
      Operator word lookup while parsing (`OperatorCatalog::find`): none: per-token
   SWAPPABLE PARTS: The parser (the winnow adapter behind `Syntax`) -> `ryo_ryoql::syntax::interface::Syntax` (existing, api.txt:245)
   OWNS: P38 (shared with plan, programs)
   BENCH: benches/performance.rs (divan, harness = false) through the crate's public `new` with `InstrumentsOff::new()` and its `fixtures`: `parse`, `check`, `syntax` over the crate's fixture queries, each at N and 4N printing ns-per-element, ns-per-element-4n, growth-percent [changed: SIMPLER 29 Nov: owner "simplify it"]
   LANDING GATE: none (no per-step point)
   MAY IMPORT gains: measure (idiomatic-sh-ryo-measure); dev: idiomatic-sh-ryo-measure with features ["fixtures"] (RecordingInstruments, CountingAllocator) [changed: SIMPLER 29 Nov: owner "simplify it"]
   DO NOT: time, count or trace anything outside the injected kit; import ryo_profile; build a kit or a tool inside the crate; put a point inside a per-cell, per-row, per-element or per-token loop  [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that": the real tools are `ryo_profile`'s (outbound/profile), was tools/profile_tools]
   DONE WHEN: (INTEGRATOR: bead .26 runs these once benchmarks (.25) has joined, since .25 builds `benchmark-collector profile --by-crate`; the builder runs none of them)  [changed: SCOPE-R1 29 Nov: S9]
   cargo bench -p idiomatic-sh-ryo-ryoql --bench performance -- --sample-count 3   exits 0 and prints the three growth measures for each bench
   benchmark-collector profile crate:ryo_ryoql --by-crate --observers all --out /tmp/ryo_ryoql-profile   exits 0 and writes /tmp/ryo_ryoql-profile/by-crate.json
   python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static domain/ryoql && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/ryo_ryoql-profile --crate ryo_ryoql   prints nothing

DECIDED: DECISIONS.md 6.4, accepted 29 Nov (owner: accept all picks for now): read_root kept, and the request's parsed modules are a second call:
`Check::check(QueryRequest)` parses the query's modules itself, `Check::check_parsed(QueryRequest, &ParsedModules)` reads only
the root (`Syntax::read_root`) and takes the parsed modules, as main's compile did (compile/use_case.rs:43, :55); `QueryRequest`
has no `modules` field (api.txt, PICKS 29 Nov); write a test that both calls answer equal `CheckedQuery`s for one bundle
Not blocking: ryoql sheet decisions 1 (older lowering deleted), 2 (report and kind check to plan), 3 (Parse its own concept) and 5
(the request's inputs) are settled; design-ryoql-lowering.md's A and D are plan's (DECISIONS.md 7.7; plan's start-up gate).
```
