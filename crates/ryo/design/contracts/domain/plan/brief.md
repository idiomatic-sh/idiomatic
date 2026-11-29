DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
PICKS 29 Nov (owner: "sure whatever those look fine"; PENDING.md): Pick 14: the Python start-up and one-worker CPU cells are held at build 139 (one admission is a later perf iteration, mechanisms.md M48).
MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md): build 139's mechanisms move behind the contract, never redesigned: M9 each pack (a module catalog's queries, or one rule with its producers, M11) is lowered alone and split into one plan per rule (`PlannedRule.steps`, lower.rs:175-204), and the per-worker merge of those plans (`ReaderPlan::append`, shared.rs:42-63) is `Lower::logical(plan, rules, ..)`, called at execute's `open`, answering `StepNodes` (build 139's `Bound.slots`). Each is stated in the sheet's decision 4 (its MOVE line) and the listing. [changed: REVIEW 29 Nov: M9 applied to the listing, sheet and work order; was "M9 the reader-plan merge moves to execute's `open`, per worker" with the one pack plan left in place]

```
BEAD: ryo-fmx3.1.13.23.5.10            WORKTREE: /workspaces/ryo-build/plan   [changed: HANDOFF 29 Nov: was BEAD <id>, WORKTREE <the new branch's worktree>]
CRATE: crates/ryo/crates/domain/idiomatic-sh-ryo-plan
SHEET: build/ports/stage2/contracts/domain/plan/{sheet.md, api.txt, moves.tsv, tests.tsv}; design-ryoql-lowering.md  (evidence repository; C below)
1. MOVE (moves.tsv, 147 rows: 90 rewritten, 4 signature, 9 path-only, 3 restored-main, 41 left-behind; 20 rows are new files) [changed: REVIEW 29 Nov: I4: recounted; was 119]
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
   2a207464c  crates/ryo/crates/executor/src/check_session/shared.rs 42-63 (ReaderPlan::append, the merge) -> lower/service.rs (logical); its
              Bound.slots -> lower/step_nodes/value.rs (StepNodes); shared.rs 1-41, 64-84 are execute's (the binding at open)   rewritten
   LEFT BEHIND finish_plans/types.rs 145-159 (UnplannedReason); lower.rs 56-73 (ReadPack, Producer, Observation); plan_lowering module files. The 18 older-lowering modules themselves are
               domain/ryoql's left-behind rows; FinishStep and the argument types are domain/operators'.
2. BUILD TO api.txt (152 listing lines above NO LONGER PUBLIC: 135 USE CASES, 0 PORTS, 17 FACTORIES; counted as the non-comment,
   non-empty lines before `# NO LONGER PUBLIC`, 139 `pub` and 13 `impl` lines; RECHECK 29 Nov: I4: recounted after PROFILING 29 Nov
   added `Passes`, `Partition`, their services, `Steps`, `PartitionedRule`, `PlanPoint` and the kit, was 123: 115, 0, 8; 114 and 9). The built crate's generated listing must equal it.
   Files exactly as sheet 5t "Files": lower/ (public: Lower, LowerService<E: LowerEnv> with Compare, Catalog, Operators, Passes,
   Partition, Instruments), passes/ (public: Passes, PassesService<I>) and partition/ (public: Partition, PartitionService<I>, the
   value partitioned_rule/), the crate-private concepts expansion/ (its value steps/ public, private fields), typing/, kind_check/;
   lower/step_nodes/ (StepNodes, a value); fixtures.rs under `fixtures`. LowerService builds no PassesService and no
   PartitionService: both come in through `new`.  [changed: RECHECK 29 Nov: C1, N52: was "LowerService<E: LowerEnv> with Compare,
   Catalog, Operators, and the crate-private concepts expansion/, typing/, passes/, kind_check/, partition/": the passes and the cut
   are injected (api.txt:162-167, 189-205; profiling-beads/7-plan.md)] Lower::lower runs, for each pack of the request alone, expansion, typing, passes (with `Observed` rules' emits
   left out of the marks, as the retain at lower.rs:218), then splits each emitting rule's plan (a pack of several emitting rules: the
   steps its emit reaches, renumbered from 0 in step order through SharedSteps, lower.rs:175-204; a pack of one: the whole plan,
   lower.rs:207-249), then the kind check and the partition per rule over its own steps; literals interned across the packs through
   one SharedPlanData. Lower::logical(plan, rules, then) appends each given rule's steps, in order, into one SharedSteps keyed by
   (step, scope), keeps each rule's slots as StepNodes, and writes the LogicalProgram from the merged steps (REVIEW 29 Nov: M9). Typing is the design's: StepColumns once per
   numbered step; TypingError one enum (texts verbatim); ArgumentFault a payload in typing/types.rs; LocatedFault local for the
   orphan rule. Argument reading (given, operators, filters) stays in expansion with its faults (design decision C). The cut
   matches the typed OperatorCall variants it needs: select, axis, antijoin, the joins (sheet decision 6 (a), made).
