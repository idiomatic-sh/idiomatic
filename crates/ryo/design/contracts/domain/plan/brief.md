DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md): build 139's mechanisms move behind the contract, never redesigned: M9 the reader-plan merge moves to execute's `open`, per worker. Each is stated in the sheet's decision (its MOVE line) and the listing.

```
BEAD: <id>            WORKTREE: <the new branch's worktree>
CRATE: crates/ryo/crates/domain/idiomatic-sh-ryo-plan
SHEET: build/ports/stage2/contracts/domain/plan/{sheet.md, api.txt, moves.tsv, tests.tsv}; design-ryoql-lowering.md  (evidence repository; C below)
1. MOVE (moves.tsv, 119 rows: 86 rewritten, 4 signature, 9 path-only, 3 restored-main, 17 left-behind; 17 rows are new files)
   2a207464c  crates/ryo/crates/query_language/src/domain/plan_lowering/{expansion, given, filters, operators, numbering, readers,
              context, shared, fixtures}                               -> src/expansion/{service, types, constants, service_test}.rs   rewritten
   2a207464c  .../plan_lowering/{axes, counts, semijoins, joins, pushdown}  -> src/passes/{service, service_test}.rs          rewritten / path-only
   2a207464c  .../plan_lowering/{service.rs, errors.rs, types.rs 1-136 and 162-200} -> src/lower/{service, types}.rs          rewritten / signature
   2a207464c  .../src/domain/kind_check/service.rs                     -> src/kind_check/{service, types}.rs (names_kind through Compare)
   2a207464c  .../inbound/use_cases/typecheck/{keeper.rs; use_case.rs 134-174; errors.rs 60-72} -> src/lower/{service, types}.rs (judge, UnknownKind)
   2a207464c  .../inbound/use_cases/typecheck/service.rs 32-88         -> src/typing/errors.rs (From<LocatedFault> for CheckError)
   2a207464c  the older lowering's texts and checks: lowering/errors.rs 8-243 -> typing/errors.rs, 244-278 -> typing/types.rs
              (ArgumentFault); assembling/service.rs 140-280 and constants.rs -> expansion (`inlined`); planning/service.rs 76-265
              (scope_of -> StepLocality); comparing/constants.rs (article); the refusal sites of rendering, spanning, substituting,
              refusing, comparing, calling, reshaping, traversing, resolving, joining, combining, iterating (ranges in moves.tsv)
                                                                       -> typing/service.rs and expansion/service.rs   rewritten (texts verbatim)
   2a207464c  crates/ryo/crates/values/src/domain/finish_plans/types.rs 22-144, service.rs 95-110, runs/types.rs 38-42
                                                                       -> lower/types.rs (Plan, PlannedRule, ...), expansion (readers), lower/rule_id/value.rs
   2a207464c  crates/ryo/crates/sdk/src/resources/linter/lint/{types.rs 21, schemas.rs 17, 29-38} -> lower/rule_id/{value, errors}.rs
   2a207464c  crates/ryo/crates/executor/src/lower.rs 76-249, finish/partition.rs, finish/session/demand.rs (7 ranges),
              check_session/{kinds.rs, refusal.rs 42, replay/batch.rs 149-204} -> lower/service.rs, partition/{service, types}.rs,
                                                                          kind_check/service.rs, lower/types.rs          rewritten
   f4ae3bd802 execution_domain/src/domain/kind_check/service_test.rs, query_language/src/domain/{cutting, planning}/service_test.rs
                                                                       -> kind_check/service_test.rs, partition/service_test.rs   restored-main (restated)
   LEFT BEHIND finish_plans/types.rs 145-159 (UnplannedReason); lower.rs 56-73 (ReadPack, Producer, Observation); check_session/shared.rs
               (per-reader re-merge: one pack plan, review B4); plan_lowering module files. The 18 older-lowering modules themselves are
               domain/ryoql's left-behind rows; FinishStep and the argument types are domain/operators'.
2. BUILD TO api.txt (111 listing lines above NO LONGER PUBLIC: 103 USE CASES, 0 PORTS, 8 FACTORIES; counted as the non-comment,
   non-empty lines before `# NO LONGER PUBLIC`, 107 `pub` and 4 `impl` lines). The built crate's generated listing must equal it.
   Files exactly as sheet 5t "Files": lower/ (public: Lower, LowerService<E: LowerEnv> with Compare, Catalog, Operators), and the
   crate-private concepts expansion/, typing/, passes/, kind_check/, partition/; fixtures.rs under `fixtures`. Lower::lower runs
   expansion, typing, passes, kind check, partition, in that order, once per request. Typing is the design's: StepColumns once per
   numbered step; TypingError one enum (texts verbatim); ArgumentFault a payload in typing/types.rs; LocatedFault local for the
   orphan rule. Argument reading (given, operators, filters) stays in expansion with its faults (design decision C). The cut
   matches the typed OperatorCall variants it needs: select, axis, antijoin, the joins (sheet decision 6 (a), made).
3. MAY IMPORT: idiomatic-sh-ryo-table, idiomatic-sh-ryo-symbols, idiomatic-sh-ryo-relations, idiomatic-sh-ryo-operators,
   idiomatic-sh-ryo-ryoql. Outside: rustc-hash, hashbrown, thiserror. Not language, matching, values, executor. Feature `fixtures`.
   Needs from operators (its work order): OperatorCall::inputs and their renumbering (finish_plans/service.rs 1-94), OperatorCatalog::shape.
