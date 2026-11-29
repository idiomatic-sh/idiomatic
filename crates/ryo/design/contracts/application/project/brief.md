DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md): build 139's mechanisms move behind the contract, never redesigned: M3 `pack` runs at `CrossFileSink::rows` (the tip's `World::carry`); M4 no `lend`: the join re-numbers each block once (`Tables::renumber`, the tip's `World::receive`); M5 cross-file kernels read the store's `Population` in place; M12 `Handover::new` seeds its dictionary; M17 `Reuse` is carried through `FileBuffers::seed`. Each is stated in the sheet's decision (its MOVE line) and the listing.
DATAFLOW 29 Nov (bead ryo-fmx3.1.13.23.4.132): the population calls `ryo_relations::Description::needs_notes` (check_session/project.rs:62) and the operators' `Profile` (`enter`/`leave` project.rs:423-569; replay/batch.rs:676-810; `flush` replay/closed_workers.rs:308) (api.txt `# DATAFLOW` CALLS line).
```
BEAD: <id>            WORKTREE: <the new branch's worktree>
CRATE: crates/ryo/crates/application/idiomatic-sh-ryo-cross_file   (package idiomatic-sh-ryo-cross_file, library ryo_cross_file;
       DECISIONS.md 11.1, accepted 29 Nov (owner: accept all picks for now): renamed from idiomatic-sh-ryo-project / ryo_project, every path below with it;
       the contract folder stays application/project)
1. MOVE (moves.tsv, 74 rows: 2 path-only, 1 signature, 48 rewritten, 4 restored-main, 6 restored-133, 13 left-behind)
   2a207464c  check_session/project.rs:52-121 (layout)          -> src/inbound/use_cases/project_population/use_case.rs   rewritten
   f0219b3b3  engine/src/inbound/use_cases/project/{interface,use_case,errors,acceptance.feature,acceptance,use_case_test}.rs
                                                                -> src/inbound/use_cases/cross_file/ same names           restored-133
   2a207464c  replay/batch.rs:664-886 (finish_projects), hosted.rs:136-185 (execute_ids), finish/session.rs:33-284
              (evaluate_covered), closed_workers.rs:188-331, readers.rs:249-297
                                                                -> src/inbound/use_cases/cross_file/use_case.rs           rewritten
   f4ae3bd802 core/src/application/cross_file/ordinary/service.rs (budget guard) -> cross_file/use_case.rs             restored-main
   2a207464c  worker.rs:190 (transfer)                          -> src/inbound/use_cases/receive/use_case.rs              rewritten
   2a207464c  project.rs:342-582 (collect)                      -> src/domain/population/service.rs                       rewritten
   2a207464c  project.rs:21-51, 122-276 (Layout, slice, read_file) -> src/domain/population/project_population/value.rs   rewritten
   2a207464c  frontier.rs:290-300, 304-436, 448-555, readers.rs:1-209, closed_workers.rs:1-140
              f4ae3bd802 project_pass inputs/service.rs, project_pass/service.rs (uses_of)
                                                                -> src/domain/carry/service.rs                            rewritten/restored-main
   2a207464c  frontier.rs:186-289, 301-303, 437-447, project.rs:290-299 -> src/domain/carry/{types.rs, handover/value.rs}  rewritten
   2a207464c  project_test.rs, readers.rs:210-248               -> value_test.rs / service_test.rs beside them            path-only
   LEFT BEHIND project.rs:283-341, 583-648 (Authority, Environment, std::fs)       outbound/corpus (decision 11.4)
               frontier.rs:266-273, stored_block.rs (restore, stored blocks)       nothing carried crosses the cache (decision 11.3)
               finish/population.rs (Words, blocks, pieces, carried schemas), closed_workers.rs:141-187   outbound/store (pack, renumber, Population, packed table: M3-M5)
               finish/session/reuse.rs                                             not carried (decision 11.9, made)
               finish/subject_scope.rs, partition.rs, session/demand.rs            domain/plan at load, operators' SubjectScope
               frontier.rs:1-185                                                   application/execute (what a file carries)
               jobs.rs; replay/batch.rs:280-350                                    outbound/scheduler; inbound/lint (population per (root, authority, inventory))
               main's facts port, project_phase, observation_stage, core CrossFile replaced by the three use cases
2. BUILD TO api.txt (46 public lines: 36 USE CASES, 0 PORTS, 10 FACTORIES; 0 listed private). The built crate's
   generated listing must equal the three sections of api.txt with the tags removed.
3. MAY IMPORT: table, tree (`Locate` only), symbols, relations, operators, plan, programs, execute, language, scheduler, corpus (exactly
   these 11; `corpus` only for `FileVersion`, `plan` only where `Programs` hands plan types). Outside: rustc-hash. Dev:
   idiomatic-sh-ryo-table with features ["fixtures"], idiomatic-sh-ryo-scheduler's fixture. No store, no cache, no tree,
   no screen, no rayon, no serde.
4. TESTS (tests.tsv, 81 rows): 70 restated (35 of main's project-phase boundary suite by group, the 11 cutting/rewrites/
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
   EXPECTED IMPROVEMENTS this crate carries (gate-outcome.md): one edit with K and no kept contribution, Django 2,469 -> 475 ms,
   pandas 389 ms, fastapi 301 ms (row 53; the cross-file phase must not widen it); the store size cells fall with it.
   The `project=` column of `CHECK_SESSION` keeps its name and meaning (the edge times `cross_file`).
6. TASTEMAKER: crate-project, nu-hex-project, the internal-package-allowlist of project's Cargo.toml (tm-entries.md
   section 2); static-domain-interfaces (5c); no-cell-copies (6a: no `subjects.0.to_vec()`), test-only-features (6a);
   crate-layers (execute < project); use-case-ports 0.2.0 (`Arc<dyn LanguagePort>`, `Arc<dyn SchedulerPort>`, the store
   factory as the one generic) and no-public-options 0.3.0 (section 4); nu-hex 0.4.0 with concept 0.2.1
   (`domain/population`, `domain/carry`).
7. DONE WHEN:
   cargo public-api -p idiomatic-sh-ryo-cross_file -sss > /tmp/ryo_cross_file.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_cross_file /tmp/ryo_cross_file.api   prints nothing (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations)
   cargo tree -p idiomatic-sh-ryo-cross_file -e normal --depth 1 --prefix none | sort -u   lists exactly the 10 crates of 3 and rustc-hash
   cargo test -p idiomatic-sh-ryo-cross_file   passes, no test ignored, the 8 compile_fail doctests included
   cargo test -p idiomatic-sh-ryo-cross_file -- --list > /tmp/project-tests.txt; tail -n +3 tests.tsv | cut -f3 | grep -v -E '^(Scenario|compile_fail)' | sed 's/.*:://' | sort -u | while read t; do grep -q "$t: test" /tmp/project-tests.txt || echo "MISSING $t"; done   prints nothing
   cargo test -p idiomatic-sh-ryo-cross_file --test allocations --test crossings   passes
   cargo clippy -p idiomatic-sh-ryo-cross_file --all-targets --all-features -- -D warnings   exits 0
   (cd crates/ryo && tm check crates/application/idiomatic-sh-ryo-cross_file)   exits 0 with the tree-built tm
   git grep -n -E 'std::fs|rayon|restore_frontier|SharedWords|Option<' -- crates/ryo/crates/application/idiomatic-sh-ryo-cross_file/src/inbound   prints nothing
   at the gate: window-warm.py Django warm and one-edit cells within the bars of 5; price-root-split.py with PRICE_BY_CRATE=1 shows ryo_cross_file:: within +0.2%
8. DO NOT: add a public item or change a line of api.txt; read the disk or build an `Environment`; keep or restore a
   carried row through the cache; spread jobs with rayon; copy a carried cell outside the store (pack and renumber only, M3, M4);
   drop `Reuse` (M17: carried); decide what a file carries (execute's); compute the cut (plan's); remove a contract.
DECIDED: DECISIONS.md 11.1, accepted 29 Nov (owner: accept all picks for now): the crate is `cross_file` (package idiomatic-sh-ryo-cross_file, library ryo_cross_file; the trait is already `CrossFileUseCase`); write no `ryo_cross_file` name
DECIDED: DECISIONS.md 11.3, accepted 29 Nov (owner: accept all picks for now): no carried row crosses the cache; on a full scope hit the phase is not entered; built as picked
DECIDED: DECISIONS.md 11.4, accepted 29 Nov (owner: accept all picks for now): `Environment` and `Authority` move to outbound/corpus; built as picked: only `&(dyn FileProject + Sync)` here
DECIDED: DECISIONS.md 11.5, accepted 29 Nov (owner: accept all picks for now): the budget guard is restored as `CrossFileRun.budget`, built as picked; an over-budget rule answers `RuleAnswer::Refused(FileRefusal::OverBudget)` and a withheld input `FileRefusal::InputWithheld { file }`, both on execute's api.txt since CONSIST 28 Nov (R1); the three budget tests, the frontiers test and the two refusal_order/frontiers tests are restated against them
DECIDED: DECISIONS.md 11.7, accepted 29 Nov (owner: accept all picks for now): same-layer imports when acyclic: this crate imports application/execute; built as picked
DECIDED: DECISIONS.md 11.8, accepted 29 Nov (owner: accept all picks for now): `cross_file` locates its rows from `RequestFile::Read` bytes; the locate code shared with execute is `ryo_tree::Locate`, CONSIST 28 Nov: call `LocateService::place_of` per row, `next_file` between files; write no locate code here
```
