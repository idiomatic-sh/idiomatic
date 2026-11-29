DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
PICKS 29 Nov (owner: "sure whatever those look fine"; PENDING.md): Pick 14: `load` moves `Admission::prepare` as it is and admits again what lint re-shaped (mechanisms.md M48); no start-up improvement is credited to this crate.
RECONCILE 29 Nov (bead ryo-fmx3.1.13.23.4.164; reconcile.md; sheet section "RECONCILE 29 Nov"): `RuleRefusal::Module(UnreadFragment)`; `ReaderPlan`'s host aliasing and `plan`/`finish` (shared.rs 1-41, 64-84) move into `bind/service.rs` (moves.tsv).
MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md): build 139's mechanisms move behind the contract, never redesigned: M8 binding and the reader-plan merge run per worker at execute's `open` (decision 2); M9 plans split per query and lowered per catalog (decisions 3, 7); M10 language facts asked at `open` (decision 5); M11 producers carried with their text (decision 4). Each is stated in the sheet's decision (its MOVE line) and the listing.
DATAFLOW 29 Nov (bead ryo-fmx3.1.13.23.4.132): the load calls the operators' `Profile::query` per rule text (check_session/replay/batch.rs:236) (api.txt `# DATAFLOW` CALLS line).  [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
REVIEW 29 Nov (bead ryo-fmx3.1.13.23.4.148, review.md): the work order now carries M8-M11 as the listing does (sheet 5r): a `bind/` concept holds the binding code execute's `open` calls; `Profile` is injected through `LoadEnv`; the restated scenarios are rows of `load/service_test.rs`; PERF TO HOLD claims no frozen set and no producer re-parse saving; every DONE WHEN line is a command.  [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]

