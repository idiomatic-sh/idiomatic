DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md): build 139's mechanisms move behind the contract, never redesigned: M8 binding and the reader-plan merge run per worker at execute's `open` (decision 2); M9 plans split per query and lowered per catalog (decisions 3, 7); M10 language facts asked at `open` (decision 5); M11 producers carried with their text (decision 4). Each is stated in the sheet's decision (its MOVE line) and the listing.
DATAFLOW 29 Nov (bead ryo-fmx3.1.13.23.4.132): the load calls the operators' `Profile::query` per rule text (check_session/replay/batch.rs:236) (api.txt `# DATAFLOW` CALLS line).

```
BEAD: <id>            WORKTREE: <the new branch's worktree>
CRATE: crates/ryo/crates/domain/idiomatic-sh-ryo-programs
SHEET: build/ports/stage2/contracts/domain/programs/{sheet.md, api.txt, moves.tsv, tests.tsv}  (evidence repository; C below)
1. MOVE (moves.tsv, 54 rows: 18 rewritten, 12 restored-133, 5 restored-main, 19 left-behind; 5 rows are new files)
   f0219b3b3  crates/ryo/crates/engine/src/inbound/use_cases/load/{interface, types, use_case, service}.rs
                                                                       -> src/load/{interface, types, service}.rs     restored-133 (Load, infallible)
   f0219b3b3  .../load/{acceptance.feature, acceptance.rs, use_case_test.rs, use_case_test/*/test.rs}
                                                                       -> src/load/{acceptance.feature, acceptance.rs, service_test.rs}   restored-133 (restated)
   f0219b3b3  .../engine/src/domain/lowering/types.rs 150-174, domain/programs/types.rs -> load/types.rs (RefusedRule, RuleRefusal),
                                                                          load/programs/value.rs (Programs + its compile_fail doctest)
   2a207464c  crates/ryo/crates/executor/src/check_session.rs 43-45, 56-69, 87-133, 250-263, 313-359, 549-600, 601-706
                                                                       -> load/{types, service}.rs, load/programs/value.rs   rewritten (bound once at load)
   2a207464c  .../check_session/replay/batch.rs 82-148, 205-238; check_session/query.rs 40-80; check_session/refusal.rs 7-70;
              finish.rs 490-497 (emits)                                -> load/service.rs, load/types.rs (RuleSource, RuleRefusal, BoundEmit)
   2a207464c  .../check_session/kinds_test.rs                          -> load/service_test.rs                      rewritten (through load)
   f4ae3bd802 crates/ryo/crates/execution/{compile_rules use_case_test.rs 99-135, rule_compilation service_test.rs 40-174,
              compile_rules and prepare acceptance.feature, tests/boundary_contract/compiled_rules/test.rs}
                                                                       -> load/{service_test.rs, acceptance.feature}   restored-main (restated)
   MOVED check_session.rs 951-991 (per-worker bind and ReaderPlan merge) to execute's `open` (M8); refusal.rs 73 (Planned); plan_load.rs 19-95
               (from_typed: plan's logical + operators' prepare); sdk_request.rs 13-77 (producer texts copied in); B133 LoadError and
               load fixtures; B133 test module files. Not here: lower.rs is ryoql's and plan's; batch.rs 149-204 is plan's (the cut);
               requirements and reader_declaration are application/screen's; the file half of Bound is application/execute's.
2. BUILD TO api.txt (82 listing lines above NO LONGER PUBLIC: 72 USE CASES, 2 PORTS, 8 FACTORIES; counted as the non-comment,
   non-empty lines before `# NO LONGER PUBLIC`, 76 `pub` and 6 `impl` lines). The built crate's generated listing must equal it.
   Files exactly as sheet 5t "Files": lib.rs, load.rs, load/{interface, service, service_test, types}.rs, load/programs/{value,
   value_test}.rs, plus load/acceptance.{feature, rs} for the restated scenarios; no errors.rs, constants.rs, collections/ or
   fixtures/. LoadService<E: LoadEnv> with Parse, Lower, Prepare (form B, SURFACE 28 Nov); impl needs E::Prepare: Send.
   Load, in order, once per call: ryoql parse per pack (modules once per catalog), one Lower::lower over every pack, Lower::logical,
   a dictionary layer with the linked languages' fixed names reserved first, Prepare::prepare, the cut's crossing keys interned,
   freeze; then reads/reads_unclaimed, input/input_unclaimed and crossings per rule and language. Nothing filled later: no
   OnceLock, Mutex, Rc or RefCell in the crate.
3. MAY IMPORT: idiomatic-sh-ryo-table, idiomatic-sh-ryo-symbols, idiomatic-sh-ryo-relations, idiomatic-sh-ryo-operators,
   idiomatic-sh-ryo-ryoql, idiomatic-sh-ryo-plan. Outside: none. Not language (languages enter as LinkedLanguage data), not executor.