3. MAY IMPORT: idiomatic-sh-ryo-table, idiomatic-sh-ryo-symbols, idiomatic-sh-ryo-relations, idiomatic-sh-ryo-operators,  [changed: PROFILING 29 Nov: + measure (idiomatic-sh-ryo-measure, the injected kit); dev: idiomatic-sh-ryo-measure with features ["fixtures"]]
   idiomatic-sh-ryo-ryoql. Outside: rustc-hash, hashbrown, thiserror. Not language, matching, values, executor. Feature `fixtures`.
   Needs from operators (its work order): OperatorCall::inputs and their renumbering (finish_plans/service.rs 1-94), OperatorCatalog::shape.
4. TESTS (tests.tsv, 98 rows: 4 carried, 37 restated, 57 new; RECHECK 29 Nov: I3, C7: + plan_enters_every_point (N42),
   lower_enters_its_points, passes_that_mark_nothing_keep_findings, fixture_partition_is_carried (the two injected seams driven
   by fixtures, profiling-beads/7-plan.md "Done when"); lower_through_fakes builds the service with all six collaborators; was
   94 rows, 53 new. REVIEW 29 Nov: recounted, + logical_merges_equal_steps,
   lower_through_fakes (the service driven through test fakes of Compare, Catalog and OperatorCatalog, C7), step_nodes_answer_slots;
   one_pack_plan is split_per_query, lower_once_per_load is lower_once_per_pack (M9). The first count, 75 rows): 4 carried (axes, counts, semijoins, joins), 24 restated (vocabulary test, typecheck's 3 success rows
   against judge, main's 20 kind rows, main's 6 cut + 2 planning rows, the 19 case files holding the older lowering's 85 rows:
   refusal rows against judge, old-Operation rows dropped), 47 new (one judge row per refusal-table row, 33; judge order, headings,
   typed once; the 18 validate_contract rows that move to plan; the 45 frozen `query run` answers' heading and refusal rows; the
   oracle regenerated; RuleCut's three cases; the cut contract with its planted bugs; two cuts two nodes; one pack plan; literal
   interning; Observed marks; lower once per load; every shipped rule still loads). No allocation or crossing test: every call is
   per request, per query or (logical) per worker at open, and the table types named are load-time data (sheet 9; REVIEW 29 Nov: F3).
