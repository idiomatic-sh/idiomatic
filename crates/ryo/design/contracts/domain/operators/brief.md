DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
PICKS 29 Nov (owner: "sure whatever those look fine"; PENDING.md): Pick 7: `Profile::open(&self)` (no path) and `Profile::flush(&self) -> LedgerLines`; no file I/O in this crate (profile/errors.rs holds `ProfileError`). Operators 5.10 (owner: "that should be DI'd in"): `FileBuffers::store` is pub(crate); the buffers do the store's work for their callers (`prepare`, `write`, `read`, `answers`, `pack`, `population`, `release`); no exemption anywhere.  [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
RECONCILE 29 Nov (bead ryo-fmx3.1.13.23.4.164; reconcile.md; sheet section "RECONCILE 29 Nov"): test groups follow the one rule `<x>_test/<group>/test.rs` (moves.tsv, tests.tsv); its holders inject `Profile` (`ProfileService::new()` is called by the edges only).  [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md): build 139's mechanisms move behind the contract, never redesigned: M6 REMOVED 29 Nov (owner, 29 Nov: "unless we can capture this as a tm violation we need to stub it out right now"): the keyed antijoin reads its probe keys through the store's `Copy` cursor and dedups through `distinct`, no `column_into`; M7 `run` evaluates as `Exec::eval` (producers pulled inside a kernel, keyed probes); M8 `PreparedProgram` is made per worker; M17 `FileBuffers::seed`; M46 (29 Nov) the step ledger `ryo_operators::profile` moves as build 139's `ryo_values::profile` (its clock taken only once configured), and STEP-COSTS reads it. Each is stated in the sheet's decision (its MOVE line) and the listing.  [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
DATAFLOW 29 Nov (bead ryo-fmx3.1.13.23.4.132): no change to build: `Profile`'s callers are execute, project, programs and lint (their CALLS lines).  [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
Owner, 29 Nov, on describe: "crate? delete both." (bead ryo-fmx3.1.13.23.4.131): `OperatorCatalog::describe` and the operator description types go; the moves.tsv, tests.tsv and api.txt lines that say `dropped: "crate? delete both."` are the instruction, and override any count or line below that still names them.

```
BEAD: ryo-fmx3.1.13.23.5.8            WORKTREE: /workspaces/ryo-build/operators   [changed: HANDOFF 29 Nov: was BEAD <id>, WORKTREE <the new branch's worktree>]
CRATE: crates/ryo/crates/domain/idiomatic-sh-ryo-operators
SHEET: build/ports/stage2/contracts/domain/operators/{sheet.md, api.txt, moves.tsv, tests.tsv}  (evidence repository; C below)
1. MOVE (moves.tsv, 876 rows: 401 rewritten, 194 restored-main, 15 signature, 6 path-only, 258 left-behind, 2 dropped; 40 rows are new files)  [changed: RECHECK 29 Nov: I2: recounted from the file with the kernels/ and stops/ rows, was 860 rows]
   2a207464c  crates/ryo/crates/executor/src/finish.rs, by range        -> each operator's item.rs (Exec::schema arm -> shape,
              Exec::step arm -> kernel; one row per operator per arm), run/service.rs (the pull between kernels, 1685-2046),
              compare/ (E, eval, call), run/file_buffers/value.rs (File, Index), prepare/ (Exec state, Extent/Native -> TreeInput)
   2a207464c  .../executor/src/finish/{select_kernel, band, cold_*, view_*, empty_sel, filter_order, lazy_view, plan_select}.rs
                                                                       -> operator_catalog/collections/operators/select/item.rs   rewritten
   2a207464c  .../finish/{union_kernel, antijoin_kernel, capture, walk, words, worklist, ordered_dfs, ordering, prefixes,
              tree_class, set_ops, populations}.rs                     -> their operator's item.rs                        rewritten
   2a207464c  .../finish/{known, emptyprop, frame 24-70, subject_scope, keyed, inline_key (rewritten as run/groups, no cell copies: sheet 5x, CONSIST 28 Nov), symbol_predicate}.rs
                                                                       -> run/service.rs, prepare/prepared_program/value.rs,
                                                                          run/file_buffers/value.rs, compare/bound_comparison/value.rs
   2a207464c  .../executor/src/pair_summary.rs 1335-1621 (Builder::step) -> each item's summary/gate; rest -> application/screen
   2a207464c  crates/ryo/crates/values/src/domain/{finish_plans, query_operators, descriptions, functions, rank, words, cycles},
              plan_parts/types.rs (8 ranges)                          -> operator_catalog/types.rs (OperatorCall, OperatorName,
              *Arguments, descriptions), compare/types.rs, function and operator items  [changed: RECHECK 29 Nov: N58: values/src/profile.rs is
              left behind (moves.tsv:804, PROFILING 29 Nov O2), not moved to run/file_buffers]
   2a207464c  execution_domain/src/domain/{describing, operator}/constants.rs -> left behind with describe (owner: "crate? delete both.";
              moves.tsv's dropped rows)   [changed: REVIEW 29 Nov: I1: the line still sent them to the dropped `describe`]
   2a207464c  execution/src/inbound/use_cases/metadata/*               -> operator_catalog/{interface, service, service_test}.rs
   2a207464c  matching/src/domain/{globbing, matching}/*               -> compare/bound_comparison/{value, value_test}.rs
   2a207464c  .../executor/src/finish.rs 2041-2046 (Exec::step head)  -> kernels/service.rs (KernelsService: the generated match over OperatorCall)
   2a207464c  .../executor/src/finish/{known, emptyprop}.rs           -> stops/service.rs (StopsService: build 139's file-decided stop)
   -          kernels/{interface, service_test}.rs, kernels/{prepared_step, kernel_run, swapped}/{value, value_test}.rs,
              stops/{interface, types, service_test}.rs                 new (moves.tsv, RECHECK 29 Nov rows)
              [changed: RECHECK 29 Nov: N52, N58, D2: was "values/src/profile.rs -> profile/{interface, service, types, errors}.rs (M46 ..)":
              the ledger is left behind (PROFILING 29 Nov, O2); the kernels and the stop are the injected concepts of profiling-beads/5-operators.md]
   f4ae3bd802 crates/ryo/crates/operators/** (461 files)               -> prepare/ (plan use case, LogicalProgram, PhysicalPlan ->
              PreparedProgram, rewrites), run/ (run use case, FileBuffers, fixtures, the 27 case-table files), each kernel
              -> its operator's item, each domain module -> its operator/compare, comparisons -> function items,
              tests/allocation.rs, tests/bdd.rs, benches                restored-main / rewritten
              (the plan and run acceptance features -> tests/features/{prepare, run}.feature, their steps -> tests/bdd.rs:
              a domain crate has no acceptance.rs/.feature in src/)   [changed: REVIEW 29 Nov: D2]
   f4ae3bd802 crates/ryo/crates/derived/** (103 files)                 -> closure, cycles, ordered_dfs, ordered_match items and
              OperatorsItem's doctests                                  rewritten (DECISIONS.md 5.4, accepted 29 Nov)
   LEFT BEHIND finish.rs 1-35 (sw! switches), 1981-1982, 2433-2437, 2491-2544 (old antijoin), 3720-3757 (row distinct);
               select_kernel.rs 444-446 (VEC_OLD_SELECT); frame.rs 1-23 (text Op); plan_load.rs 96-558 (visit_slots, PNode op/args,
               parameters); plan_args.rs; empty_why.rs; main's Lowering (service/lowering, types/lowering), push/stages
               pipeline (row 36), scan_roots and Candidates (decision 6, made), consumers_done/touched_nodes (row 47 is room only),
               distinct_rows (store's distinct), kept_room (to outbound/store), table_texts (Resources::symbols), MatchingPort
               (application/ and outbound/matching), every nu-hex module file; matching's use case, contract, manifest
               (path globs -> outbound/corpus); derived's shell and row_cells (TableRead + symbols)
2. BUILD TO api.txt (395 listing lines above NO LONGER PUBLIC: 319 USE CASES [changed: HANDOFF 29 Nov: recounted after SIMPLER 29 Nov / trial FIX 1 (trial-sweep.md P5)] (every argument struct with the tip's fields and the
   types they name, the screening summary and expression types, the kernels' and stops' traits and `OperatorsPoint`), 45 PORTS, 31
   FACTORIES; 374 `pub` lines and 20 `impl` lines; RECHECK 29 Nov: I4: recounted after PROFILING 29 Nov; the old count follows) (was 369: 307 USE CASES (.. the `Profile` ledger ..), 45 PORTS, 17 FACTORIES; counted as the  [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
   non-comment, non-empty lines before `# NO LONGER PUBLIC`, 360 `pub` lines and 9 `impl` lines).   [changed: REVIEW 29 Nov: A1, A2, B4: was 265] The built crate's generated listing must equal
   it. The 34 operator items and 14 function items are crate-private (OperatorsItem, FunctionsItem, RewritesItem); KernelRun is public
   in kernels/kernel_run/ (api.txt:379).
   Files exactly as sheet 5t "Files": prepare/, run/, operator_catalog/ (collections/operators: 34 item directories), compare/
   (collections/functions: 14 item directories), kernels/ (Kernels<S> and its handle KernelPrepare, KernelsService, PreparedStep,
   KernelRun, Swapped), stops/ (Stops<S>, StopsService, StopAnswer); every file named by its primitive; no inbound/, outbound/,
   application/, domain/. PrepareService<K, C, I> and RunService<K, T, I> take the kernels, the comparisons or the stops and the kit
   through `new`; neither builds them.  [changed: RECHECK 29 Nov: D2, N52, N58: was "profile/" and KernelRun crate-private, with no
   kernels/ or stops/]
   `PlanInputs::fill` takes `&mut FileBuffers<S>` (C2, REVIEW 29 Nov): the implementers write the fill through the buffers' `prepare` and `write`; `FileBuffers::store` is pub(crate) (PICKS 29 Nov, "that should be DI'd in").
3. MAY IMPORT: idiomatic-sh-ryo-table, idiomatic-sh-ryo-tree, idiomatic-sh-ryo-symbols. Outside: regex (or regex-automata, as  [changed: PROFILING 29 Nov: + measure (idiomatic-sh-ryo-measure, the injected kit); dev: idiomatic-sh-ryo-measure with features ["fixtures"]]
   matching used), heck, hashbrown, rustc-hash, num-bigint, unicode-width, thiserror. Not globset. Feature: `fixtures` (test
   store, run fixtures, contract cases), off by default and dev-only for callers.  [changed: RECHECK 29 Nov: N58: the `profile`
   feature (NodeCounters, take_counters) is gone: per-operator CPU, calls and rows are `operators.kernel.<word>` at the injected kit]
   Dev: idiomatic-sh-ryo-table with `fixtures` (Crossings counters), a counting global allocator, divan.
4. TESTS (tests.tsv, 246 rows: 55 carried, 165 restated, 25 new, 1 dropped, by the file's own column; RECHECK 29 Nov: I3, C7: +
   operators_enters_every_point (N42), run_enters_its_points, swapped_kernel_answers_its_operator, proceeding_stops_keep_findings (the
   two injected seams driven by test sets, profiling-beads/5-operators.md); was 241 rows, 21 new. REVIEW 29 Nov: was "229 rows"; the breakdown below is the first draft's): 56 carried (comparison families, domain-module case rows, tip function/rank/words/glob rows,
   metadata count, compile_fail doctests, plan scenarios), 105 restated (the 27 run case-table files and 171 rows generic over
   S: Tables, physical-plan rows where the kernel survives, run scenarios, allocation test, derived's three promises, matching
   cases against Compare), 17 new (8 tip-only operator tables, difference, matches, integer_successor, catalog round trip, shape,
   bind-once, gate-first, fill-once, crossings per kernel run, one path, PlanInputs/Resources contract cases in
   run/fixtures/contract.rs, the allocation test over N cells). Tests whose source is left behind are not carried; moves.tsv
   gives each file's reason.
5. PERF TO HOLD: (SPIKE 29 Nov, bead .165) preps hold item columns once as `ColumnNumber`, copy no column name, and a kernel that never writes holds no `Prepared`. Then: perf-gains.tsv rows 16, 21, 22, 30, 32, 36, 41, 42, 43 (live, carried here: bound once at prepare, the gate before
   any set-up, inputs made before the kernel, views read in place, no clock in the crate: the kit's points, `InstrumentsOff` in product [changed: RECHECK 29 Nov: N58: was "step clock only under `profile`"]); room kept for 12, 20, 25,  [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was `ryo_scheduler::GateKit` (every slot Off but RunCounters, O8); now `AllOff` in the product and every gate image, build 139's clock keys read in the measuring images (profiling.md 1.7)] [changed: SIMPLER 29 Nov: owner "simplify it"]
   37, 38 (shared with execute, plan, programs, store, screen), 13 (parked: PreparedProgram Send + Sync) and 47 (lost: release
   after last reader). No TableRead::cell in a row loop or comparator, one reader per input per kernel run, one Tables::prepare per
   node per worker (table spike D1, F8, D2). Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139
   re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED.
   Gate cells: G1 instructions in ryo_operators and the program total no more than +0.2% against build 139 (fastapi, dagster,
   hono, ripgrep, root); G2 peak on the nine benches at build 139 or better beyond noise; G3 allocator calls no more than +0.5%;
   G4 no Crossings, CountingStore or CountingAllocator symbol in the four release images; every cell of the bar table (CPU,
   ten-worker wall, peak, warm, one edit) at build 139 or better beyond noise.
   EXPECTED IMPROVEMENTS this crate carries (gate-outcome.md rows 164, 168, 169): variant C's table reads (-0.068% fastapi,
   -0.294% dagster Ir, spike-c.md:35-36; the cell: G1 on fastapi and dagster, inside the window's noise so G1 only); no column
   copies at the antijoin's keyed read (119,471 `owned_column_into` calls and 2,007,200 copied cells on dagster go; the cells:
   dagster total CPU and G3 allocator calls, not timed); the frozen prepared set shared by every worker (row 13: fastapi
   ten-worker prep 1.637 -> 0.351 CPU-s, ten-worker CPU 3.619 -> 1.380 and 838 -> 387 MiB; the cells: ten-worker wall on all
   eight benches, targets 0.276 / 0.842 / 1.090 / 1.668 s). Row 13 is NOT delivered by this build: M8 (owner, 29 Nov: move,
   don't redesign) prepares `PreparedProgram` per worker as build 139 does, so its ten-worker cells are held at build 139 or
   better beyond noise and the improvement is OWED to the later perf iteration that shares the plan (review.md, "Needs other
   crates": gate-outcome.md must say so).   [changed: REVIEW 29 Nov: F4: each improvement with its figure and its cell]
6. TASTEMAKER (tm-entries.md): crate-operators, domain-operators, internal-package-allowlist (table, tree, symbols),
   operator-meaning-once (re-point of line 69: calls OperatorCall::*), item-fixtures (re-point of line 62),
   no-default-trait-methods (line 42), static-domain-interfaces, no-cell-copies, test-only-features, crate-layers (operators
   above relations, below ryoql).
7. DONE WHEN (C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts):
   BUILDER (in the builder's worktree, against the generated stubs, BUILD.md section 2; these and only these finish the bead):  [changed: SCOPE-R1 29 Nov: S9: DONE WHEN split; the builder runs only the BUILDER half against the stubs]
      RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-operators --all-targets --all-features --offline   exits 0 with no warning
      cargo public-api -p idiomatic-sh-ryo-operators -sss > /tmp/ryo_operators.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_operators /tmp/ryo_operators.api   prints nothing (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations)
      cargo test -p idiomatic-sh-ryo-operators --features fixtures --no-fail-fast   every test that reaches no generated stub body passes, none ignored; each test that fails panics at a stub's `todo!()` (a path under the stub workspace), and build-notes.md lists it by name as STUB-GAP
      find crates/ryo/crates/domain/idiomatic-sh-ryo-operators/src/operator_catalog/collections/operators -name item.rs | wc -l    prints 34
      find crates/ryo/crates/domain/idiomatic-sh-ryo-operators/src/compare/collections/functions -name item.rs | wc -l    prints 14
   INTEGRATOR (bead .26 runs these in its per-layer check once this crate joins; the builder does not: they need real dependencies, the tree-built tm or images, domain/operators/trial.md:885):
      cargo test -p idiomatic-sh-ryo-operators --features fixtures    passes: every tests.tsv row whose destination is in the crate passes, by name (246 rows: 55 carried, 165 restated, 25 new, 1 dropped; RECHECK 29 Nov: I4: recounted; the end-to-end row runs at the gate); none ignored; the 8 compile_fail doctests fail to compile   [changed: REVIEW 29 Nov: I4: the count was 178]
      cargo test -p idiomatic-sh-ryo-operators --test allocation --features fixtures    passes (it was red at B133)
      cargo bench -p idiomatic-sh-ryo-operators --bench performance --no-run    exits 0 (the bench builds against the listing)   [changed: REVIEW 29 Nov: I4: no expected result was stated]
      cargo tree -p idiomatic-sh-ryo-operators --edges normal --depth 1 | grep -o 'idiomatic-sh-ryo-[a-z_-]*' | sort -u    prints exactly measure, operators, symbols, table, tree  [changed: PROFILING 29 Nov: + idiomatic-sh-ryo-measure, the injected kit]
      git grep -n -E 'VEC_OLD_|sw!\(|visit_slots|fn parameters\(|"operator \{other\} not in the step set"|unimplemented functions' -- crates/ryo    prints nothing
      git grep -n -E 'dyn (PlanInputs|Resources|Prepare|Run|OperatorCatalog|Compare|Profile)\b' -- crates/ryo    prints nothing   [changed: REVIEW 29 Nov: `Profile` added]  [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
      tm check crates/ryo    passes the section 6 entries with no new violation
      bash /workspaces/ryo-poc-evidence/next/build/ports/images.sh $(git rev-parse HEAD) /workspaces/idiomatic-target/operators-landing-images && PRICE_COMPARE_TAG=gate-operators python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-line-run.py $(git rev-parse HEAD) /workspaces/idiomatic-target/operators-landing-images cg fastapi dagster hono ripgrep root    exits 0: findings equal build 139's on every bench (Ruff 412/413 on three and 411/413 on dagster, Oxlint 2,644/2,687, Clippy 1,015/1,015 unchanged); this and the four lines after it run at the gate, by the integrator, from the crate's worktree against build 139's images (gate-nocopy.md)   [changed: REVIEW 29 Nov: I1, I4: was one prose line]  [changed: RECHECK 29 Nov: I4: was `price-line-run.py REV OUTDIR ..` from build/: the revision and the images are values (images.sh made first; price-line-run.py usage: REVISION IMAGES MODE PROJECTS), every script by its absolute path]
      for p in fastapi dagster hono ripgrep root; do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-root-split.py gate-operators || exit 1; done    exits 0: CRATE ryo_operators and TOTAL no more than +0.2% on each (G1)
      for p in fastapi dagster hono ripgrep root; do python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-malloc-calls.py gate-operators $p || exit 1; done    exits 0: MALLOC no more than +0.5% on each (G3)
      for i in tm vec vec_ts vec_rust; do nm --defined-only /workspaces/idiomatic-target/operators-landing-images/$i | grep -cE 'Crossings|CountingStore|CountingAllocator|profile_tools|RecordingInstruments'; done    prints 0 four times (G4, G5)  [changed: RECHECK 29 Nov: I4, N54: `OUTDIR` named by value; G5's `profile_tools|RecordingCounts` added (gate-nocopy.md G5)] [changed: SIMPLER 29 Nov: owner "simplify it"]
      bash /workspaces/ryo-poc-evidence/next/build/codex/lane.sh window bash /workspaces/ryo-poc-evidence/next/build/tm-int/scripts/window-nine.sh gate-operators "b139=$REFERENCE_IMAGES@$REFERENCE_REVISION,new=/workspaces/idiomatic-target/operators-landing-images@$(git rev-parse HEAD)" cold && python3 /workspaces/ryo-poc-evidence/next/build/tm-int/scripts/window-table.py gate-operators-new    every peak, CPU, ten-worker wall, warm and one-edit cell at build 139 (gate-operators-b139, same window, medians of three) or better beyond its nf139 noise floor (G2 and the bar table)
8. DO NOT: add a public item that is not in api.txt; remove a contract (Prepare, Run, OperatorCatalog, Compare, PlanInputs, Resources);
   add a second path or an environment switch; dispatch on an operator's name as text; hold a reader, a store or a dictionary
   layer as a `dyn`; copy cells out of the store (no owned cell list in a type; no exception, not even the keyed antijoin's probe keys: M6 REMOVED 29 Nov); import relations, ryoql, plan,
   language or matching; time, count or trace anything outside the injected kit (no the `ryo-profile` binary, no step ledger: PROFILING 29 Nov, O2) [changed: RECHECK 29 Nov: N53, N58: was "put a clock or counter in a product build outside the `profile` feature (the step ledger excepted ..)"].  [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
9. PROFILE (profiling.md; PATTERN.md section 9; REVIEW-CHECKLIST.md N; locked spec profiling-beads/5-operators.md)  [changed: PROFILING 29 Nov: new item]
   TAKES INSTRUMENTS: `PrepareService::new`, `RunService::new`, `OperatorCatalogService::new`, `CompareService::new`, `KernelsService::new`, `StopsService::new`   each `I: ryo_measure::instruments::interface::Instruments` (generic, never dyn), or `E::Instruments` of its environment; the edge hands a clone of its kit (`ryo_measure::InstrumentsOff` in the product and gate images)  [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was `ryo_scheduler::GateKit` (every slot Off but RunCounters, O8); now `AllOff` in the product and every gate image, build 139's clock keys read in the measuring images (profiling.md 1.7)] [changed: SIMPLER 29 Nov: owner "simplify it"]
   POINTS: `operators.prepare` (`Prepare`); `operators.prepare.<word>` (`PrepareStep`); `operators.compare.bind.<function>` (`Bind`); `operators.catalog.shape` (`Shape`); `operators.run` (`Run`) (per step); `operators.stop` (`Stop`) (per step); `operators.fill` (`Fill`) (per step); `operators.kernel.<word>` (`Kernel`) (per step); `operators.kernel.antijoin.probe` (`Probe`) (per step); `operators.kernel.select.band` (`Band`) (per step); `operators.kernel.closure.adjacency` (`Adjacency`) (per step); `operators.render` (`Render`) (per step)
   NOT MEASURED AT A POINT: each place below is per cell, per row, per element or per token (or has no work of its own); measured out of process by crate
      Operator word lookup (`find`, `word`): none: per-token
      Expression evaluation: none: per-row
      Function call (14 functions): none: per-row
      A bound test's answer, cached per interned word: none: per-element
      Select row filter: none: per-row
      Antijoin knock-out: none: per-row
      Interning a word inside a kernel: none: per-token
   SWAPPABLE PARTS: The 34 kernels, one item per operator (build 139's text switch `Exec::step`, plus union, antijoin and select dispatched before it) -> trait `ryo_operators::kernels::interface::Kernels<S>` with its handle `KernelPrepare` (new); collection item = one `OperatorsItem` per `OperatorCall` variant; `KernelsService::new(I)` is the standard 34, and `.with(OperatorName::Select, other)` swaps one; The file-decided early stop (`empty_when`: kinds absent, path test fails, no-row and literal leaves) -> trait `ryo_operators::stops::interface::Stops<S>` (new); `StopsService::new(I)` is build 139's check; a stops value that always answers `Proceed` reproduces sheet 7a's ablation by swap; Function and pattern binding at prepare (regex compile, glob compile, word sets) -> `ryo_operators::compare::interface::Compare`  [changed: RECHECK 29 Nov: N50, N52: POINTS' three templated names had lost their `>` and these entries were cut mid-word; completed from profiling-beads/5-operators.md, with the A2 rename (`Kernels<S>`, `KernelPrepare`) and `Proceed` (leaks.py: `Go`)]
   OWNS: P34 (rows in and out per kernel run, at its points)
   BENCH: benches/performance.rs (divan, harness = false) through the crate's public `new` with `InstrumentsOff::new()` and its `fixtures`: main's `kernels`, `graphs` restored, plus `prepare/*`, `run/*`, one per kernel of `KernelsService`, each at N and 4N printing ns-per-element, ns-per-element-4n, growth-percent [changed: SIMPLER 29 Nov: owner "simplify it"]
   LANDING GATE:
      `operators.kernel.<word>` and the `Kernels::kernel` call that replaces `Exec::step` (per step): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]
      `operators.run` (per emitted node per file): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]
      `Stops::stopped` and `operators.stop` (per node per file): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]
      `operators.fill` (per relation per file): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]
      `operators.kernel.antijoin.probe` (per antijoin run): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]
      `operators.kernel.select.band` (per select run with a probed side): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]
      `operators.kernel.closure.adjacency` (per closure node per file): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]
      `operators.render` (per render-syntax run): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]
   MAY IMPORT gains: measure (idiomatic-sh-ryo-measure); dev: idiomatic-sh-ryo-measure with features ["fixtures"] (RecordingInstruments, CountingAllocator) [changed: SIMPLER 29 Nov: owner "simplify it"]
   DO NOT: time, count or trace anything outside the injected kit; import ryo_profile; build a kit or a tool inside the crate; put a point inside a per-cell, per-row, per-element or per-token loop  [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that": the real tools are `ryo_profile`'s (outbound/profile), was tools/profile_tools]
   DONE WHEN: (INTEGRATOR: bead .26 runs these once benchmarks (.25) has joined, since .25 builds `benchmark-collector profile --by-crate`; the builder runs none of them)  [changed: SCOPE-R1 29 Nov: S9]
   cargo bench -p idiomatic-sh-ryo-operators --bench performance -- --sample-count 3   exits 0 and prints the three growth measures for each bench
   benchmark-collector profile crate:ryo_operators --by-crate --observers all --out /tmp/ryo_operators-profile   exits 0 and writes /tmp/ryo_operators-profile/by-crate.json
   python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static domain/operators && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/ryo_operators-profile --crate ryo_operators   prints nothing

DECIDED: DECISIONS.md 5.1, accepted 29 Nov (owner: accept all picks for now): run generic over the store, Run<S>, the store opened in FileBuffers from the injected factory; sheet decision 1
DECIDED: DECISIONS.md 5.2, accepted 29 Nov (owner: accept all picks for now): the two calls are the contract; shape, gate, screening are PreparedProgram reads; OperatorCatalog and Compare beside them; sheet decision 2
DECIDED: DECISIONS.md 5.4, accepted 29 Nov (owner: accept all picks for now): derived folded into closure, cycles, ordered_dfs, ordered_match with its three promises as tests; the 103 derived rows of moves.tsv; sheet decision 4
DECIDED: DECISIONS.md 5.7, accepted 29 Nov (owner: accept all picks for now): RewritesItem at prepare/collections/rewrites/; the rewrites rows of moves.tsv
Not blocking: sheet decisions 3 (Prepare/PreparedProgram rename), 5 (no relations import, NodeColumn in domain/tree) and 6 (roots
replaced by PlanInput::Tree) were made 28 Nov ("make it now"). The seven [new] argument structs' fields are on api.txt (CONSIST 28 Nov: main's Operation fields in the tip's convention;
Order's from the tip's `order` description, with OrderComparison, OrderKind, SortDirection): build them as listed.
```
