DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md): build 139's mechanisms move behind the contract, never redesigned: M1 answers are the store's packed answer rows (decision 5); M8, M12, M14 `open` binds the worker's programs, merges its reader plan, seeds its dictionary and prepares its screens, once per worker; M15 the screen runs twice with the fill between; M16 the screen reads a store-table copy; M18 clocks in every build. Each is stated in the sheet's decision (its MOVE line) and the listing.
DATAFLOW 29 Nov (bead ryo-fmx3.1.13.23.4.132): the scan calls the operators' `Profile::scope` per rule step (check_session.rs:1561) (api.txt `# DATAFLOW` CALLS line).
```
BEAD: <id>            WORKTREE: <the new branch's worktree>
CRATE: crates/ryo/crates/application/idiomatic-sh-ryo-execute   (package idiomatic-sh-ryo-execute, library ryo_execute)
1. MOVE (moves.tsv, 119 rows: 13 path-only, 6 signature, 58 rewritten, 8 restored-133, 34 left-behind)
   2a207464c  executor/src/check_session.rs:864-882, 883-906, 909-949, 1009-1653  -> src/inbound/use_cases/scan/{interface,use_case}.rs  signature/rewritten
              (`visit` becomes `ScanWorkers::open` once per worker and `ScanUseCase::scan` once per file)
   f0219b3b3  engine/src/inbound/use_cases/scan/{interface,use_case,errors,acceptance.feature,acceptance,use_case_test}.rs -> scan/ same names  restored-133
              (names `ScanUseCase`, `ScanUseCaseImpl`, `ScanError`, `ScanCounters`, `ScanScratch` kept; bodies per api.txt)
   2a207464c  check_session.rs:146-176 (Clock), project.rs:159-182 (slice shape), check_session.rs:1526, 1563 -> scan/types.rs  rewritten/signature
   2a207464c  finish/session.rs:285-626, frontier.rs:10-185, contribution.rs:321-414, demand.rs:408-540,
              session/certificate.rs, completeness.rs, answer.rs:59-100,199-231,261-267,293-341,
              named.rs:61-119, refusal.rs:102-140                     -> src/domain/scanning/service.rs   rewritten
   2a207464c  refusal.rs:77-100 (ProviderFault), values stored_facts/types.rs:6-8 (PartialCause) -> src/domain/scanning/types.rs  path-only
   2a207464c  refusal.rs:1-72 (Refusal)                               -> src/domain/scanning/errors.rs (FileRefusal)   rewritten
   2a207464c  check_session.rs:844-856 (ReaderState, HeldFile)        -> src/domain/scanning/scan_scratch/value.rs   rewritten
   2a207464c  reader_run/packet.rs:1-595, finish/fact_view.rs:1-175, reader.rs, host_columns.rs:1-11,17-37
                                                                      -> src/domain/scanning/file_inputs/value.rs    rewritten
   2a207464c  packet.rs:596-689, fact_view.rs:176-214, refusal_test.rs, answer.rs:342-356, session.rs:627-671 -> the *_test.rs beside them  path-only
   MOVED check_session.rs:950-991 (bind, merged plan) into `ScanWorkers::open`, per worker (M8); LEFT BEHIND 56-143, 548-705 (Program)   domain/programs
               check_session.rs:706-839, 996-1008, host_columns.rs:12-16 (std::fs)           outbound/corpus (FileVersion carries bytes and permission)
               check_session.rs:907-908, 959-974 (screens.merged, requirement cache)        application/screen prepare_screens
               worker.rs, report_slots.rs, file_programs.rs, replay/batch.rs, replay.rs      inbound/lint; jobs.rs outbound/scheduler
               frontier.rs:186-555, project.rs, finish/session.rs:1-284                      application/project
               finish/{known,frame,emptyprop,fill_len,lazy_view}.rs                          domain/operators (Run::run)
               finish/answer.rs Words/Row/RestoredRows/decode                                outbound/store `AnswerRows` (M1, decision 5)
2. BUILD TO api.txt (72 public lines: 53 USE CASES (with `FileRefusal::{InputWithheld, OverBudget}`, CONSIST 28 Nov), 10 PORTS, 9 FACTORIES; 0 listed private). The built crate's
   generated listing must equal the three sections of api.txt with the tags removed.
3. MAY IMPORT: table, tree, symbols, relations, operators, plan, programs, screen, language, corpus (exactly these 10;
   `plan` only for `StepCount`, `tree` only for the reused `FileTree` and `Locate`, the one locate code, CONSIST 28 Nov). Outside: rustc-hash; cpu-time only under the
   feature bench-hooks. Dev: idiomatic-sh-ryo-table with features ["fixtures"]. Nothing else: no store, no project, no
   scheduler, no cache, no ryoql, no rayon, no serde.
4. TESTS (tests.tsv, 158 rows): 145 restated (101 of main's boundary suite by group through `scan`, 18 of main's
   execution use case, 10 of core's file analysis, 4 file-pass, 2 fact-lookup, 1 rendering; 3 tests and 6 scenarios of
   133's scan), 15 carried (5 provider-fault, 4 fill, 3 answer and row-keeping, 2 cell-namespace, and screen's
   `ScreenFile` contract run against `FileInputs`), 13 new (5 seam tests, 3 NOCOPY, 3 value tests, the
   `ProjectTables` and `CrossFileSink` contract cases project runs).
   Main's 54 execution use-case tests, read one by one (CONSIST 28 Nov): here only the empty request, `capability` and
   `dispatch` (3); 48 prove an operator's meaning and are domain/operators' (its tests.tsv: axis*, traversal_schema,
   closure*, cycles, digest (group-digest), extend, ordered_match, rank, replace, select, span_join, tree_join, union,
   text, rows, rowsets, kinds, binding_schema, prepared_matching, schema, conformance*, contract_timing, provider,
   admission_order*); `edge_columns` and `errored_rule` run load and scan together and are inbound/lint's; project_input
   is application/project's; file analysis replay (outbound/cache), manifest
   (application/project); program/preparation and request_identity (domain/programs); 133's operator-meaning,
   keyed-fill, tree, field and work-allowance scenarios.
5. PERF TO HOLD: rows 9, 12, 18, 20, 22, 24, 37, 38, 41, 49, 50, 51, 54 live and 8, 13 at risk (sheet section 7): no
   lowering in `open` or `scan`, and binding, merging or screen preparation in `scan` (they are `open`'s, once per worker: M8, M14); one lend per file; one fill per relation per file;
   one frame per file; one `FileBuffers`, one seeded dictionary (M12), one set of prepared shapes per worker; answers one packed answer-rows value (M1) per rule, not one
   store table per rule. Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139
   re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED.
   Gate cells (gate-nocopy.md, against build 139 in the same run): G1 exclusive Ir of `ryo_execute::` no more than +0.2% on
   fastapi, dagster, hono, ripgrep, root, and the total; G2 peak on the nine benches of window-nine.sh at build 139 or better
   beyond noise; G3 allocator calls no more than +0.5%; G4 0 test-only symbols in tm, vec, vec_ts, vec_rust. Decision 10.3
   (made): row 18 on dagster, peak no more than 1,510.0 MiB and retained answer bytes no more than 58,324,039. Findings
   identical on the twelve workloads.
   EXPECTED IMPROVEMENTS this crate carries (gate-outcome.md): no column copies (2,007,200 copied cells on dagster go; G1/G3);
   the ten-worker wall cells below build 139 through one set of prepared shapes per worker borrowed from `&Programs` (row 13:
   fastapi prep 1.637 -> 0.351 CPU-s, targets 0.276 / 0.842 / 1.090 / 1.668 s); no admission here (row 6's double admission goes).
   The `ryo::node_counters` event keeps its target and its fields `runs`, `nodes` (lint sums `step_runs`, `nodes_made`).
6. TASTEMAKER: crate-execute, nu-hex-execute, the internal-package-allowlist of execute's Cargo.toml (tm-entries.md
   section 2); fact-reads-through-lookup (section 3, trunk line 70); env-beside-struct (`ScanEnv` in
   scan/use_case.rs, 5d); static-domain-interfaces (5c); no-cell-copies, test-only-features (6a); crate-layers
   (screen < execute < project); use-case-ports 0.2.0 and no-public-options 0.3.0 (section 4); nu-hex 0.4.0 with
   concept 0.2.1 (`domain/scanning`).
7. DONE WHEN:
   cargo public-api -p idiomatic-sh-ryo-execute -sss > /tmp/ryo_execute.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_execute /tmp/ryo_execute.api   prints nothing (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations)
   cargo tree -p idiomatic-sh-ryo-execute -e normal --depth 1 --prefix none | sort -u   lists exactly the 10 crates of 3 and rustc-hash
   cargo test -p idiomatic-sh-ryo-execute   passes, no test ignored
   cargo test -p idiomatic-sh-ryo-execute -- --list > /tmp/execute-tests.txt; tail -n +3 tests.tsv | cut -f3 | grep -v -E '^(Scenario|compile_fail)' | sed 's/.*:://' | sort -u | while read t; do grep -q "$t: test" /tmp/execute-tests.txt || echo "MISSING $t"; done   prints nothing
   cargo test -p idiomatic-sh-ryo-execute --test allocations --test crossings --test screen_file   passes
   cargo clippy -p idiomatic-sh-ryo-execute --all-targets --all-features -- -D warnings   exits 0
   cargo build -p idiomatic-sh-ryo-execute --features bench-hooks   exits 0
   (cd crates/ryo && tm check crates/application/idiomatic-sh-ryo-execute)   exits 0 with the tree-built tm
   git grep -n -E 'std::fs|std::thread|rayon|Rc<Table>|Vec<Vec<u64>>|Box<\[u64\]>' -- crates/ryo/crates/application/idiomatic-sh-ryo-execute/src   prints nothing
   at the gate: PRICE_BY_CRATE=1 MECH_PROJECT=<p> python3 one-engine/scripts/price-root-split.py <tag>   shows ryo_execute:: within +0.2% for each of the five workloads of 5 (gate-nocopy.md G1)
8. DO NOT: add a public item or change a line of api.txt; take a store, a factory or a dictionary as a method argument;
   name a concrete store type; put a `dyn` on a domain interface except `&mut dyn TableFill`; copy a cell out of the
   store; lower anything in `open` (it binds once per worker, M8); read the disk; spawn a thread; write project state outside
   `CrossFileSink`; remove a contract; carry the executor's own lint table.
DECIDED: DECISIONS.md 10.1, accepted 29 Nov (owner: accept all picks for now): scan lends the file through the language's numbered lend; built as picked: `ScanFile` carries identity and bytes, never a lent file
DECIDED: DECISIONS.md 10.3, accepted 29 Nov (owner: accept all picks for now): project builds the population and lends each file its slice through `ProjectTables`; built as picked
DECIDED: DECISIONS.md 10.7, accepted 29 Nov (owner: accept all picks for now): main's per-step observer is dropped, per-file counts kept in `ScanCounters`; built as picked
DECIDED: DECISIONS.md 10.6, accepted 29 Nov (owner: accept all picks for now): same-layer imports when acyclic: this crate imports application/screen; built as picked
DECIDED: DECISIONS.md 10.8, accepted 29 Nov (owner: accept all picks for now): one store per worker, lent between `FileBuffers` and the fill; built as picked, needs operators' `FileBuffers::store`/`into_store`
DECIDED: DECISIONS.md 11.5, accepted 29 Nov (owner: accept all picks for now): project's budget guard: build api.txt's six `FileRefusal` variants, `InputWithheld` and `OverBudget` among them (project's R1, CONSIST 28 Nov); the guard is restored (DECISIONS.md 11.5 accepted), so `OverBudget` stays
```