5. PERF TO HOLD: perf-gains.tsv rows 1 (one pass over closed readers, per rule over its own plan), 7 (RuleCut::FileLocal leaves
   the cross-file phase: dagster 1,245 -> 477 MiB), 8 (each pack lowered once, each rule its renumbered subset), 16 (pushdown always
   runs), 20 (the per-worker merge through SharedSteps in logical), 23 (Crossing.subject), 35 (node identity of the merged program),
   40 (in process, no encoded pack); 27 and 46 lost, 53 parked (it reads RuleCut::FileLocal; no room asked of this crate)
   [changed: REVIEW 29 Nov: F1, M9: rows 8, 20, 35 restated for the split and the per-worker merge]. Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139
   re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED.
   Gate cells: start-up (Python 317.9 ms at build 139, gates.tsv:3; TypeScript, Rust) at build 139 or better beyond noise with
   typing on the lint path (design decision D; a failure is fixed in typing's per-step cost, never a judge-only path); G1
   instructions in ryo_plan and the total no more than +0.2% (fastapi, dagster, hono, ripgrep, root); G2 peak at build 139 or
   better beyond noise (the dagster and fastapi cells carry row 7); G3, G4 hold; price-root-split.py's "lower" bucket matches
   ryo_plan and ryo_ryoql separately.
   EXPECTED IMPROVEMENTS gate-outcome.md assigns to this crate, shared with programs and lint (its "one lowering per load" row, rows
   1 and 8, and the "one admission and lowering" cells), each with the cell that must show it:
   - Python start-up (zero files; dagster, Django, pandas, fastapi rows): held at build 139 (nf139 297.8-299.1 ms): one admission
     (bead ryo-fmx3.1.13.19) is a later perf iteration (mechanisms.md M48) and RUF100's 64 ms re-lowering stays (M11).
   - Python total CPU, one worker: held at build 139 (nf139 dagster 18.167, Django 8.195, pandas 10.260, fastapi 1.990 CPU-s).
     [changed: PICKS 29 Nov: pick 14: one admission is a later perf iteration (mechanisms.md M48): was "about 235 ms against build 139's 317.9 ms (estimate: one admission .. removes the empty
     epoch's 19 ms ..)" and "dagster about 19.75 (b139 19.89) .. -0.083 s of start-up each"]
   Under MOVE (mechanisms.md M9, M11) this crate moves build 139's lowering as it is: each pack lowered once as today, and RUF100
   lowered with its producers' text as today (M11), so none of the 64 ms is this crate's to remove in this build: a cell that does not
   show its figure is OWED on no crate in this build (one admission, M48, and M11 are later perf iterations; PICKS 29 Nov, pick 14), not on plan. gate-outcome.md's estimate
   still counts the 64 ms (review.md "Needs other crates"). [changed: REVIEW 29 Nov: F4: the four CPU cells were missing; M11: was
   "with RUF100 lowered in the same batch as its 410 producers"]
6. TASTEMAKER (tm-entries.md): crate-plan, domain-plan, internal-package-allowlist (table, symbols, relations, operators, ryoql),
   fact-reads-through-lookup (re-point of line 70 to crates/domain/idiomatic-sh-ryo-plan/src/**), relation-columns-by-name (line 74),
   static-domain-interfaces, env-beside-struct (LowerEnv in lower/service.rs), no-cell-copies, crate-layers (plan above ryoql, below programs).
7. DONE WHEN (C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts):
   BUILDER (in the builder's worktree, against the generated stubs, BUILD.md section 2; these and only these finish the bead):  [changed: SCOPE-R1 29 Nov: S9: DONE WHEN split; the builder runs only the BUILDER half against the stubs]
      RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-plan --all-targets --all-features --offline   exits 0 with no warning
      cargo public-api -p idiomatic-sh-ryo-plan -sss > /tmp/ryo_plan.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_plan /tmp/ryo_plan.api   prints nothing (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations)
      cargo test -p idiomatic-sh-ryo-plan --features fixtures --no-fail-fast   every test that reaches no generated stub body passes, none ignored; each test that fails panics at a stub's `todo!()` (a path under the stub workspace), and build-notes.md lists it by name as STUB-GAP
   INTEGRATOR (bead .26 runs these in its per-layer check once this crate joins; the builder does not: they need real dependencies, the tree-built tm or images, domain/operators/trial.md:885):
      cargo test -p idiomatic-sh-ryo-plan --features fixtures    (the rows of tests.tsv whose destination is in this crate pass, by name; none ignored)
      cargo tree -p idiomatic-sh-ryo-plan --edges normal --depth 1 | grep -o 'idiomatic-sh-ryo-[a-z_-]*' | sort -u    prints exactly measure, operators, plan, relations, ryoql, symbols, table  [changed: PROFILING 29 Nov: + idiomatic-sh-ryo-measure, the injected kit]
      git grep -n -E 'finish::partition|lower::query_parts|query_batch|from_typed|SharedSteps|kinds::unknown|MatchingUseCaseImpl' -- crates/ryo    prints nothing outside crates/ryo/crates/domain/idiomatic-sh-ryo-plan
      cargo test -p idiomatic-sh-ryo resources::query::run::command_test    passes every case, the 45 frozen answers byte-identical (no case ignored)  [changed: REVIEW 29 Nov: I1, I4: was "the 45 frozen answers of the command line's query run command test pass unchanged"]
      cd /tmp && rm -rf ryo_plan_oracle && mkdir ryo_plan_oracle && cd - && cp C/../validate-oracle/oracle-span.tsv /tmp/ryo_plan_oracle/oracle-old.tsv && sed 's/ryo_sdk::/ryo::/g' C/../validate-oracle/zz_validate_oracle.rs > crates/ryo/crates/edges/idiomatic-sh-ryo-sdk/tests/zz_validate_oracle.rs && ORACLE_OUT=/tmp/ryo_plan_oracle/oracle-new.tsv cargo test -p idiomatic-sh-ryo-sdk --test zz_validate_oracle dump; rm crates/ryo/crates/edges/idiomatic-sh-ryo-sdk/tests/zz_validate_oracle.rs; cd /tmp/ryo_plan_oracle && python3 C/../validate-oracle/classify.py    prints `same` for every row but at most 707 `(a) computed -> keeper/other refusal` (decision A's 694 mutant + 13 plan rows) and the 20 `unplanned query` rows of validate decision 2 (design-ryoql-lowering.md section 3); the harness file is removed  [changed: REVIEW 29 Nov: I4: was "python3 C/../validate-oracle/classify.py over the regenerated oracle"]
      tm check crates/ryo    passes the section 6 entries with no new violation
      cd /workspaces/ryo-poc-evidence/next/build && for p in fastapi dagster hono ripgrep root; do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 one-engine/scripts/price-root-split.py "$PRICE_COMPARE_TAG" || echo "BREACH $p"; done   prints no BREACH line: CRATE ryo_plan (where at least 1% of build 139's total) and TOTAL within +0.2% (gate-nocopy.md G1; run by the integrator after price-line-run.py wrote the tag)  [changed: REVIEW 29 Nov: I1, I4: was "gate-nocopy.md G1 (ryo_plan row), G2 print PASS; ..."]
      bash /workspaces/ryo-poc-evidence/next/build/ports/images.sh $(git rev-parse HEAD) /workspaces/idiomatic-target/plan-landing-images && for r in 1 2 3; do bash /workspaces/ryo-poc-evidence/next/build/codex/lane.sh window bash /workspaces/ryo-poc-evidence/next/build/tm-int/scripts/window-nine.sh gate-plan-r$r "b139=$REFERENCE_IMAGES@$REFERENCE_REVISION,new=/workspaces/idiomatic-target/plan-landing-images@$(git rev-parse HEAD)"; done   records peak (G2) and start-up for Python, TypeScript and Rust; each cell's median no worse than build 139's x (1 + NF) (gate-outcome.md, NF from nf139)  [REVIEW 29 Nov: I1, I4]  [changed: RECHECK 29 Nov: I4: was `gate<rev>r$r` and `new=<images>@<rev>` with the placeholders explained in prose; the images are made first and named by value]
8. DO NOT: add a public item that is not in api.txt; keep a second lowering or a judge-only path; share steps across packs in `lower`, or merge
   split plans anywhere but `logical` (M9; REVIEW 29 Nov: was "merge plans per reader or per worker");
   compute the cut from a run (exec.schema) instead of OperatorCatalog::shape; add a per-call read to operators for the cut; change a
   refusal text; import language, matching or values; hold Compare, Catalog or OperatorCatalog as `dyn`.
9. PROFILE (profiling.md; PATTERN.md section 9; REVIEW-CHECKLIST.md N; locked spec profiling-beads/7-plan.md)  [changed: PROFILING 29 Nov: new item]
   TAKES INSTRUMENTS: `LowerService::new`, `PassesService::new`, `PartitionService::new`   each `I: ryo_measure::instruments::interface::Instruments` (generic, never dyn), or `E::Instruments` of its environment; the edge hands a clone of its kit (`ryo_measure::InstrumentsOff` in the product and gate images)  [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was `ryo_scheduler::GateKit` (every slot Off but RunCounters, O8); now `AllOff` in the product and every gate image, build 139's clock keys read in the measuring images (profiling.md 1.7)] [changed: SIMPLER 29 Nov: owner "simplify it"]
   POINTS: `plan.lower` (`Lower`); `plan.lower.pack` (`LowerPack`); `plan.expansion` (`Expansion`); `plan.typing` (`Typing`); `plan.passes.uses` (`PassUses`); `plan.passes.semijoins` (`PassSemijoins`); `plan.passes.counts` (`PassCounts`); `plan.passes.axes` (`PassAxes`); `plan.partition` (`Partition`); `plan.kind_check` (`KindCheck`); `plan.logical` (`Logical`); `plan.judge` (`Judge`)
   NOT MEASURED AT A POINT: each place below is per cell, per row, per element or per token (or has no work of its own); measured out of process by crate
      Step numbering (hash-consing one step): none: per-element
      A column's use, asked per step and column: none: per-element
      One word against the vocabularies: none: per-element
      One step appended to the merged program: none: per-element
   SWAPPABLE PARTS: The marking passes (semijoins, counts, axes with pushdown) -> trait `ryo_plan::passes::interface::Passes` (was `pub(crate)`), through `LowerEnv::Passes`; `PassesService::new(I)` is build 139's passes; The cut: each rule's file and cross-file split, crossings, slice -> trait `ryo_plan::partition::interface::Partition` (was `pub(crate)`), through `LowerEnv::Partition`; `PartitionService::new(I)` is build 139's cut  [changed: RECHECK 29 Nov: N52: both entries were cut short ("is build;", and nothing after `PartitionService::new(I)`); completed from profiling-beads/7-plan.md]
   OWNS: P38
   BENCH: benches/performance.rs (divan, harness = false) through the crate's public `new` with `InstrumentsOff::new()` and its `fixtures`: `lower/*`, `passes/*`, `partition/*`, each at N and 4N printing ns-per-element, ns-per-element-4n, growth-percent [changed: SIMPLER 29 Nov: owner "simplify it"]
   LANDING GATE: none (no per-step point)
   MAY IMPORT gains: measure (idiomatic-sh-ryo-measure); dev: idiomatic-sh-ryo-measure with features ["fixtures"] (RecordingInstruments, CountingAllocator) [changed: SIMPLER 29 Nov: owner "simplify it"]
   DO NOT: time, count or trace anything outside the injected kit; import ryo_profile; build a kit or a tool inside the crate; put a point inside a per-cell, per-row, per-element or per-token loop  [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that": the real tools are `ryo_profile`'s (outbound/profile), was tools/profile_tools]
   DONE WHEN: (INTEGRATOR: bead .26 runs these once benchmarks (.25) has joined, since .25 builds `benchmark-collector profile --by-crate`; the builder runs none of them)  [changed: SCOPE-R1 29 Nov: S9]
   cargo bench -p idiomatic-sh-ryo-plan --bench performance -- --sample-count 3   exits 0 and prints the three growth measures for each bench
   benchmark-collector profile crate:ryo_plan --by-crate --observers all --out /tmp/ryo_plan-profile   exits 0 and writes /tmp/ryo_plan-profile/by-crate.json
   python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static domain/plan && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/ryo_plan-profile --crate ryo_plan   prints nothing

DECIDED: DECISIONS.md 7.1, accepted 29 Nov (owner: accept all picks for now): the cut is the plan's, PlannedRule.cut, with operators' OperatorCatalog::shape; partition/ and demand.rs rows
DECIDED: DECISIONS.md 7.3, accepted 29 Nov (owner: accept all picks for now): plan answers steps, headings or the refusal through judge; inbound/validate assembles the report
DECIDED: DECISIONS.md 7.5, accepted 29 Nov (owner: accept all picks for now): restate main's 20 kind rows and 8 cut rows, write the cut test; main's optimizer tests recorded as not carried
DECIDED: DECISIONS.md 7.7, accepted 29 Nov (owner: accept all picks for now): design A: computed columns typed and checking continues; up to 694 + 13 oracle mutant rows change
Not blocking: sheet decisions 4 (one pack plan, settled by review B4, withdrawn by MOVE M9: split per query, merged per worker through `logical`) and 6 ((a), made 28 Nov). Sheet decision 2 now keeps
argument reading in plan (design-ryoql-lowering.md decision C, sheet 5g; CONSIST 28 Nov).
```
