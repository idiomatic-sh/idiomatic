DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md): build 139's mechanisms move behind the contract, never redesigned: M14 prepared per worker (decision 3); M15 two calls with execute's fill between (decision 4); M16 `facts` reads a store-table copy made as build 139 copies for the screen. Each is stated in the sheet's decision (its MOVE line) and the listing.
REVIEW 29 Nov (bead ryo-fmx3.1.13.23.4.149; review.md, sheet 5r): `screen` takes `ScreenPass` (M15's two calls: `Contents` before execute's fill, `Checks` after it); `prepare_screens` takes the worker's `BoundPrograms` and lent dictionary and interns the clause words into it (sheet decision 7, built to its recommendation (b)); `Screens::symbols` and `ScreenLanguage.number` leave the crate; `prepare_screens` is called per worker by execute's `open` (M14), so this crate carries no improvement of its own; the gate line is two commands; two tests added, two renamed.
DATAFLOW 29 Nov (bead ryo-fmx3.1.13.23.4.132): `prepare_screens` calls `ryo_relations::Description::class_of` to skip engine relations, as executor check_session/pairs.rs:87 (api.txt `# DATAFLOW` CALLS line).
```
BEAD: ryo-fmx3.1.13.23.5.12            WORKTREE: /workspaces/ryo-build/screen   [changed: HANDOFF 29 Nov: was BEAD <id>, WORKTREE <the new branch's worktree>]
CRATE: crates/ryo/crates/application/idiomatic-sh-ryo-screen   (package idiomatic-sh-ryo-screen, library ryo_screen)
FLAGS: F2: build two methods, `ScreenUseCase::contents` and `ScreenUseCase::checks` (same arguments, no `ScreenPass`); every `ScreenPass::Contents`/`::Checks` below reads as `contents`/`checks`. F14: the dropped `pair-diagnostics` blocks are named in moves.tsv rows 3, 40, 49 and the DONE WHEN grep widened. [changed: FLAGS 29 Nov: F2] [changed: FLAGS 29 Nov: F14]
1. MOVE (moves.tsv, 108 rows: 2 path-only, 102 rewritten, 4 left-behind [changed: REVIEW 29 Nov: D3, F3: + optimize/service.rs, tests/crossings.rs]; 6,882 tip lines without tests, every file rewritten
   because the inputs change: typed plan nodes for `FinishStep`, `TreeRead` for `NodeTable`, `TextId` for `run.sym`)
   2a207464c  check_session/pairs.rs:13-167, 427-483, check_session.rs:72-85, 959-974, reader_run/pairs.rs
                                                                -> src/inbound/use_cases/prepare_screens/use_case.rs   rewritten
   2a207464c  first.rs:7-47 (Vocab, Language)                   -> src/inbound/use_cases/prepare_screens/types.rs    rewritten
   2a207464c  check_session/pairs.rs:168-392 (Checks::exclude, asked_first, exact_locations)
                                                                -> src/inbound/use_cases/screen/use_case.rs          rewritten
   2a207464c  pairs.rs:393-426, reader_run.rs:12-42, first.rs:48-50 -> src/domain/screening/service.rs           rewritten
   2a207464c  pair_summary.rs (+ compact, cost, exact:63-1061, groups, paths, patterns, precheck, project, regexes),
              pair_checks.rs:1-171, 377-1330 (+ counts, witness), pair_skip.rs:1-422
                                                                -> fourteen crate-private concepts beside screening (sheet 5x:
                                                                   summarize, atoms, filters, selections, witness_program,
                                                                   optimize + passes, price, projections, predicates, guards,
                                                                   certify, evaluate + domains, witness_run, clauses), each file
                                                                   within 400 lines (file-length), one row per part   rewritten
   2a207464c  pair_summary.rs:41-108, 129-153, exact.rs:1-62    -> src/domain/screening/types.rs                     rewritten
   2a207464c  pair_summary.rs:109-128 (Program), pairs/atoms.rs -> src/domain/screening/screens/value.rs             rewritten
   2a207464c  pair_checks.rs:172-376, pair_skip.rs:423-527      -> src/domain/screening/screen_scratch/value.rs      rewritten
   2a207464c  pair_skip.rs:528-610, pair_checks.rs:1331-1378    -> src/domain/{clauses,evaluate}/service_test.rs     path-only
   LEFT BEHIND check_session.rs:1159-1200, 1280-1311, finish/session.rs:546-572   application/execute (the gate, the calls, publish_locations)
               reader_run/packet.rs, host_columns.rs                               application/execute behind `ScreenFile`; `executable` outbound/corpus
               project.rs:134-158 (witness_columns)                                application/project, rows through execute's `ScreenFile::facts`
               main's presence/types.rs, gating/service.rs, NodeMove::Empty        domain/operators `Gate`; execute; operators `Run::run`
   [changed: REVIEW 29 Nov: F2 (M16): `Table.cells`/`WitnessTables` column storage does not move into `ScreenScratch` (moves row 57): the cells are execute's store-table copy, lent by `facts`; row 64's `allowed` is read by cursor, not collected]
   Private values beyond sheet 5t's list: none. Every private struct with an inherent impl lands in one of the three
   values (`Screens`, `ScreenScratch`, `NodeSet`) or a value of a concept of sheet 5x (`Summary`, `SchedulePlan`,
   `BoundSummary`, `Projection`, `FileSymbols`); the compiler's `Builder` methods are split across `summarize`, `atoms`,
   `filters`, `selections`; enums go to types.rs, literals to constants.rs (PATTERN.md section 2). No file over 400 lines.
2. BUILD TO api.txt (104 public lines: 46 USE CASES, 40 PORTS, 18 FACTORIES; the private lines under NO LONGER PUBLIC kept private) [changed: RECHECK 29 Nov: A7: PROFILING 29 Nov added the three injected parts (7 PORTS lines, moved from USE CASES by RECHECK A2), their services (12 FACTORIES lines) and the private `ScreenPoint` (15 lines); RECHECK A4, A5 made the verdict readers public again (13 USE CASES lines: `ScreenScratch::{absent, located}`, `LocatedNodes`, `NodeSet` and its `iter`, `occupancy`, `Occupancy`, `LocationColumn`, which execute reads to act on `Answered` and `Absent`); RECHECK N31 added `ScreenScratch::literal_positions` and `Screens::requirement_programs` (2 USE CASES lines: build 139's `CHECK_SESSION` counters the screen feeds); was "70 public lines: 31 USE CASES, 33 PORTS, 6 FACTORIES; 13 lines listed private"] [changed: REVIEW 29 Nov: A4, A5, B3, I1: + `ScreenPass` and its two variants; `prepare_screens` takes `&BoundPrograms` and `&mut impl Intern`; `Screens::symbols` and `ScreenLanguage.number` gone; was 66 (28, 32, 6) and 14, PORTS miscounted]. The
   built crate's generated listing must equal the three sections of api.txt with the tags removed.
3. MAY IMPORT: table, tree, symbols, relations, operators, plan, programs, language (exactly these 8). Outside: regex,  [changed: PROFILING 29 Nov: + measure (idiomatic-sh-ryo-measure, the injected kit); dev: idiomatic-sh-ryo-measure with features ["fixtures"]]
   smallvec, rustc-hash, bumpalo. Dev: idiomatic-sh-ryo-table with features ["fixtures"]. No execute, no project, no
   matching (the compiled glob comes from operators' `PreparedProgram::call`), no execution_domain.
4. TESTS (tests.tsv, 30 rows [changed: RECHECK 29 Nov: N22, I3: + `screen_allocations_independent_of_n`, the three injected parts' contract cases (`price_service_passes_the_price_contract`, `clauses_service_passes_the_clauses_contract`, `witness_run_service_passes_the_witness_run_contract`); PROFILING 29 Nov had added `screen_enters_every_point`; was 25] [changed: REVIEW 29 Nov: I3, F3: was 21, miscounted, and two rows asserted reverted mechanisms]): 7 carried (4 content-screen, 3 witness),
   23 new (the allocation count held at N and 4N; the contract cases of `Price`, `Clauses`, `WitnessRun`; every point entered; screen-forced-Run parity; Answered rows equal evaluated rows, decision 9.2 made; the contents pass reads no
   fact and its skips stand (M15); NOCOPY in-place read; the crossing counters; three `ScreenFile` guards; one word one
   id; `Screens` prepared per worker answer alike (M14); prepare builds and screen builds nothing; witness compiler case
   table; asked_first fixed; NodeSet; scratch reuse; screen writes no row; the `ScreenFile` contract cases execute runs;
   the listing row, checked by listing-diff.py). main's gating test goes to execute (decision 9.5).
5. PERF TO HOLD: rows 11, 19, 21, 28, 29, 35, 49 live, and 12, 24 through `ScreenFile` and `asked_first` (sheet section 7).
   [changed: REVIEW 29 Nov: F4, J3 (M14, M15): `prepare_screens` per worker at execute's `open`, once per language the worker reads, as build
   139's per-shard `Retained::merged`; `screen` twice per file, `ScreenPass::Contents` then `ScreenPass::Checks`; was "once
   per language per request set, never per worker; `screen` once per file; room for 13"]
   the port once per relation per file; no `dyn`; fact cells read in place. Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139
   re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED.
   Gate cells against build 139 in the same run: pairs asked equal to build 139's on every workload (landing-gate.sh step 4;
   row 19 199,111, row 35 Django 111,944, row 28 hono 4,196); parity 412/413 on three and 411/413 on dagster, cases 12,770,
   Oxlint 2,644, Clippy 1,015, Tastemaker 294; G1 exclusive Ir of `ryo_screen::` no more than +0.2% on fastapi, dagster,
   hono, ripgrep, root; G2 peak at build 139 or better beyond noise; G3 allocator calls no more than +0.5%; G4 0 test-only symbols.
   EXPECTED IMPROVEMENTS this crate carries (gate-outcome.md): none of its own. [changed: RECHECK 29 Nov: F4: gate-outcome.md:441 no longer names screen in row 13 ("none in this build", RECONCILE 29 Nov), so the clause below is history] [changed: REVIEW 29 Nov: F4 (M8, M14): gate-outcome.md still
   names screen in row 13 (the frozen prepared set shared by every worker, ten-worker wall), but M14 prepares the screens per
   worker as build 139 does, so the ten-worker wall cells are held to the floor here; row 13 is a later perf iteration; was
   "the ten-worker wall cells below build 139 (row 13: screens prepared once and shared, never per worker; fastapi
   requirement_programs 4,120 -> 412 at ten workers, WORKERS-PRICE.md:86)"; review.md lists gate-outcome.md for the
   reconcile pass]
   The `CHECK_SESSION` names `screen`, `bound_proofs`, `skipped`, `certified` stay (execute times and counts them); `literal_positions` and `requirement_programs` are read from this crate (`ScreenScratch::literal_positions`, `Screens::requirement_programs`) into execute's counters (RECHECK 29 Nov: N31).
6. TASTEMAKER: crate-screen, nu-hex-screen, the internal-package-allowlist of screen's Cargo.toml (tm-entries.md
   section 2); static-domain-interfaces (5c); no-cell-copies (6a: no `Vec<CellWord>` here), test-only-features (6a);
   crate-layers (screen < execute); no-public-options 0.3.0 (section 4); nu-hex 0.4.0 with concept 0.2.1
   (`domain/screening`); service-takes-instruments, instruments-composed-at-edge, no-local-timing (section 10b)  [changed: RECHECK 29 Nov: E4: the profiling rules that hold this crate]
7. DONE WHEN:
   BUILDER (in the builder's worktree, against the generated stubs, BUILD.md section 2; these and only these finish the bead):  [changed: SCOPE-R1 29 Nov: S9: DONE WHEN split; the builder runs only the BUILDER half against the stubs]
      RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-screen --all-targets --all-features --offline   exits 0 with no warning
      cargo public-api -p idiomatic-sh-ryo-screen -sss > /tmp/ryo_screen.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_screen /tmp/ryo_screen.api   prints nothing (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations)
      cargo test -p idiomatic-sh-ryo-screen --features fixtures --no-fail-fast   every test that reaches no generated stub body passes, none ignored; each test that fails panics at a stub's `todo!()` (a path under the stub workspace), and build-notes.md lists it by name as STUB-GAP
      cargo test -p idiomatic-sh-ryo-screen --features fixtures -- --list > /tmp/screen-tests.txt; awk -F'\t' 'NR > 2 && $4 ~ /^crates\// {print $3}' /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/application/screen/tests.tsv | sort -u | while read t; do grep -q "$t: test" /tmp/screen-tests.txt || echo "MISSING $t"; done   prints nothing (the 29 tests of tests.tsv whose destination is in this crate [changed: RECHECK 29 Nov: I4: was 24]; REVIEW 29 Nov I4: was a relative path and also read the listing row)
      cargo clippy -p idiomatic-sh-ryo-screen --all-targets --all-features -- -D warnings   exits 0
      git grep -n -E 'pair-diagnostics|VEC_|PAYREGEX|PAYPROOF|PROVEN|thread_cpu|cpu_time|Instant::now|const PROFILE|Meter\b' -- crates/ryo/crates/application/idiomatic-sh-ryo-screen   prints nothing  [changed: RECHECK 29 Nov: N53 (profiling-beads/9-screen.md "Removed profiling code"; profiling.md 1.1 rule 4: no feature flag in an engine crate): was `cargo build -p idiomatic-sh-ryo-screen --features pair-diagnostics   exits 0`] [changed: FLAGS 29 Nov: F14: the grep names every dropped `pair-diagnostics` block]
      git grep -n -E 'RefCell|Rc<|Mutex|Vec<CellWord>|&\[u64\]|NodeTable|run\.sym' -- crates/ryo/crates/application/idiomatic-sh-ryo-screen/src/domain/screening/screens   prints nothing (Screens is Send + Sync, words frozen)
   INTEGRATOR (bead .26 runs these in its per-layer check once this crate joins; the builder does not: they need real dependencies, the tree-built tm or images, domain/operators/trial.md:885):
      cargo tree -p idiomatic-sh-ryo-screen -e normal --depth 1 --prefix none | sort -u   lists exactly the 8 crates of 3, idiomatic-sh-ryo-measure and regex, smallvec, rustc-hash, bumpalo  [changed: PROFILING 29 Nov: + idiomatic-sh-ryo-measure, the injected kit]
      cargo test -p idiomatic-sh-ryo-screen --features fixtures   passes, no test ignored
      (cd crates/ryo && tm check crates/application/idiomatic-sh-ryo-screen)   exits 0 with the tree-built tm
      bash /workspaces/ryo-poc-evidence/next/build/ports/landing/landing-gate.sh HEAD <tree> <images>   prints "step 4 exit 0", and its pair counts equal build 139's (row 19 199,111; row 35 Django 111,944; row 28 hono 4,196)   (run by the integrator; REVIEW 29 Nov I1, I4: was an "at the gate" prose line)
      for p in fastapi dagster hono ripgrep root; do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-root-split.py <rev>; done   the ryo_screen row is no more than +0.2% against build 139 for each project   (run by the integrator)
8. DO NOT: add a public item or change a line of api.txt; take a dictionary in any call but `prepare_screens` (decision 7), or a store or a `FileFacts` in any call;
   copy a column out of the store; add a Cargo feature or read an environment switch (`pair-diagnostics`, `VEC_PAIR_*`, `VEC_PAY_PREP` stay behind; RECHECK 29 Nov: N53); hand the kit to a crate-private service (RECHECK 29 Nov: N49); prepare anything per file, or share one `Screens` across workers (REVIEW 29 Nov, M14: was "per worker or per file"); screen both passes in one call (M15); read `host_columns`, `Layout` or a
   language crate; decide rule applicability (execute's); add a verify call after `Verdict`; remove a contract.
9. PROFILE (profiling.md; PATTERN.md section 9; REVIEW-CHECKLIST.md N; locked spec profiling-beads/9-screen.md)  [changed: PROFILING 29 Nov: new item]
   TAKES INSTRUMENTS: `PrepareScreensUseCaseImpl::new`, `ScreenUseCaseImpl::new`, `PriceService::new`, `ClausesService::new`, `WitnessRunService::new`   each `I: ryo_measure::instruments::interface::Instruments` (generic, never dyn), or `E::Instruments` of its environment; the edge hands a clone of its kit (`ryo_measure::InstrumentsOff` in the product and gate images)  [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was `ryo_scheduler::GateKit` (every slot Off but RunCounters, O8); now `AllOff` in the product and every gate image, build 139's clock keys read in the measuring images (profiling.md 1.7)] [changed: SIMPLER 29 Nov: owner "simplify it"]
   POINTS: `screen.prepare_screens` (`PrepareScreens`); `screen.prepare.live` (`PrepareLive`); `screen.prepare.proof` (`PrepareProof`); `screen.prepare.rows_and_skips` (`PrepareRowsAndSkips`); `screen.prepare.roots` (`PrepareRoots`); `screen.prepare.arrange` (`PrepareArrange`); `screen.prepare.bind_clauses` (`PrepareBindClauses`); `screen.prepare.bind_atoms` (`PrepareBindAtoms`); `screen.screen.contents` (`ScreenContents`) (per step); `screen.contents.populate` (`ContentsPopulate`) (per step); `screen.screen.checks` (`ScreenChecks`) (per step); `screen.checks.row_guards` (`ChecksRowGuards`) (per step); `screen.checks.witness` (`ChecksWitness`) (per step); `screen.checks.exact` (`ChecksExact`) (per step)
   NOT MEASURED AT A POINT: each place below is per cell, per row, per element or per token (or has no work of its own); measured out of process by crate
      engine-relation skip (`Description::class_of`): none: per-element
      step compiler (`Builder::step`, domains, needs): none: per-element
      one witness test (`File::pass`, `pass_miss`): none: per-element
      node-set evaluation (`nodes_miss`, six domain families): none: per-element
      regex and glob tests (`Matcher::is_match`): none: per-token
      distinct-word scan (`FileSymbols::any`): none: per-token
      per-family test counters (`Meter`, `Sample`, PAY lines): none: per-element
      each rule's verdict (`Skip`, `Run`, `Absent`, `Answered`): none: per-element; counted as rows in (rules screened) and rows out (rules left `Run`) at `screen.screen.contents` and `screen.screen.checks`, and by execute's `CHECK_SESSION` `skipped`, `certified`  [changed: RECHECK 29 Nov: N34: the screen's answers, accounted for without a point per rule]
   SWAPPABLE PARTS: prepare phase "arrange": cost order, then `paths::compile` -> `screen.prepare.arrange`; trait `Price` (domain/price/interface.rs); contents pass (`FileSummary::excludes`) -> `screen.screen.contents`; trait `Clauses` (domain/clauses/interface.rs); checks pass (`Checks::exclude`) -> `screen.screen.checks`; trait `WitnessRun` (domain/witness_run/interface.rs)
   OWNS: P32 (`bound_proofs`, `certified_pairs`, `literal_positions`, `requirement_programs`, `requirement_bindings`)
   BENCH: benches/performance.rs (divan, harness = false) through the crate's public `new` with `InstrumentsOff::new()` and its `fixtures`: `prepare_screens/*`, `screen/*`, `price/arrange`, `clauses/contents`, `witness_run/checks` [changed: RECHECK 29 Nov: N36: every public use case and service method, the three injected parts' too; was `prepare_screens/*`, `screen/*`], each at N and 4N printing ns-per-element, ns-per-element-4n, growth-percent [changed: SIMPLER 29 Nov: owner "simplify it"]
   LANDING GATE:
      `screen.screen.contents`, `screen.contents.populate` (per file): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]
      `screen.screen.checks`, `screen.checks.row_guards`, `screen.checks.witness`, `screen.checks.exact` (per file): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]
      The two injected per-file seams (`Clauses::contents`, `WitnessRun::checks`, generic, never `dyn`): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]
   MAY IMPORT gains: measure (idiomatic-sh-ryo-measure); dev: idiomatic-sh-ryo-measure with features ["fixtures"] (RecordingInstruments, CountingAllocator) [changed: SIMPLER 29 Nov: owner "simplify it"]
   DO NOT: time, count or trace anything outside the injected kit; import ryo_profile; build a kit or a tool inside the crate; put a point inside a per-cell, per-row, per-element or per-token loop  [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that": the real tools are `ryo_profile`'s (outbound/profile), was tools/profile_tools]
   DONE WHEN: (INTEGRATOR: bead .26 runs these once benchmarks (.25) has joined, since .25 builds `benchmark-collector profile --by-crate`; the builder runs none of them)  [changed: SCOPE-R1 29 Nov: S9]
   cargo bench -p idiomatic-sh-ryo-screen --bench performance -- --sample-count 3   exits 0 and prints the three growth measures for each bench
   benchmark-collector profile crate:ryo_screen --by-crate --observers all --out /tmp/ryo_screen-profile   exits 0 and writes /tmp/ryo_screen-profile/by-crate.json
   python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static application/screen && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/ryo_screen-profile --crate ryo_screen   prints nothing
DECIDED: DECISIONS.md 9.1, accepted 29 Nov (owner: accept all picks for now): the operator's part of screening read from operators' `Gate`/`StepSummary` and each node's `call`/`inputs`, the language-aware part kept here; built as picked
DECIDED: DECISIONS.md 9.3, accepted 29 Nov (owner: accept all picks for now): one `Screens` per language per request set, shared by every worker; built as picked [changed: REVIEW 29 Nov: withdrawn by MOVE 29 Nov (mechanisms.md M14, sheet decision 3): built per worker at execute's `open`]
DECIDED: DECISIONS.md 9.4, accepted 29 Nov (owner: accept all picks for now): one `screen` call per file, fills through `ScreenFile::facts`; built as picked [changed: REVIEW 29 Nov: withdrawn by MOVE 29 Nov (mechanisms.md M15, sheet decision 4): two calls, `ScreenPass::Contents` then `ScreenPass::Checks`, execute's fill between]
DECIDED: DECISIONS.md 9.5, accepted 29 Nov (owner: accept all picks for now): rule applicability stays in execute; built as picked: no applicability here
DECIDED: DECISIONS.md 9.6, accepted 29 Nov (owner: accept all picks for now): same-layer imports when acyclic: execute imports this crate; nothing to build here, the edge is execute's
```
