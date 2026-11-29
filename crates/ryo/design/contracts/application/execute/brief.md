DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
PICKS 29 Nov (owner: "sure whatever those look fine"; PENDING.md): Pick 2: five crate-private concepts (`screening_pass`, `carrying`, `crossing_origins`, `completeness`, `file_relations`) and the value `file_columns` take the moved code that was over the file-length rule (moves.tsv, sheet 5t). Pick 1: the worker's dictionary and store writers are lent to `HostTables::fill` and `ProjectTables::file_tables` within one call, never kept (PATTERN.md section 7). Pick 6: each file's `WordMap` is made here (packet.rs:104-120) and handed to the store with `FileBuffers::write_filled`; the store translates. Pick 4: `ProjectTables::file_tables` is unchanged (the population writes its packed blocks into the lent writers).
RECONCILE 29 Nov (bead ryo-fmx3.1.13.23.4.164; reconcile.md; sheet section "RECONCILE 29 Nov"): `ScanEnv` gains `PrepareScreens`, `Profile`, `Locate` (new takes seven); `ScanInputs` loses `unclaimed`, `ScanLanguage.screens` becomes `screen: &ScreenLanguage`; `open` seeds (`Dictionary::seeded`), binds (`Bind::bind`) and prepares the screens per worker; `screen` runs twice per file (`ScreenPass`); the fill gets the visit's `fact_words`; a counting test of the `versions` grouping; test groups `<x>_test/<group>/test.rs`.  [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md): build 139's mechanisms move behind the contract, never redesigned: M1 answers are the store's packed answer rows (decision 5); M8, M12, M14 `open` binds the worker's programs, merges its reader plan, seeds its dictionary and prepares its screens, once per worker; M15 the screen runs twice with the fill between; M16 the screen reads a store-table copy; M18 clocks in every build. Each is stated in the sheet's decision (its MOVE line) and the listing.
REVIEW 29 Nov (bead ryo-fmx3.1.13.23.4.150, REVIEW-CHECKLIST.md): C2: no method hands out the worker's store (`ScanScratch::store`, `parts`, `ScratchParts` go); `open` makes each request's host tables from `ScanInputs.hosted` (`HostTables`, build 139's `host` closure called in `visit`'s set-up, check_session.rs:957); `ProjectTables::file_tables` writes into fills `scan` lends; `scan` packs a crossing before `CrossFileSink::rows` (`S::Packed`). F4: the expected improvements are gate-outcome.md's for this crate (row 13 is not). M18: `cpu-time` is a normal dependency (clocks in every build). I1/I4: the DONE WHEN lines run as written.
DATAFLOW 29 Nov (bead ryo-fmx3.1.13.23.4.132): the scan calls the operators' `Profile::scope` per rule step (check_session.rs:1561) (api.txt `# DATAFLOW` CALLS line).  [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
```
BEAD: <id>            WORKTREE: <the new branch's worktree>
CRATE: crates/ryo/crates/application/idiomatic-sh-ryo-execute   (package idiomatic-sh-ryo-execute, library ryo_execute)
1. MOVE (moves.tsv, 119 rows: 13 path-only, 6 signature, 63 rewritten, 8 restored-133, 29 left-behind) [changed: REVIEW 29 Nov: I2: counted again; `bench_support.rs` (`thread_cpu`) is rewritten here (M18), was 58 rewritten, 34 left-behind]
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
2. BUILD TO api.txt (73 public lines: 51 USE CASES (with `FileRefusal::{InputWithheld, OverBudget}`, CONSIST 28 Nov), 12 PORTS (`ProjectTables`, `CrossFileSink`, `HostTables`), 10 FACTORIES (`ScanEnv` with `Bind`); 0 listed private) [changed: REVIEW 29 Nov: C2, and programs' `Bind` (M8): was 72: 53, 10, 9]. `open` binds through `E::Bind` once per language of `ScanInputs.languages` (`BindLanguage::Claimed(linked)`) and once for unclaimed files (`BindLanguage::Unclaimed`), over `ScanInputs.rules`, interning into the worker's dictionary, and reads the worker's `BoundPrograms` (`reads`, `input`, `emit`, `crossings`, `plan`) wherever the sheet says `Programs::reads`/`input`/`emit`/`crossings`/`plan`. The built crate's
   generated listing must equal the three sections of api.txt with the tags removed.
3. MAY IMPORT: table, tree, symbols, relations, operators, plan, programs, screen, language, corpus (exactly these 10;  [changed: PROFILING 29 Nov: + measure (idiomatic-sh-ryo-measure, the injected kit); dev: idiomatic-sh-ryo-measure with features ["fixtures"]]
   `plan` only for `StepCount`, `tree` only for the reused `FileTree` and `Locate`, the one locate code, CONSIST 28 Nov). Outside: rustc-hash (no cpu-time: O8)  [changed: PROFILING 29 Nov: O8 (decided): build 139's printed clocks are read through the kit's RunCounters slot (`self.instruments.run_counters().thread_cpu()`); the real clock is the scheduler's outbound adapter `ThreadCpuClock`, which the gate kit `ryo_scheduler::GateKit` composes; this crate names no clock crate]
   (`ScanClocks`, taken in every build through the kit's RunCounters slot, M18, O8) [changed: REVIEW 29 Nov: I4: was "cpu-time only under the feature bench-hooks", which M18 withdrew; no `bench-hooks` feature]. Dev: idiomatic-sh-ryo-table with features ["fixtures"]. Nothing else: no store, no project, no  [changed: PROFILING 29 Nov: O8 (decided): build 139's printed clocks are read through the kit's RunCounters slot (`self.instruments.run_counters().thread_cpu()`); the real clock is the scheduler's outbound adapter `ThreadCpuClock`, which the gate kit `ryo_scheduler::GateKit` composes; this crate names no clock crate]
   scheduler, no cache, no ryoql, no rayon, no serde.
4. TESTS (tests.tsv, 170 rows: 135 restated, 15 carried, 20 new [changed: REVIEW 29 Nov: I3: counted again; `scan_binds_nothing_after_open` replaces `open_binds_nothing` (M8), `open_makes_each_request_host_tables_once` replaces `parts_lends_store_and_layer_at_once` (C2), + `host_tables_contract`; the group counts below are the 28 Nov draft's]): 145 restated (101 of main's boundary suite by group through `scan`, 18 of main's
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
5. PERF TO HOLD: rows 6 (no admission here), 7, 9, 12, 18, 20, 22, 24, 37, 38, 39, 41, 49, 50, 51, 54 live and 8, 13 at risk [changed: REVIEW 29 Nov: F1: + 6, 7, 39, the live rows of perf-gains.tsv that name this crate] (sheet section 7): no
   lowering in `open` or `scan`, and binding, merging or screen preparation in `scan` (they are `open`'s, once per worker: M8, M14); one lend per file; one fill per relation per file;
   one frame per file; one `FileBuffers`, one seeded dictionary (M12), one set of prepared shapes per worker; answers one packed answer-rows value (M1) per rule, not one
   store table per rule. Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139
   re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED.
   Gate cells (gate-nocopy.md, against build 139 in the same run): G1 exclusive Ir of `ryo_execute::` no more than +0.2% on
   fastapi, dagster, hono, ripgrep, root, and the total; G2 peak on the nine benches of window-nine.sh at build 139 or better
   beyond noise; G3 allocator calls no more than +0.5%; G4 0 test-only symbols in tm, vec, vec_ts, vec_rust. Decision 10.3
   (made): row 18 on dagster, peak no more than 1,510.0 MiB and retained answer bytes no more than 58,324,039. Findings
   identical on the twelve workloads.
   EXPECTED IMPROVEMENTS this crate carries (gate-outcome.md, "The plan's improvements"): no column copies (119,471
   `owned_column_into` calls and 2,007,200 copied cells on dagster go; shown in G1 on dagster and in G3); the three-driver join
   loss, admission half only (row 6): this crate admits nothing, so it adds no admission cost; its cells (Python start-up) are
   held at build 139: one admission is a later perf iteration (mechanisms.md M48; PICKS 29 Nov, pick 14; was "restored by lint and programs"), none of its own. The ten-worker wall cells are held to the bar-cell floor: row 13's frozen set
   is not this crate's item (gate-outcome.md names programs, symbols, screen, operators, lint, scheduler; `open` binds once per
   worker as build 139 does, M8) [changed: REVIEW 29 Nov: F4: was "the ten-worker wall cells below build 139 through one set of prepared shapes per worker borrowed from `&Programs` (row 13: fastapi prep 1.637 -> 0.351 CPU-s, targets 0.276 / 0.842 / 1.090 / 1.668 s)"].
   The `ryo::node_counters` event keeps its target and its fields `runs`, `nodes` (lint sums `step_runs`, `nodes_made`).
6. TASTEMAKER: crate-execute, nu-hex-execute, the internal-package-allowlist of execute's Cargo.toml (tm-entries.md
   section 2); fact-reads-through-lookup (section 3, trunk line 70); env-beside-struct (`ScanEnv` in
   scan/use_case.rs, 5d); static-domain-interfaces (5c); no-cell-copies, test-only-features (6a); crate-layers
   (screen < execute < project); use-case-ports 0.2.0 and no-public-options 0.3.0 (section 4); nu-hex 0.4.0 with
   concept 0.2.1 (`domain/scanning`).
7. DONE WHEN:
   cargo public-api -p idiomatic-sh-ryo-execute -sss > /tmp/ryo_execute.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_execute /tmp/ryo_execute.api   prints nothing (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations)
   cargo tree -p idiomatic-sh-ryo-execute -e normal --depth 1 --prefix none | sort -u   lists the crate itself, exactly the 10 crates of 3, rustc-hash and measure [changed: REVIEW 29 Nov: I4: + cpu-time (M18)]  [changed: PROFILING 29 Nov: O8 (decided): build 139's printed clocks are read through the kit's RunCounters slot (`self.instruments.run_counters().thread_cpu()`); the real clock is the scheduler's outbound adapter `ThreadCpuClock`, which the gate kit `ryo_scheduler::GateKit` composes; this crate names no clock crate]
   cargo test -p idiomatic-sh-ryo-execute   passes, no test ignored
   cargo test -p idiomatic-sh-ryo-execute -- --list > /tmp/execute-tests.txt; awk -F'\t' 'NR>2 && $4 ~ /(_test|_test\/[a-z_]+|\/tests\/[a-z_]+)\.rs$/ {print $3}' /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/application/execute/tests.tsv | sed 's/.*:://' | sort -u | while read t; do grep -q "$t: test" /tmp/execute-tests.txt || echo "MISSING $t"; done   prints nothing [changed: REVIEW 29 Nov: I4: tests.tsv by its absolute path, and only the rows that are Rust tests of this crate (destination `*_test.rs`, `*_test/*.rs`, `tests/*.rs`): the feature scenarios run through `acceptance.rs`, the contract cases of `fixtures/contract.rs` are run by their implementers, and the two check rows are not tests; was `tail -n +3 tests.tsv | cut -f3 | grep -v -E '^(Scenario|compile_fail)'`, which printed MISSING for those]
   cargo test -p idiomatic-sh-ryo-execute --test allocations --test crossings --test screen_file   passes
   cargo clippy -p idiomatic-sh-ryo-execute --all-targets --all-features -- -D warnings   exits 0
   cargo build -p idiomatic-sh-ryo-execute --release   exits 0 [changed: REVIEW 29 Nov: I4: the crate has no `bench-hooks` feature (M18: clocks in every build); was `cargo build -p idiomatic-sh-ryo-execute --features bench-hooks   exits 0`]
   (cd crates/ryo && tm check crates/application/idiomatic-sh-ryo-execute)   exits 0 with the tree-built tm
   git grep -n -E 'std::fs|std::thread|rayon|Rc<Table>|Vec<Vec<u64>>|Box<\[u64\]>' -- crates/ryo/crates/application/idiomatic-sh-ryo-execute/src   prints nothing
   for p in fastapi dagster hono ripgrep root; do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-root-split.py "$(git rev-parse --short=9 HEAD)" || echo "BREACH $p"; done   prints a `CRATE ryo_execute` line within +0.2% for each workload and no BREACH line (run by the integrator from the worktree, after gate-nocopy.md G1 step 1 traced this HEAD) [changed: REVIEW 29 Nov: I1, I4: a command with its values; was `at the gate: PRICE_BY_CRATE=1 MECH_PROJECT=<p> python3 one-engine/scripts/price-root-split.py <tag>   shows ryo_execute:: within +0.2% for each of the five workloads of 5 (gate-nocopy.md G1)`]
8. DO NOT: add a public item or change a line of api.txt; take a store, a factory or a dictionary as an argument of a method this crate offers, or hand the store out of the scratch (the ports it calls are lent the worker's dictionary and a fill, as the language's `FactSource::fill` is) [changed: REVIEW 29 Nov: C2];
   name a concrete store type; put a `dyn` on a domain interface except `&mut dyn TableFill`; copy a cell out of the
   store; lower anything in `open` (it binds once per worker, M8); read the disk; spawn a thread; write project state outside
   `CrossFileSink`; remove a contract; carry the executor's own lint table.
9. PROFILE (profiling.md; PATTERN.md section 9; REVIEW-CHECKLIST.md N; locked spec profiling-beads/10-execute.md)  [changed: PROFILING 29 Nov: new item]
   TAKES INSTRUMENTS: `ScanUseCaseImpl::new`, `ScreeningPassService::new`   each `I: ryo_measure::instruments::interface::Instruments` (generic, never dyn), or `E::Instruments` of its environment; the edge hands a clone of its kit (`ryo_scheduler::GateKit` in the product and gate images)
   POINTS: `execute.open` (`Open`); `execute.open.host_tables` (`OpenHostTables`); `execute.share` (`Share`); `execute.scan` (`Scan`) (per step); `execute.scan.demand` (`ScanDemand`); `execute.scan.read_parse` (`ScanReadParse`); `execute.scan.contents` (`ScanContents`); `execute.scan.fill` (`ScanFill`); `execute.scan.checks` (`ScanChecks`); `execute.scan.publish` (`ScanPublish`); `execute.scan.named` (`ScanNamed`); `execute.scan.project_tables` (`ScanProjectTables`); `execute.rule.frame` (`RuleFrame`); `execute.rule.coverage` (`RuleCoverage`); `execute.rule.evaluate` (`RuleEvaluate`); `execute.rule.carry` (`RuleCarry`); `execute.carry.gather` (`CarryGather`) (per step); `execute.rule.reachable_partials` (`RuleReachablePartials`); `execute.rule.covered_empty` (`RuleCoveredEmpty`); `execute.rule.locate` (`RuleLocate`); `execute.close` (`Close`)
   NOT MEASURED AT A POINT: each place below is per cell, per row, per element or per token (or has no work of its own); measured out of process by crate
      locate one row: none: per-row
      decode a filled node cell (`file_node`): none: per-cell
      line count of the file (host relation): none: per-element
   SWAPPABLE PARTS: the screening pass: contents screen, fill, checks screen, publish of `Answered` (M15) -> trait `ScreeningPass` (domain/screening_pass/interface.rs); points below
   OWNS: P3 (`read_parse`, `first`, `second`: `ScanClocks`, M18, now read through the kit's RunCounters slot, O8), P25, P32, P33
   BENCH: benches/performance.rs (divan, harness = false) through the crate's public `new` with `Kit::all_off()` and its `fixtures`: `scan_workers/open`, `scan_use_case/scan`, `screening_pass/pass` over the fake language, each at N and 4N printing ns-per-element, ns-per-element-4n, growth-percent
   LANDING GATE:
      `execute.scan` and its eight `execute.scan.*` points (per file): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.
      The `execute.rule.*` points (per rule per file, the per-step class): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.
      `execute.carry.gather` (per carried step): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.
      The injected `ScreeningPass::pass` seam (per file, generic, never `dyn`): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.
   MAY IMPORT gains: measure (idiomatic-sh-ryo-measure); dev: idiomatic-sh-ryo-measure with features ["fixtures"] (RecordingKit, CountingAllocator)
   DO NOT: time, count or trace anything outside the injected kit; import profile_tools; build a kit or a tool inside the crate; put a point inside a per-cell, per-row, per-element or per-token loop
   DONE WHEN:
   cargo bench -p idiomatic-sh-ryo-execute --bench performance -- --sample-count 3   exits 0 and prints the three growth measures for each bench
   benchmark-collector profile crate:ryo_execute --by-crate --observers all --out /tmp/ryo_execute-profile   exits 0 and writes /tmp/ryo_execute-profile/by-crate.json
   python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static application/execute && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/ryo_execute-profile --crate ryo_execute   prints nothing
DECIDED: DECISIONS.md 10.1, accepted 29 Nov (owner: accept all picks for now): scan lends the file through the language's numbered lend; built as picked: `ScanFile` carries identity and bytes, never a lent file
DECIDED: DECISIONS.md 10.3, accepted 29 Nov (owner: accept all picks for now): project builds the population and lends each file its slice through `ProjectTables`; built as picked
DECIDED: DECISIONS.md 10.7, accepted 29 Nov (owner: accept all picks for now): main's per-step observer is dropped, per-file counts kept in `ScanCounters`; built as picked
DECIDED: DECISIONS.md 10.6, accepted 29 Nov (owner: accept all picks for now): same-layer imports when acyclic: this crate imports application/screen; built as picked
DECIDED: DECISIONS.md 10.8, accepted 29 Nov (owner: accept all picks for now): one store per worker, lent between `FileBuffers` and the fill; built as picked, needs operators' `FileBuffers::store`/`into_store` [changed: PICKS 29 Nov (operators 5.10, owner 29 Nov: "that should be DI'd in"): one store per worker, owned by `FileBuffers`; this crate reaches it only through the buffers' calls `prepare`, `write`, `read`, `answers`, `pack`, `population`, `release`; `FileBuffers::store` is pub(crate) in operators]
DECIDED: DECISIONS.md 11.5, accepted 29 Nov (owner: accept all picks for now): project's budget guard: build api.txt's six `FileRefusal` variants, `InputWithheld` and `OverBudget` among them (project's R1, CONSIST 28 Nov); the guard is restored (DECISIONS.md 11.5 accepted), so `OverBudget` stays
```