4. TESTS (tests.tsv, 75 rows): 4 carried (axes, counts, semijoins, joins), 24 restated (vocabulary test, typecheck's 3 success rows
   against judge, main's 20 kind rows, main's 6 cut + 2 planning rows, the 19 case files holding the older lowering's 85 rows:
   refusal rows against judge, old-Operation rows dropped), 47 new (one judge row per refusal-table row, 33; judge order, headings,
   typed once; the 18 validate_contract rows that move to plan; the 45 frozen `query run` answers' heading and refusal rows; the
   oracle regenerated; RuleCut's three cases; the cut contract with its planted bugs; two cuts two nodes; one pack plan; literal
   interning; Observed marks; lower once per load; every shipped rule still loads). No allocation or crossing test: every call is
   per request and the table types named are load-time data (sheet 9).
5. PERF TO HOLD: perf-gains.tsv rows 1 (one pass over closed readers, per rule over its reached steps), 7 (RuleCut::FileLocal leaves
   the cross-file phase: dagster 1,245 -> 477 MiB), 8 (one lower per load), 16 (pushdown always runs), 20 (hash-consed steps, one pack
   plan), 23 (Crossing.subject), 35 (one StepNumber space), 40 (in process, no encoded pack); 27 and 46 lost, 53 parked (no room
   asked of this crate). Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139
   re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED.
   Gate cells: start-up (Python 317.9 ms at build 139, gates.tsv:3; TypeScript, Rust) at build 139 or better beyond noise with
   typing on the lint path (design decision D; a failure is fixed in typing's per-step cost, never a judge-only path); G1
   instructions in ryo_plan and the total no more than +0.2% (fastapi, dagster, hono, ripgrep, root); G2 peak at build 139 or
   better beyond noise (the dagster and fastapi cells carry row 7); G3, G4 hold; price-root-split.py's "lower" bucket matches
   ryo_plan and ryo_ryoql separately.
   EXPECTED IMPROVEMENTS this crate carries (gate-outcome.md): one lowering per load, with RUF100 lowered in the same batch as its
   410 producers (64 ms of Python start-up, trial-1/summary.txt:3); with programs' one admission, Python start-up about 235 ms
   (estimate; best measured 71.9-74.1 ms, not restored: batch lowering 95-98 ms and typing 103 ms stay).
6. TASTEMAKER (tm-entries.md): crate-plan, domain-plan, internal-package-allowlist (table, symbols, relations, operators, ryoql),
   fact-reads-through-lookup (re-point of line 70 to crates/domain/idiomatic-sh-ryo-plan/src/**), relation-columns-by-name (line 74),
   static-domain-interfaces, env-beside-struct (LowerEnv in lower/service.rs), no-cell-copies, crate-layers (plan above ryoql, below programs).
7. DONE WHEN (C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts):
   cargo public-api -p idiomatic-sh-ryo-plan -sss > /tmp/ryo_plan.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_plan /tmp/ryo_plan.api   prints nothing (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations)
   cargo test -p idiomatic-sh-ryo-plan --features fixtures    (the rows of tests.tsv whose destination is in this crate pass, by name; none ignored)
   cargo tree -p idiomatic-sh-ryo-plan --edges normal --depth 1 | grep -o 'idiomatic-sh-ryo-[a-z_-]*' | sort -u    prints exactly operators, plan, relations, ryoql, symbols, table
   git grep -n -E 'finish::partition|lower::query_parts|query_batch|from_typed|SharedSteps|kinds::unknown|MatchingUseCaseImpl' -- crates/ryo    prints nothing outside crates/ryo/crates/domain/idiomatic-sh-ryo-plan
   the 45 frozen answers of the command line's query run command test pass unchanged
   python3 C/../validate-oracle/classify.py over the regenerated oracle    shows only design section 3's named classes changing
   tm check crates/ryo    passes the section 6 entries with no new violation
   gate-nocopy.md G1 (ryo_plan row), G2 print PASS; start-up at build 139 or better beyond noise on the three languages (gate-outcome.md)
8. DO NOT: add a public item that is not in api.txt; keep a second lowering or a judge-only path; merge plans per reader or per worker;
   compute the cut from a run (exec.schema) instead of OperatorCatalog::shape; add a per-call read to operators for the cut; change a
   refusal text; import language, matching or values; hold Compare, Catalog or OperatorCatalog as `dyn`.

DECIDED: DECISIONS.md 7.1, accepted 29 Nov (owner: accept all picks for now): the cut is the plan's, PlannedRule.cut, with operators' OperatorCatalog::shape; partition/ and demand.rs rows
DECIDED: DECISIONS.md 7.3, accepted 29 Nov (owner: accept all picks for now): plan answers steps, headings or the refusal through judge; inbound/validate assembles the report
DECIDED: DECISIONS.md 7.5, accepted 29 Nov (owner: accept all picks for now): restate main's 20 kind rows and 8 cut rows, write the cut test; main's optimizer tests recorded as not carried
DECIDED: DECISIONS.md 7.7, accepted 29 Nov (owner: accept all picks for now): design A: computed columns typed and checking continues; up to 694 + 13 oracle mutant rows change
Not blocking: sheet decisions 4 (one pack plan, settled by review B4) and 6 ((a), made 28 Nov). Sheet decision 2 now keeps
argument reading in plan (design-ryoql-lowering.md decision C, sheet 5g; CONSIST 28 Nov).
```