```
BEAD: ryo-fmx3.1.13.23.5.11            WORKTREE: /workspaces/ryo-build/programs   [changed: HANDOFF 29 Nov: was BEAD <id>, WORKTREE <the new branch's worktree>]
CRATE: crates/ryo/crates/domain/idiomatic-sh-ryo-programs
SHEET: build/ports/stage2/contracts/domain/programs/{sheet.md, api.txt, moves.tsv, tests.tsv}  (evidence repository; C below)
1. MOVE (moves.tsv, 61 rows: 26 rewritten, 12 restored-133, 5 restored-main, 18 left-behind; 11 rows are new files)  [changed: RECHECK 29 Nov: I2: recounted from the file, was 60 rows, 25 rewritten]
   f0219b3b3  crates/ryo/crates/engine/src/inbound/use_cases/load/{interface, types, use_case, service}.rs
                                                                       -> src/load/{interface, types, service}.rs     restored-133 (Load, infallible)
   f0219b3b3  .../load/{acceptance.feature, acceptance.rs, use_case_test.rs, use_case_test/*/test.rs}
                                                                       -> src/load/service_test.rs   restored-133 (restated as test rows)
   f0219b3b3  .../engine/src/domain/lowering/types.rs 150-174, domain/programs/types.rs -> load/types.rs (RefusedRule, RuleRefusal),
                                                                          load/programs/value.rs (Programs + its compile_fail doctest)
   2a207464c  crates/ryo/crates/executor/src/check_session.rs 43-45, 56-69, 87-133, 250-263, 313-341
                                                                       -> load/{types, service}.rs, load/programs/value.rs   rewritten (lowered at load, as build 139 admits)
   2a207464c  .../check_session.rs 549-600, 601-706, 951-958 and 975-991; finish.rs 490-497 (emits)
                                                                       -> bind/{types, service}.rs   rewritten (bound per worker at execute's open, M8)
   2a207464c  .../check_session/replay/batch.rs 82-148, 205-238; check_session/query.rs 40-80; check_session/refusal.rs 7-41 and 43-70
                                                                       -> load/service.rs, load/types.rs (RuleSource, RuleRefusal)
   2a207464c  .../check_session/kinds_test.rs                          -> load/service_test.rs                      rewritten (through load)
   f4ae3bd802 crates/ryo/crates/execution/{compile_rules use_case_test.rs 99-135, rule_compilation service_test.rs 40-174,
              compile_rules and prepare acceptance.feature, tests/boundary_contract/compiled_rules/test.rs}
                                                                       -> load/service_test.rs   restored-main (restated)
   LEFT BEHIND: refusal.rs 73 (Planned); plan_load.rs 19-95 (from_typed: plan's logical and operators' prepare inside bind); B133 LoadError,
               load fixtures and test module files. Not here: lower.rs is ryoql's and plan's; batch.rs 149-204 is plan's (the cut);
               check_session/shared.rs is plan's (the merge, `Lower::logical`) and is called from bind/service.rs; requirements and
               reader_declaration are application/screen's; the file half of Bound and the call of bind at open are application/execute's.
2. BUILD TO api.txt (110 listing lines above NO LONGER PUBLIC: 94 USE CASES, 0 PORTS, 16 FACTORIES; counted as the non-comment,
   non-empty lines before `# NO LONGER PUBLIC`, 101 `pub` and 9 `impl` lines; RECHECK 29 Nov: I4: recounted after PROFILING 29 Nov added
   `ProgramsPoint` and the two `Instruments` slots, was 100: 85, 0, 15; 92 and 8). The built crate's generated listing must equal it.
   Files exactly as sheet 5t "Files": lib.rs, load.rs, load/{interface, service, service_test, types}.rs, load/programs.rs,
   load/programs/{value, value_test}.rs, bind.rs, bind/{interface, service, service_test, types}.rs, bind/bound_programs.rs,
   bind/bound_programs/{value, value_test}.rs; no errors.rs, constants.rs, collections/, fixtures/ or acceptance files.
   LoadService<E: LoadEnv> with Parse, Lower, Instruments; BindService<E: BindEnv> with Lower, Prepare, Instruments (form B); BindEnv's Prepare: Send.  [changed: RECHECK 29 Nov: C1: was "LoadService<E: LoadEnv> with Parse, Lower, Profile; BindService<E: BindEnv> with Lower, Prepare": the ledger is dropped (O2) and both environments carry the kit (api.txt:150, 154, 173, 174)]
   Load, in order, once per call (sheet 5r): each catalog parsed once (Parse::modules); packs formed as Schedule::prepare_many groups
   queries (a catalog's rules with no observation, two or more, one pack; every other rule its own pack; an observing rule's pack also
   holds each producer as an Observed rule with the producer's text, parsed again); one Lower::lower over the packs; per rule its own
   plan (PlannedRule.steps), bases, renders, emit and cut; Profile::query per rule text. Nothing prepared or bound at load.  [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
   Bind, in order, once per call (sheet 5r): for each rule of BindRequest.rules, its load refusal or the tip's bind against
   BindLanguage (Claimed: the language's declarations and supplies; Unclaimed: the tip's parser None), crossing words interned into the
   dictionary given, outputs identified over this call's bindings; then Lower::logical over the bound rules and Prepare::prepare
   with the dictionary given. No OnceLock, Mutex, Rc or RefCell in the crate.
3. MAY IMPORT: idiomatic-sh-ryo-table, idiomatic-sh-ryo-symbols, idiomatic-sh-ryo-relations, idiomatic-sh-ryo-operators,  [changed: PROFILING 29 Nov: + measure (idiomatic-sh-ryo-measure, the injected kit); dev: idiomatic-sh-ryo-measure with features ["fixtures"]]
   idiomatic-sh-ryo-ryoql, idiomatic-sh-ryo-plan. Outside: none. Not language (languages enter as LinkedLanguage data), not executor.
4. TESTS (tests.tsv, 49 rows): 5 carried (the tip's 5 kind tests through load), 27 restated (main's 4 compile_rules rows, 2
   rule_compilation rows, 3 scenarios, 2 boundary-contract tests; build 133's 8 load scenarios and its 4 test files; the Programs
   compile_fail doctest; 3 execution_domain rows), 17 new (Send + Sync and sharing, nothing changes after load, producers parsed
   again for an observing rule, one lowering per catalog group, one bad rule refuses only itself, typed refusal at load, crossings
   equal the tip's per worker, unclaimed files, host declarations merged by name, two binds give equal reads, equal steps shared in a
   worker's plan, the binding's refusal sentences, the BoundPrograms compile_fail doctest, load and bind enter their points in order
   over the recording kit (`load_enters_its_points`), every point entered (`programs_enters_every_point`), the listing, end to end).  [changed: RECHECK 29 Nov: I3, I4: was 48 rows, 16 new, with "Profile called per rule text through a fixture": the ledger is dropped (O2), so that row is `load_enters_its_points` (profiling-beads/8-programs.md "Done when"); `programs_enters_every_point` (N42) is counted] No allocation or crossing test of its own: the crate holds no cells and is crossed once per call
   (load) or once per worker and language (bind).
5. PERF TO HOLD: perf-gains.tsv rows 1 (each catalog group lowered in one call), 8 (one lowering per catalog group of two or more
   rules, as build 139's prepare_many), 25 (in process, no encoded plan: logical and prepare inside bind), 32 and 41 (prepare inside
   bind, built complete); 49 is screen's; 13 is parked and NOT carried (M8: bound per worker as build 139; the frozen set is a later
   perf iteration, a second Bind); 46 and 48 lost (the load contract restored; no plan cache, decision 1).
   Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139
   re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED.
   Gate cells: start-up (Python, TypeScript, Rust; Python 317.9 ms at build 139), the ten-worker wall and one-edit cells, each at build
   139 or better beyond its noise floor; G1 instructions in ryo_programs and the total no more than +0.2% (fastapi, dagster, hono,
   ripgrep, root); G2 peak at build 139 or better beyond noise; G3, G4 hold.
   EXPECTED IMPROVEMENTS this crate carries (gate-outcome.md): none of its own. One admission (bead ryo-fmx3.1.13.19) is a later
   perf iteration (mechanisms.md M48): `load` admits what lint's `admit` re-shaped, as build 139's `Admission::prepare` does, the
   empty epoch included, so the Python start-up cells are held at build 139 (nf139), never below it by this crate; RUF100's
   re-lowering (M11) and the frozen set (row 13, M8) are later perf iterations too.  [changed: PICKS 29 Nov: pick 14: one admission is a later perf iteration (mechanisms.md M48): was "the double
   admission removed with lint's one load per call .. the cell is Python start-up, expected below 317.9 ms by more than its noise floor
   (about 299 ms, estimate) .."]
6. TASTEMAKER (tm-entries.md): crate-programs, domain-programs (contracts = [], item-trait = []), internal-package-allowlist (table,
   symbols, relations, operators, ryoql, plan), static-domain-interfaces, env-beside-struct (LoadEnv in load/service.rs, BindEnv in
   bind/service.rs), no-cell-copies, crate-layers (programs above plan, below language and scheduler).
7. DONE WHEN (C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts):
   BUILDER (in the builder's worktree, against the generated stubs, BUILD.md section 2; these and only these finish the bead):  [changed: SCOPE-R1 29 Nov: S9: DONE WHEN split; the builder runs only the BUILDER half against the stubs]
      RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-programs --all-targets --all-features --offline   exits 0 with no warning
      cargo public-api -p idiomatic-sh-ryo-programs -sss > /tmp/ryo_programs.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_programs /tmp/ryo_programs.api   prints nothing
      cargo test -p idiomatic-sh-ryo-programs --no-fail-fast   every test that reaches no generated stub body passes, none ignored; each test that fails panics at a stub's `todo!()` (a path under the stub workspace), and build-notes.md lists it by name as STUB-GAP
      git grep -n -E 'OnceLock|Mutex|RefCell|Rc<' -- crates/ryo/crates/domain/idiomatic-sh-ryo-programs/src   prints nothing
   INTEGRATOR (bead .26 runs these in its per-layer check once this crate joins; the builder does not: they need real dependencies, the tree-built tm or images, domain/operators/trial.md:885):
      cargo test -p idiomatic-sh-ryo-programs   passes every row of tests.tsv whose destination is in this crate, by name, none ignored; both compile_fail doctests fail to compile
      cargo tree -p idiomatic-sh-ryo-programs --edges normal --depth 1 | grep -o 'idiomatic-sh-ryo-[a-z_-]*' | sort -u   prints exactly measure, operators, plan, programs, relations, ryoql, symbols, table  [changed: PROFILING 29 Nov: + idiomatic-sh-ryo-measure, the injected kit]
      git grep -n -E 'check_session::(Program|Schedule|bind|Bound)|from_typed|prepare_rules|prepared_rule' -- crates/ryo   prints nothing
      tm check crates/ryo   passes the section 6 entries with no new violation
      for p in fastapi dagster hono ripgrep root; do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-root-split.py "$(git rev-parse --short=9 HEAD)" || echo "BREACH $p"; done   prints a CRATE ryo_programs line within +0.2% of build 139 for each project and no BREACH line (gate-nocopy.md G1; run by the integrator)  [changed: RECHECK 29 Nov: N12, I4: was `MECH_PROJECT=root` alone with `<rev>`: root runs Tastemaker on its pinned Ryo, so it measures none of the new crates (profiling.md section 3 notes); the four gate workloads are where ryo_programs runs]
      bash /workspaces/ryo-poc-evidence/next/build/ports/images.sh $(git rev-parse HEAD) /workspaces/idiomatic-target/programs-landing-images && bash /workspaces/ryo-poc-evidence/next/build/ports/landing/landing-gate.sh $(git rev-parse HEAD) $(git rev-parse --show-toplevel) /workspaces/idiomatic-target/programs-landing-images   prints "landing-gate: PASS" (findings equal build 139's; start-up, ten-worker wall and peak (G2) within build 139's noise floor, gate-outcome.md)  [changed: RECHECK 29 Nov: I4: was `landing-gate.sh <rev> <tree> <images>   PASS: ..`: the arguments are now values (landing-gate.sh usage: HEAD TREE OUTDIR) and the expected result is the line the script prints]
8. DO NOT: add a public item that is not in api.txt; cache plans across calls; bind at load or once for every worker (M8: per worker
   and language, at execute's open, through Bind::bind); merge plans anywhere but Lower::logical inside Bind::bind (M9); lower every
   pack into one plan, or lower a catalog's rules together when one has an observation (M9); name an observing rule's producers
   without their text (M11); give load or bind an error type; import language; hold Parse, Lower, Prepare or the instruments kit as `dyn`.  [changed: RECHECK 29 Nov: C5: was "Parse, Lower, Prepare or Profile": the ledger is dropped (O2)]
9. PROFILE (profiling.md; PATTERN.md section 9; REVIEW-CHECKLIST.md N; locked spec profiling-beads/8-programs.md)  [changed: PROFILING 29 Nov: new item]
   TAKES INSTRUMENTS: `LoadService::new`, `BindService::new`   each `I: ryo_measure::instruments::interface::Instruments` (generic, never dyn), or `E::Instruments` of its environment; the edge hands a clone of its kit (`ryo_measure::InstrumentsOff` in the product and gate images)  [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was `ryo_scheduler::GateKit` (every slot Off but RunCounters, O8); now `AllOff` in the product and every gate image, build 139's clock keys read in the measuring images (profiling.md 1.7)] [changed: SIMPLER 29 Nov: owner "simplify it"]
   POINTS: `programs.load` (`Load`); `programs.load.parse` (`LoadParse`); `programs.load.lower` (`LoadLower`); `programs.load.assemble` (`LoadAssemble`); `programs.bind` (`Bind`); `programs.bind.rule` (`BindRule`)
   NOT MEASURED AT A POINT: each place below is per cell, per row, per element or per token (or has no work of its own); measured out of process by crate
      Each rule's text recorded in the step ledger: none: dropped with the ledger (dormant since d93a15aab4). No point replaces it, because no point is per rule text in this crate  [changed: RECHECK 29 Nov: N51: the line was cut after "No"; completed from profiling-beads/8-programs.md]
      A literal alternative interned while binding: none: per-token
   SWAPPABLE PARTS: The parser and the lowering, swappable -> `ryo_ryoql::Parse`, `ryo_plan::Lower` (existing); The lowering and the prepare, swappable at bind -> `ryo_plan::Lower`, `ryo_operators::Prepare` (existing)
   OWNS: P38
   BENCH: benches/performance.rs (divan, harness = false) through the crate's public `new` with `InstrumentsOff::new()` and its `fixtures`: `load/*`, `bind/*`, each at N and 4N printing ns-per-element, ns-per-element-4n, growth-percent [changed: SIMPLER 29 Nov: owner "simplify it"]
   LANDING GATE: none (no per-step point)
   MAY IMPORT gains: measure (idiomatic-sh-ryo-measure); dev: idiomatic-sh-ryo-measure with features ["fixtures"] (RecordingInstruments, CountingAllocator) [changed: SIMPLER 29 Nov: owner "simplify it"]
   DO NOT: time, count or trace anything outside the injected kit; import ryo_profile; build a kit or a tool inside the crate; put a point inside a per-cell, per-row, per-element or per-token loop  [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that": the real tools are `ryo_profile`'s (outbound/profile), was tools/profile_tools]
   DONE WHEN: (INTEGRATOR: bead .26 runs these once benchmarks (.25) has joined, since .25 builds `benchmark-collector profile --by-crate`; the builder runs none of them)  [changed: SCOPE-R1 29 Nov: S9]
   cargo bench -p idiomatic-sh-ryo-programs --bench performance -- --sample-count 3   exits 0 and prints the three growth measures for each bench
   benchmark-collector profile crate:ryo_programs --by-crate --observers all --out /tmp/ryo_programs-profile   exits 0 and writes /tmp/ryo_programs-profile/by-crate.json
   python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static domain/programs && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/ryo_programs-profile --crate ryo_programs   prints nothing

DECIDED: DECISIONS.md 8.1, accepted 29 Nov (owner: accept all picks for now): one load per lint call; lint may keep Programs for an equal next call; no plan cache in programs
DECIDED: DECISIONS.md 8.2, accepted 29 Nov, then MOVE 29 Nov (mechanisms.md M8): reads and the reader plan bound per worker and language at execute's open, by this crate's Bind::bind
DECIDED: DECISIONS.md 8.4, accepted 29 Nov, then MOVE 29 Nov (mechanisms.md M11): an observing rule's pack holds its producers with their text, parsed again
DECIDED: DECISIONS.md 8.5, accepted 29 Nov, then MOVE 29 Nov (mechanisms.md M10): LinkedLanguage is the language's facts as data, asked at execute's open and handed to Bind::bind; at load only its kinds and declarations are read
DECIDED: DECISIONS.md 8.7, accepted 29 Nov, then MOVE 29 Nov (mechanisms.md M9): lowered per catalog group as build 139; each rule its own plan; merged per worker by Lower::logical
Not blocking: 8.6 (host declarations merged by name, a separate load per distinct shape) was made 28 Nov; 8.10 (bind takes the
worker's dictionary as `&mut impl Intern`, lent within the one call and never kept) is DECIDED (PICKS 29 Nov, pick 1; PATTERN.md
section 7), the form api.txt lists.  [changed: RECHECK 29 Nov: I1: was "8.10 .. is open with the owner; this order builds the recommended form": summary.md decision 10 and PATTERN.md section 7 record it accepted]
```