4. TESTS (tests.tsv, 35 rows): 5 carried (the tip's 5 kind tests through load), 20 restated (main's 4 compile_rules rows, 2
   rule_compilation rows, 3 scenarios, 2 boundary-contract tests; build 133's 4 load scenarios and its 4 test files; the Programs
   compile_fail doctest), 10 new (Send + Sync and sharing, nothing changes after load, one parse per text for observing rules, one
   bad rule refuses only itself, typed refusal at load, crossings equal the tip's, reads_unclaimed, host declarations merged by name,
   one plan across catalogs, end to end). No allocation or crossing test of its own: load is once per call and the Programs reads
   are indexes into flat arrays (sheet 9).
5. PERF TO HOLD: perf-gains.tsv rows 1 (one lower per call), 6 (one admission: lint calls load once), 8 (one lowering per load, no
   group-of-two threshold), 13 (parked 89d13a19e: Programs Send + Sync, bound once at load, no per-worker bind; ten-worker
   preparation 1.637 s -> 0.351 s), 25 (in process, no encoded plan), 32 and 41 (prepare inside load, built complete), 49
   (Programs fixed, screen computes requirements once per load and language); 46 and 48 lost (the load contract restored; no plan
   cache, decision 1). Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139
   re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED.
   Gate cells: start-up (Python 317.9 ms at build 139; best measured 74 ms; TypeScript, Rust), the ten-worker wall and one-edit
   cells at build 139 or better beyond noise; G1 instructions in ryo_programs and the total no more than +0.2% (fastapi, dagster,
   hono, ripgrep, root); G2 peak at build 139 or better beyond noise; G3, G4 hold.
   EXPECTED IMPROVEMENTS this crate carries (gate-outcome.md): the double admission removed (bead ryo-fmx3.1.13.19; RUF100's
   re-lowering 64 ms and the empty epoch 19 ms: Python start-up about 235 ms, estimate); the frozen prepared set shared by every
   worker (row 13: fastapi prep 1.637 -> 0.351 CPU-s at ten workers, ten-worker wall targets 0.276 / 0.842 / 1.090 / 1.668 s).
6. TASTEMAKER (tm-entries.md): crate-programs, domain-programs (contracts = [], item-trait = []), internal-package-allowlist (table,
   symbols, relations, operators, ryoql, plan), static-domain-interfaces, env-beside-struct (LoadEnv in load/service.rs),
   no-cell-copies, crate-layers (programs above plan, below language and scheduler).
7. DONE WHEN (C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts):
   cargo public-api -p idiomatic-sh-ryo-programs -sss > /tmp/ryo_programs.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_programs /tmp/ryo_programs.api   prints nothing (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations)
   cargo test -p idiomatic-sh-ryo-programs    (the rows of tests.tsv whose destination is in this crate pass, by name; none ignored; the compile_fail doctest fails to compile)
   cargo tree -p idiomatic-sh-ryo-programs --edges normal --depth 1 | grep -o 'idiomatic-sh-ryo-[a-z_-]*' | sort -u    prints exactly operators, plan, programs, relations, ryoql, symbols, table
   git grep -n -E 'OnceLock|Mutex|RefCell|Rc<' -- crates/ryo/crates/domain/idiomatic-sh-ryo-programs/src    prints nothing
   git grep -n -E 'check_session::(Program|Schedule|bind|Bound)|from_typed|prepare_rules|prepared_rule' -- crates/ryo    prints nothing
   tm check crates/ryo    passes the section 6 entries with no new violation
   gate-nocopy.md G1 (ryo_programs row), G2 print PASS; start-up and the ten-worker wall within build 139
8. DO NOT: add a public item that is not in api.txt; cache plans across calls; bind once at load for every worker (M8: per worker, at `open`); merge the split plans anywhere but `open` (M9) or split the one plan per
   rule or merge plans per reader; copy a producer's text into an observing rule; give load an error type; import language; hold
   Parse, Lower or Prepare as `dyn`.

DECIDED: DECISIONS.md 8.1, accepted 29 Nov (owner: accept all picks for now): one load per lint call; lint may keep Programs for an equal next call; no plan cache in programs
DECIDED: DECISIONS.md 8.2, accepted 29 Nov (owner: accept all picks for now): reads bound per language at load, with the linked languages in the request
DECIDED: DECISIONS.md 8.4, accepted 29 Nov (owner: accept all picks for now): an observing rule names its producers by RuleId, without their text; sdk_request.rs 13-77 left behind
DECIDED: DECISIONS.md 8.5, accepted 29 Nov (owner: accept all picks for now): programs owns LinkedLanguage and Supply as data; the language answers them once, at link
DECIDED: DECISIONS.md 8.7, accepted 29 Nov (owner: accept all picks for now): one plan across module catalogs: plan's lower takes every pack of the load
Not blocking: 8.5 (host declarations merged by name, a separate load per distinct shape) was made 28 Nov; sheet decision 3 (one
merged plan) is settled on plan's side by review B4.
```
