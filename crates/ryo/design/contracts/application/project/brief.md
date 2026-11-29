DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
PICKS 29 Nov (owner: "sure whatever those look fine"; PENDING.md): Pick 7: each cross-file worker's `Profile::flush` lines (closed_workers.rs:308) go back in `CrossFileAnswers.ledger`; no file is written here. Pick 4: the population's cells are packed blocks of the store (`ProjectPopulation<'a, S::Packed>`, `ProjectPopulationUseCase<S>`, `ProjectPopulationUseCaseImpl<P, F>::new(language, profile, stores)`); lint holds the use case directly; `RequestProject::Read(&dyn ProjectTables)`.  [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
RECONCILE 29 Nov (bead ryo-fmx3.1.13.23.4.164; reconcile.md; sheet section "RECONCILE 29 Nov"): `impl ProjectTables` has no `<S>`; `receive` takes `&ScanScratch`; `CrossFileRequest`/`CrossFileRun` lose `<S>` (`hosted: &[&dyn HostTables]`); `CrossFileUseCaseImpl<E: CrossFileEnv>` (`Stores`, `Profile`, `Locate`) and `ProjectPopulationUseCaseImpl<P: Profile>`; closed workers seeded by `Dictionary::share` + `Dictionary::seeded`; population.rs 374-673 and `bind_tables` are claimed by outbound/store and inbound/lint; test groups `<x>_test/<group>/test.rs`.  [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md): build 139's mechanisms move behind the contract, never redesigned: M3 `pack` runs at `CrossFileSink::rows` (the tip's `World::carry`); M4 no `lend`: the join re-numbers each block once (`Tables::renumber`, the tip's `World::receive`); M5 cross-file kernels read the store's `Population` in place; M12 `Handover::new` seeds its dictionary; M17 `Reuse` is carried through `FileBuffers::seed`. Each is stated in the sheet's decision (its MOVE line) and the listing.
REVIEW 29 Nov (bead ryo-fmx3.1.13.23.4.151; review.md): the cross-file run and the hand-over are split into seven crate-private concepts so every file stays within the 400-line rule (D4); the counts, MAY IMPORT, PERF TO HOLD and DONE WHEN lines are corrected (F4, I1, I4, J3); the unit services `DescriptionService` and `ProfileService` are named (C6). No line of api.txt changed.  [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
DATAFLOW 29 Nov (bead ryo-fmx3.1.13.23.4.132): the population calls `ryo_relations::Description::needs_notes` (check_session/project.rs:62) and the operators' `Profile` (`enter`/`leave` project.rs:423-569; replay/batch.rs:676-810; `flush` replay/closed_workers.rs:308) (api.txt `# DATAFLOW` CALLS line).  [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
```
BEAD: <id>            WORKTREE: <the new branch's worktree>
CRATE: crates/ryo/crates/application/idiomatic-sh-ryo-cross_file   (package idiomatic-sh-ryo-cross_file, library ryo_cross_file;
       DECISIONS.md 11.1, accepted 29 Nov (owner: accept all picks for now): renamed from idiomatic-sh-ryo-project / ryo_project, every path below with it;
       the contract folder stays application/project)
1. MOVE (moves.tsv, 90 rows: 2 path-only, 1 signature, 65 rewritten, 4 restored-main, 6 restored-133, 12 left-behind)  [changed: REVIEW 29 Nov: J3, D4: was "74 rows: .. 48 rewritten .. 13 left-behind"; 14 rows added for the five new concepts]
   2a207464c  check_session/project.rs:52-121 (layout)          -> src/inbound/use_cases/project_population/use_case.rs   rewritten
   f0219b3b3  engine/src/inbound/use_cases/project/{interface,use_case,errors,acceptance.feature,acceptance,use_case_test}.rs
                                                                -> src/inbound/use_cases/cross_file/ same names           restored-133
   2a207464c  replay/batch.rs:664-886 (finish_projects), check_session.rs:342-359 (locate_closed)
                                                                -> src/inbound/use_cases/cross_file/use_case.rs           rewritten
   f4ae3bd802 core/src/application/cross_file/ordinary/service.rs (budget guard) -> cross_file/use_case.rs             restored-main
   2a207464c  hosted.rs:136-185 (execute_ids), finish/session.rs:33-284 (evaluate_covered) -> src/domain/evaluate/service.rs   rewritten
   2a207464c  closed_workers.rs:188-331 (Job, run)               -> src/domain/spread/service.rs                           rewritten
   2a207464c  readers.rs:249-297 (Evaluated), finish/session/reuse.rs (Reuse, M17) -> src/domain/repeats/service.rs         rewritten
   2a207464c  readers.rs:1-209 (Closed), f4ae3bd802 project_pass/service.rs (uses_of) -> src/domain/last_reader/service.rs  rewritten/restored-main
   2a207464c  frontier.rs:407-436 (joined, release), closed_workers.rs:1-140 (Inputs), f4ae3bd802 project_pass inputs/service.rs
              (PhaseInputs, PhaseResources)                     -> src/domain/joined/service.rs                           rewritten/restored-main
   [changed: REVIEW 29 Nov: D4: these went to cross_file/use_case.rs and carry/service.rs, about 740 and 670 lines against the 400-line rule]
   2a207464c  worker.rs:190 (transfer)                          -> src/inbound/use_cases/receive/use_case.rs              rewritten
   2a207464c  project.rs:342-582 (collect)                      -> src/domain/population/service.rs                       rewritten
   2a207464c  project.rs:21-51, 122-276 (Layout, slice, read_file) -> src/domain/population/project_population/value.rs   rewritten
   2a207464c  frontier.rs:290-300, 304-406, 448-555             -> src/domain/carry/service.rs                            rewritten
   2a207464c  frontier.rs:186-289, 301-303, 437-447, project.rs:290-299 -> src/domain/carry/{types.rs, handover/value.rs}  rewritten
   2a207464c  project_test.rs, readers.rs:210-248               -> population/project_population/value_test.rs, last_reader/service_test.rs   path-only
   LEFT BEHIND project.rs:283-341, 583-648 (Authority, Environment, std::fs)       outbound/corpus (decision 11.4)
               frontier.rs:266-273, stored_block.rs (restore, stored blocks)       nothing carried crosses the cache (decision 11.3)
               finish/population.rs (Words, blocks, pieces, carried schemas), closed_workers.rs:141-187   outbound/store (pack, renumber, Population, packed table: M3-M5)
               finish/subject_scope.rs, partition.rs, session/demand.rs            domain/plan at load, operators' SubjectScope
               frontier.rs:1-185                                                   application/execute (what a file carries)
               jobs.rs; replay/batch.rs:280-350                                    outbound/scheduler; inbound/lint (population per (root, authority, inventory))
               main's facts port, project_phase, observation_stage, core CrossFile replaced by the three use cases
2. BUILD TO api.txt (51 public lines: 41 USE CASES, 0 PORTS, 10 FACTORIES; 0 listed private) [changed: REVIEW 29 Nov: J3: was "46 public lines: 36 USE CASES", before the PICKS and FACT lines]. The built crate's
   generated listing must equal the three sections of api.txt with the tags removed.
3. MAY IMPORT: table, tree (`Locate` only), symbols, relations, operators, plan, programs, execute, language, scheduler, corpus (exactly  [changed: PROFILING 29 Nov: + measure (idiomatic-sh-ryo-measure, the injected kit); dev: idiomatic-sh-ryo-measure with features ["fixtures"]]
   these 11; `corpus` only for `FileVersion`, `plan` only where `Programs` hands plan types, `tree` only for `Locate`). Outside: rustc-hash. Dev:
   idiomatic-sh-ryo-table with features ["fixtures"], idiomatic-sh-ryo-scheduler's fixture. No store, no cache,
   no screen, no rayon, no serde. [changed: REVIEW 29 Nov: I4: was "No store, no cache, no tree,", which contradicted `tree (Locate only)`]
4. TESTS (tests.tsv, 91 rows: 76 restated, 5 carried, 10 new) [changed: REVIEW 29 Nov: J3: was "81 rows"; the FACT rows (lineage, the tip's five environment and slot tests) and REVIEW's `project_tables_allocate_nothing_per_cell` (F3) are added; the counts that follow are the first draft's]: 70 restated (35 of main's project-phase boundary suite by group, the 11 cutting/rewrites/
   lineage tests go to domain/plan; 2 refusal_order/frontiers; 10 core cross_file, rendering goes to execute; 3 project
   budget; 2 file-analysis manifest; 1 project_input; 2 frontier_coverage; 2 project_pass; 1 frontiers; 1
   project_source; 8 compile_fail doctests; 133's 1 test and 2 scenarios), 5 carried (the shared-frontier test, the 2
   population tests, execute's `ProjectTables` and `CrossFileSink` contract cases run against `ProjectPopulation` and
   `FileHandover`), 6 new (2 NOCOPY, the planted-bug contract, peak not growing with files times rules, silent file,
   population read once). `a_declaration_is_told_by_its_content_not_by_the_room_it_was_in` goes to outbound/store.
5. PERF TO HOLD: rows 4, 7, 23 (sheet section 7), and 18, 1, 13 touched: carried tables packed once at `receive`,
   lent once per job, released after the last reader in any request inside the run; one population per project per
   call; equal hand-overs held once; cross-file jobs through `SchedulerPort::run` only for a large cohort; no carried
   row in the cache. Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139
   re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED.
   Gate cells against build 139 in the same run: dagster peak and CPU (row 7: 477.0 MiB, 22.12 CPU-s at the time) and
   row 23's peak at build 139 or better beyond noise; decision 11.6 measured: Django warm rerun and one edit no worse than
   build 139's own (68.8 ms and 2,469 ms CPU, stub-compile.md) beyond noise (window-warm.py), with the cache's decision 3;
   G1 exclusive Ir of `ryo_cross_file::` no more than +0.2% on fastapi, dagster, hono, ripgrep, root; G2 peak at build 139
   or better beyond noise; G3 allocator calls no more than +0.5%; G4 0 test-only symbols.
   EXPECTED IMPROVEMENTS this crate carries (gate-outcome.md): none of its own. The one-edit and store cells that K improves
   (Django 2,469 -> 475 ms, pandas 389 ms, fastapi 301 ms; row 53) are outbound/cache's and inbound/lint's (gate-outcome.md, "the small
   kept store (K)"); this crate must not widen them. [changed: REVIEW 29 Nov: F4: was "one edit with K .. this crate carries"; gate-outcome.md assigns K to cache and lint]
   The `project=` column of `CHECK_SESSION` keeps its name and meaning (the edge times `cross_file`).
6. TASTEMAKER: crate-cross_file, nu-hex-cross_file [changed: RECONCILE 29 Nov: was crate-project, nu-hex-project], the internal-package-allowlist of project's Cargo.toml (tm-entries.md
   section 2); static-domain-interfaces (5c); no-cell-copies (6a: no `subjects.0.to_vec()`), test-only-features (6a);
   crate-layers (execute < project); use-case-ports 0.2.0 (`Arc<dyn LanguagePort>`, `Arc<dyn SchedulerPort>`, the store
   factory as the one generic) and no-public-options 0.3.0 (section 4); nu-hex 0.4.0 with concept 0.2.1
   (`domain/population`, `domain/carry`).
7. DONE WHEN:
   cargo public-api -p idiomatic-sh-ryo-cross_file -sss > /tmp/ryo_cross_file.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_cross_file /tmp/ryo_cross_file.api   prints nothing (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations)
   cargo tree -p idiomatic-sh-ryo-cross_file -e normal --depth 1 --prefix none | sort -u   lists the crate itself, exactly the 11 crates of 3, idiomatic-sh-ryo-measure and rustc-hash  [changed: REVIEW 29 Nov: I4: was "the 10 crates of 3"]  [changed: PROFILING 29 Nov: + idiomatic-sh-ryo-measure, the injected kit]
   cargo test -p idiomatic-sh-ryo-cross_file   passes, no test ignored, the 8 compile_fail doctests included
   cargo test -p idiomatic-sh-ryo-cross_file -- --list > /tmp/project-tests.txt; tail -n +3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/application/project/tests.tsv | cut -f3 | grep -v -E '^(Scenario|compile_fail|listing:)' | sed 's/.*:://' | sort -u | while read t; do grep -q "$t: test" /tmp/project-tests.txt || echo "MISSING $t"; done   prints nothing  [changed: REVIEW 29 Nov: I4: tests.tsv by its absolute path; the "listing: one answer type" row is a gate check, not a test]
   cargo test -p idiomatic-sh-ryo-cross_file --test allocations --test crossings   passes
   cargo clippy -p idiomatic-sh-ryo-cross_file --all-targets --all-features -- -D warnings   exits 0
   (cd crates/ryo && tm check crates/application/idiomatic-sh-ryo-cross_file)   exits 0 with the tree-built tm
   git grep -n -E 'std::fs|rayon|restore_frontier|SharedWords' -- crates/ryo/crates/application/idiomatic-sh-ryo-cross_file/src   prints nothing  [changed: REVIEW 29 Nov: I4: the whole crate, since `spread/` holds the jobs]
   git grep -n -E 'Option<' -- crates/ryo/crates/application/idiomatic-sh-ryo-cross_file/src/inbound   prints nothing
   python3 $EVIDENCE/build/tm-int/scripts/window-warm.py   Django warm rerun and one edit CPU no worse than build 139 in the same window beyond their noise floor (gate-outcome.md; build 139 68.8 ms and 2,469 ms, stub-compile.md section 4)  [changed: REVIEW 29 Nov: I1: was "at the gate: window-warm.py .. within the bars of 5", not a command]
   PRICE_BY_CRATE=1 python3 $EVIDENCE/build/one-engine/scripts/price-root-split.py gate<rev>r1   shows ryo_cross_file:: within +0.2% on fastapi, dagster, hono, ripgrep and root (gate-nocopy.md G1; <rev> is the landing revision, gate-outcome.md's run tag)
8. DO NOT: add a public item or change a line of api.txt; read the disk or build an `Environment`; keep or restore a
   carried row through the cache; spread jobs with rayon; copy a carried cell outside the store (pack and renumber only, M3, M4);
   drop `Reuse` (M17: carried); decide what a file carries (execute's); compute the cut (plan's); remove a contract;
   put a crate-private concept's code in another concept's file (sheet 5t holds each file's sources and its line budget, D4).
9. PROFILE (profiling.md; PATTERN.md section 9; REVIEW-CHECKLIST.md N; locked spec profiling-beads/11-project.md)  [changed: PROFILING 29 Nov: new item]
   TAKES INSTRUMENTS: `CrossFileUseCaseImpl::new`, `ProjectPopulationUseCaseImpl::new`, `ReceiveUseCaseImpl::new`, `SpreadService::new`   each `I: ryo_measure::instruments::interface::Instruments` (generic, never dyn), or `E::Instruments` of its environment; the edge hands a clone of its kit (`ryo_scheduler::GateKit` in the product and gate images)
   POINTS: `cross_file.project_population` (`ProjectPopulation`); `cross_file.population.files` (`PopulationFiles`); `cross_file.population.entries` (`PopulationEntries`); `cross_file.population.observe` (`PopulationObserve`); `cross_file.population.numbers` (`PopulationNumbers`); `cross_file.population.provider` (`PopulationProvider`); `cross_file.population.file_tables` (`PopulationFileTables`) (per step); `cross_file.receive` (`Receive`) (per step); `cross_file.cross_file` (`CrossFile`); `cross_file.carry.join` (`CarryJoin`); `cross_file.last_reader.count` (`LastReaderCount`); `cross_file.joined.inputs` (`JoinedInputs`); `cross_file.repeats.prior` (`RepeatsPrior`) (per step); `cross_file.joined.number` (`JoinedNumber`); `cross_file.evaluate.program` (`EvaluateProgram`); `cross_file.evaluate.bind_hosted` (`EvaluateBindHosted`); `cross_file.evaluate.setup` (`EvaluateSetup`); `cross_file.evaluate.memo_hit` (`EvaluateMemoHit`) (per step); `cross_file.evaluate.memo_miss` (`EvaluateMemoMiss`) (per step); `cross_file.evaluate.frame` (`EvaluateFrame`); `cross_file.evaluate.publish` (`EvaluatePublish`); `cross_file.locate` (`Locate`) (per step); `cross_file.last_reader.release` (`LastReaderRelease`) (per step); `cross_file.spread` (`Spread`); `cross_file.spread.job` (`SpreadJob`) (per step)
   NOT MEASURED AT A POINT: each place below is per cell, per row, per element or per token (or has no work of its own); measured out of process by crate
      relations split by notes (`Description::needs_notes`): none: per-element
      provider cells decoded into the population: none: per-cell
      one row located: none: per-row
      keyed reads of joined blocks (`TableRead::matching`): none: per-row
   SWAPPABLE PARTS: spreading the call's work on workers (cohort rule, jobs) -> `cross_file.spread`; trait `Spread` (domain/spread/interface.rs)
   OWNS: P3 (`project`, through RunCounters, O8), P32 (`visit_projects`)
   BENCH: benches/performance.rs (divan, harness = false) through the crate's public `new` with `Kit::all_off()` and its `fixtures`: one per use-case method, over the fake language, each at N and 4N printing ns-per-element, ns-per-element-4n, growth-percent
   LANDING GATE:
      `cross_file.receive` and `cross_file.population.file_tables` (per file): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.
      `cross_file.evaluate.memo_hit` and `cross_file.evaluate.memo_miss` (per plan node, the per-step class): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.
      The per-rule-per-request points (`cross_file.joined.*`, `cross_file.repeats.prior`, `cross_file.evaluate.*`, `cross_file.locate`, `cross_file.last_reader.release`) and `cross_file.spread.job`: +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.
      The injected `Spread::spread` seam (per call, generic, never `dyn`): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.
   MAY IMPORT gains: measure (idiomatic-sh-ryo-measure); dev: idiomatic-sh-ryo-measure with features ["fixtures"] (RecordingKit, CountingAllocator)
   DO NOT: time, count or trace anything outside the injected kit; import profile_tools; build a kit or a tool inside the crate; put a point inside a per-cell, per-row, per-element or per-token loop
   DONE WHEN:
   cargo bench -p idiomatic-sh-ryo-cross_file --bench performance -- --sample-count 3   exits 0 and prints the three growth measures for each bench
   benchmark-collector profile crate:ryo_cross_file --by-crate --observers all --out /tmp/ryo_cross_file-profile   exits 0 and writes /tmp/ryo_cross_file-profile/by-crate.json
   python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static application/project && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/ryo_cross_file-profile --crate ryo_cross_file   prints nothing
DECIDED: DECISIONS.md 11.11, accepted 29 Nov (owner: "sure whatever those look fine"): the project population's cells live in the store. Build
   `src/domain/population/service.rs` so the read opens a store from the injected factory (`ProjectPopulationUseCaseImpl::new(language, profile, stores)`),
   the language fills it through `RowWriter`, and each relation is packed once per file (`Tables::pack`, one `S::Packed` block per (relation, file), as
   build 139's `Part.rows` keys rows by file); build `project_population/value.rs` holding those blocks (`ProjectPopulation<'a, S::Packed>`, Send + Sync),
   its `file_tables` writing each wanted relation into the lent `fills[n]` by reading the file's block in place through its cursor (build 139's `slice`),
   into the store's own spare (`TableFill::take`/`column`). No `HashMap<String, Vec<u64>>` and no owned cell list in any type; lint lends the population
   to the cross-file run as `RequestProject::Read(&population)`, `P = ProjectPopulation<'_, S::Packed>`, statically dispatched [changed: FIXES 29 Nov: the run reads the population per file of every job that reads it (build 139 per job, closed_workers.rs:277-288), so `RequestProject<'r, P>`, `CrossFileRequest<'r, P>`, `CrossFileRun<'r, P>` and `cross_file<P: ProjectTables + ?Sized>` are generic (api.txt); was `RequestProject::Read(&dyn ryo_execute::ProjectTables)`].
DECIDED: DECISIONS.md 11.1, accepted 29 Nov (owner: accept all picks for now): the crate is `cross_file` (package idiomatic-sh-ryo-cross_file, library ryo_cross_file; the trait is already `CrossFileUseCase`); write no `ryo_project` name [changed: REVIEW 29 Nov: J3: was "write no `ryo_cross_file` name", the new name itself]
DECIDED: DECISIONS.md 11.3, accepted 29 Nov (owner: accept all picks for now): no carried row crosses the cache; on a full scope hit the phase is not entered; built as picked
DECIDED: DECISIONS.md 11.4, accepted 29 Nov (owner: accept all picks for now): `Environment` and `Authority` move to outbound/corpus; built as picked: only `&(dyn FileProject + Sync)` here
DECIDED: DECISIONS.md 11.5, accepted 29 Nov (owner: accept all picks for now): the budget guard is restored as `CrossFileRun.budget`, built as picked; an over-budget rule answers `RuleAnswer::Refused(FileRefusal::OverBudget)` and a withheld input `FileRefusal::InputWithheld { file }`, both on execute's api.txt since CONSIST 28 Nov (R1); the three budget tests, the frontiers test and the two refusal_order/frontiers tests are restated against them
DECIDED: DECISIONS.md 11.7, accepted 29 Nov (owner: accept all picks for now): same-layer imports when acyclic: this crate imports application/execute; built as picked
DECIDED: DECISIONS.md 11.8, accepted 29 Nov (owner: accept all picks for now): `cross_file` locates its rows from `RequestFile::Read` bytes; the locate code shared with execute is `ryo_tree::Locate`, CONSIST 28 Nov: call `LocateService::place_of` per row, `next_file` between files; write no locate code here
```
