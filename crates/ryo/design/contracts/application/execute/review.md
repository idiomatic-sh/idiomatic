# application/execute: re-review against REVIEW-CHECKLIST.md (29 Nov)

Bead ryo-fmx3.1.13.23.4.150, brief `briefs/rereview.md`. Read: REVIEW-CHECKLIST.md, PATTERN.md, mechanisms.md,
checks/review-prechecks.md, dataflow.md, leaks.md, gate-outcome.md, gate-nocopy.md, tm-entries.md, tm-violations.md,
perf-gains.tsv and this crate's sheet.md, api.txt, summary.md, brief.md, moves.tsv, tests.tsv; build 139 code at 2a207464c.

Scripts run (29 Nov, this folder's files after the revision): check-plain 0; check-types 825 types, 0 defined twice;
check-quotes 1,677 / 0; check-graph 21 / 0; check-di: no execute line (operators' two remain); check-files: no execute line;
check-workorders: no execute line; coverage 13,719 tip files / 0; tests-coverage: no execute line; leaks 0; decisions 0
(DECISIONS.md and START.md regenerated: 10.14 open); check-ledger 305 / 0; dataflow.py 13 failures, 4 of them on this
crate's path steps or port (K2 below). Not run, per the brief: checks/stub-workspace.py and cargo. A4, A5, B4, I5 and K3 are
judged from stub-compile.md's last run (29 Nov: 29 crates, 0 errors, 0 warnings) and dataflow.md's last probe (0 errors,
0 warnings), plus my reading of the revised lines; the reconcile pass re-runs both.

## Checks

| check | before | fix | after |
|---|---|---|---|
| A1 three sections then NO LONGER PUBLIC | PASS: api.txt `# USE CASES`, `# PORTS`, `# FACTORIES (not a contract)`, `# NO LONGER PUBLIC` | none | PASS |
| A2 one use case, one method | PASS: `ScanUseCase::scan` only; `ScanWorkers` is its supertrait handle (PATTERN.md section 2); the rest is reachable from `scan`/`open` | none | PASS |
| A3 ports declared by their user | PASS: `ProjectTables`, `CrossFileSink` are called by `scan`, implemented by project | `HostTables` declared here too: `open` calls it, lint implements it | PASS |
| A4 implementer has everything public | PASS (stub-compile.md 29 Nov, 0 errors) | the new port signatures name only public types (`Shape`, `TableFill`, `Dictionary`, `HostedNumber`, `FileLanguage`, `S::Packed`) | PASS by reading; stub run pending (reconcile) |
| A5 everything else private, with a reason | PASS: every NO LONGER PUBLIC line carries `--` and its reason; none is `SURFACE private` | 4 lines added with `-- REVIEW 29 Nov (C2)` reasons (`store`, `parts`, `ScratchParts`, `RelationTable`) | PASS |
| A6 one factory per adapter, only edges call it | PASS by reading: `ScanUseCaseImpl::new` only, called by the edges' compositions | none | PASS |
| A7 listing equals api.txt | PASS: brief DONE WHEN line 1 runs `checks/listing-diff.py` | none | PASS |
| B1 no Option | PASS (check-plain 0) | none | PASS |
| B2 no bare primitive | PASS (check-plain 0) | none | PASS |
| B3 one definition per concept | PASS at the start | programs' REVIEW 29 Nov dropped `ryo_programs::LanguageNumber` meanwhile (check-types: "named in application/execute, defined by no listing"); `ryo_execute::LanguageNumber(pub u32)`, the place in `ScanInputs.languages`, as programs asks | PASS (check-types 0) |
| B4 enums list variants, structs fields | PASS (stub-compile.md) | new `HostTables` lines are a trait and methods | PASS by reading |
| B5 no layout word | PASS by reading: no `Vec<u64>`, `cols`, slot, `Rc<Table>`; "rows" names a relation's rows (as `TableRead::rows`), not a layout | none | PASS |
| C1 long-lived deps through `new` | PASS: screen, run, store factory | `ScanEnv::Bind` added (programs' binder, M8), through `new` | PASS |
| C2 no method takes or returns the store | **FAIL**: api.txt:60 `ScanScratch::store(&mut self) -> &mut S` (check-di); api.txt:62 `ScanScratch::parts -> ScratchParts { store: &mut S, .. }` (the same store in a struct) | both and `ScratchParts` go; host tables made by `open` from `ScanInputs.hosted` (new port `HostTables`, build 139's `host` closure called in `visit`'s set-up, check_session.rs:957); `ProjectTables::file_tables` writes into lent store writers (`&mut [&mut dyn TableFill]`) and the worker's dictionary, no scratch, no `RelationTable`; `scan` packs a crossing before `CrossFileSink::rows(.., S::Packed, ..)` (M3); sheet 5r | PASS (check-di: no execute line) |
| C3 methods take only what they act on | PASS (PATTERN.md section 7 allows the worker's scratch on a per-worker path) | `file_tables` now takes no scratch, only the file, its notes, language, wanted relations, the dictionary and the fills | PASS |
| C4 generic deps; one env when >3 or another crate's service | PASS: `ScanEnv` (form B) | four collaborators now, still one env | PASS |
| C5 `dyn` only per call/file, never on a domain trait except the fill sink | PASS: `&dyn FileProject`, `&dyn ProjectTables` per file; `&mut dyn TableFill` | + `&dyn HostTables` per worker per request; its `&mut dyn TableFill` is the fill sink | PASS |
| C6 only edges name concrete types | PASS: no store or service type named | none | PASS |
| C7 fixtures in a few lines; a test through fakes | PASS: `TestEnv`, seams.rs via recording fakes (tests.tsv 145-149) | fake `HostTables` added; `host_tables_contract` | PASS |
| D1 spec matches namespace | PASS: nu-hex 0.4.0 (brief 6, tm-entries.md:98) | none | PASS |
| D2 primitive file names | PASS (check-files) | no new file | PASS |
| D3 behaviour is one trait in interface.rs, implemented in service.rs | PASS: `domain/scanning/{interface,service}.rs` | none | PASS |
| D4 no file over the length rule, no catch-all | **FAIL** by reading: idiomatic-project's `file-length` (max-lines 400, `tastemaker/specs/idiomatic-project/0.3.5/spec.toml:8` at 2a207464c) holds for `crates/ryo` (`crates/ryo/tastemaker.toml:176`), and moves.tsv sends about 1,290 build-139 lines to `src/domain/scanning/service.rs` (rows 33-50, 108, 111, 119), 840 to `src/inbound/use_cases/scan/use_case.rs` (rows 9-14, 105) and 660 to `src/domain/scanning/file_inputs/value.rs` (rows 66-70); the DONE WHEN `tm check` would fail and the builder would be left to split them | not fixed in this pass (a file plan for 2,800 moved lines, with crate-private concepts): proposal under "Not fixed" | **FAIL** |
| D5 imports allowed; IMPORTS = MAY IMPORT | PASS (check-graph; sheet 9 and brief 3: the same 10) | none | PASS |
| E1 no open tm-violations row | PASS: V1, V15, V31, V56, V57, V77 FIXED; V42 DECISION settled (decision 9) | none | PASS |
| E2 `crate-execute` and spec entry | PASS: tm-entries.md:97-99 | none | PASS |
| E3 old-path rules have new versions | PASS: tm-entries.md section 7 rows 105-109 (`crate-executor` -> section 2), 35 (`crate-layers`), 70 (`fact-reads-through-lookup` with execute's path) | none | PASS |
| E4 relied-on rules drafted | PASS: `no-cell-copies` (6b), `static-domain-interfaces` and `test-only-features` (6a, 6c), `env-beside-struct` (5d) | none | PASS |
| F1 every live gain names an item | **FAIL**: perf-gains row 39 names this crate and had no line in sheet section 7; rows 13, 18, 20, 37 named withdrawn items (`Rows { table }`, "binds nothing", "open takes the store by value") | row 39 added; 13, 18, 20, 37 tagged with the items that keep them now (M1, M8, the injected factory) | PASS |
| F2 hot data stays in the store | PASS | the new fills take columns from the store's spare (`take`/`column`), `S::Packed` is the store's | PASS |
| F3 allocation and crossing tests | PASS: tests.tsv 150-152 | none | PASS |
| F4 PERF TO HOLD | **FAIL**: brief 5 claimed row 13's ten-worker improvement, which gate-outcome.md gives to programs, symbols, screen, operators, lint, scheduler (and M8 withdrew here); its rows list lacked 6, 7, 39 | expected improvements are gate-outcome.md's two (no column copies; the three-driver join, admission half: none of its own); ten-worker wall held to the floor; rows 6, 7, 39 added | PASS |
| G1 benchmarks still build | PASS: the lint images reach only the SDK (sheet 8) | none | PASS |
| G2 stderr keys and events kept | PASS: `ryo::node_counters` `runs`/`nodes` from `step_runs`/`nodes_made`; `CHECK_SESSION live` keys from `ScanClocks` | none | PASS |
| H1 Owns is one thing without "and" | **FAIL**: api.txt:8 "running .. and handing .." | "one file's scan: its prepared programs run over that file, its answers handed up once" (api.txt, sheet 1) | PASS |
| H2 each lever changes inside the crate | PASS: the per-file cache, the one lend, the frame, the `Tables::answers` call, the per-worker scratch; the other halves are other crates' levers (sheet 7) | history text for rows 18 and 37 updated | PASS |
| I1 no open choice; DONE WHEN lines are commands | **FAIL**: brief.md:77 "at the gate: .." (check-workorders) | a `for p in fastapi dagster hono ripgrep root; do .. price-root-split.py "$(git rev-parse --short=9 HEAD)" ..` command | PASS (check-workorders) |
| I2 moves.tsv covers the concept | PASS (coverage 0) | row 105 `bench_support.rs` rewritten here (M18), notes of 3, 11, 19, 21, 22, 24, 25, 54, 55, 59, 61, 87 updated | PASS (coverage 0) |
| I3 tests.tsv carries every test; contract tests per port | PASS | `host_tables_contract` added; `scan_binds_nothing_after_open` replaces `open_binds_nothing` (it proved M8's withdrawn pick); `open_makes_each_request_host_tables_once` replaces `parts_lends_store_and_layer_at_once` | PASS |
| I4 DONE WHEN runs as written | **FAIL**: the test-list line read `tests.tsv` relative to the worktree and printed MISSING for the two check rows and the `fixtures/contract.rs` cases, which are not tests of this crate; `cargo build --features bench-hooks` and "rustc-hash" alone contradict M18 (cpu-time in every build); the gate line was prose | absolute tests.tsv path and only Rust test rows; `cargo build --release`; cargo tree expects cpu-time; MAY IMPORT and moves row 3 say cpu-time normal | PASS by reading |
| I5 contracts compile together | PASS (stub-compile.md 29 Nov) | new lines transcribe as plain items | pending the reconcile stub run |
| J1 quotes match code | PASS (check-quotes 0) | no quote added | PASS |
| J2 ledger fates | PASS (check-ledger 0) | none | PASS |
| J3 summary matches listing | **FAIL**: promise 2 "never binds" against M8; code block `RuleAnswer::Rows { table }` against M1, `ScanScratch::store`; "exactly 9 crates" against 10; test counts | promises 2 and 4, the code block, the enforcement table and the callers line rewritten; decision 14 added | PASS |
| K1 dataflow.dot matches the listing | PASS | regenerated: `HostTables` a port node, `ScanWorkers -> HostTables` calls, `ScanEnv -> Bind` calls | PASS |
| K2 dataflow.py passes | PASS (0 failures at the start of this pass) | this crate's side done | **FAIL**, on other crates: `HostTables` has no implementer until lint lists one; dataflow_paths.py steps a22, a26, b23, b27 still name `ScanScratch::store`/`parts`; a40 names `Programs::emit` with `BoundEmit` (programs' revision) |
| K3 the probe type-checks | PASS (dataflow.md: 0 errors, 0 warnings) | none here (the probe is written from checks/dataflow_paths.py, never fixed in the probe) | **FAIL** until the paths are updated: `scratch.store()`, `scratch.parts()`, `ScanFile.hosted`, `ScanInputs` without `rules`/`hosted`, `ScanUseCaseImpl::new` with three arguments, `ryo_programs::LanguageNumber` |
| L1-L4 no leaks | PASS (leaks.py 0; no language or rule word in the new lines) | none | PASS |

Fails before: C2, D4, F1, F4, H1, I1, I4, J3. Fails after: D4 (this crate, not fixed in this pass); K2, K3 (wait on other crates and
checks/dataflow_paths.py).

## Needs other crates (for the reconcile pass)

1. **inbound/lint.** Implement `ryo_execute::HostTables` per request (an impl line on its listing): `shapes()` from each
   `HostRelation.declaration` (kinds by relations' `Catalog::host_cell_kind`), `fill(n, &mut Dictionary, &mut dyn TableFill)`
   as build 139's `bind_tables` (check_session/hosted.rs:91-130: Text through the dictionary, File by the path's place in the
   run, a row naming a file not in the run left out); check host rows' widths and kinds at admission (hosted.rs:62-120), so
   `fill` cannot fail. Hand them as `ScanInputs.hosted` (one per request, `RequestPlace` order), plus `ScanInputs.rules` (the
   rules the job's files enable) and `ScanLanguage.linked`. Stop making host tables and packing them (`JobOut.hosted`);
   `ScanFile` has no `hosted` and no store parameter; decode answers through `ScanScratch::symbols` (answers are
   `S::Answers`); no `scratch.store()`/`parts()`. Lint sheet 5 (lines 300-310, 495) and its moves take hosted.rs:56-134
   (`bind_tables`), which project's moves.tsv:78 leaves behind as replay-only although build 139's live `Batch` path calls it
   through the `host` closure (replay/batch.rs:623-637).
2. **application/project.** `impl ProjectTables for ProjectPopulation` (no `<S>`):
   `file_tables(&self, FileId, &Bytes, FileLanguage, &[Relation], &mut Dictionary, &mut [&mut dyn TableFill])`, writing each
   wanted relation into `fills[n]` (build 139's `read_file` then `slice` cells, Symbol cells through the dictionary); no
   scratch. `impl CrossFileSink<S> for FileHandover`: `rows` takes `S::Packed` (execute packs, as `World::carry` did in the
   visit). `ReceiveUseCase::receive` cannot reach the store through `&mut ScanScratch` any more; with M3 it packs nothing, so it
   takes the hand-over alone (or `&ScanScratch` for `symbols()` if it reads words). `CrossFileRequest.hosted: &[S::Packed]`
   can no longer be packed by lint from a worker's store: recommend `&'r [&'r dyn ryo_execute::HostTables]`, filled into each
   cross-file job's own store as `open` does. Project's moves.tsv:78 (`bind_tables`) is not left behind (item 1). Its contract
   run takes `host_tables_contract`'s sibling `project_tables_contract` in the fill form.
3. **domain/programs.** Its REVIEW 29 Nov (`Bind::bind -> BoundPrograms` per worker and language; `LanguageNumber` dropped) is
   taken here: `ScanEnv::Bind`, `ScanInputs.rules`, `ScanLanguage.linked`, `ryo_execute::LanguageNumber`. Its listing should
   say `Bind` is called by execute's `open` (it now is, dataflow: `ScanEnv -> Bind`).
4. **application/screen.** `prepare_screens` now takes `&BoundPrograms` (screen api.txt:48), which exist only per worker after
   `open` binds; execute still takes frozen `&Screens` in `ScanLanguage.screens` and `ScanInputs.unclaimed`, while its own
   M14 line says `open` prepares the screens per worker. One of the two must move: recommend `open` calls
   `prepare_screens` over the worker's `BoundPrograms` (M14), so `ScanEnv` names the prepare use case and `ScanInputs` loses
   the two `Screens` fields. Not changed here: it needs screen's revision settled first.
5. **domain/operators.** check-di's two operators lines (`FileBuffers::store`, `PlanInputs::fill(.., &mut S)`): whatever
   operators settles must still let this crate, the scratch's owner, reach its store privately between and inside runs (the
   language fill, the project and host fills, `Tables::answers`, `Tables::pack`, `release`): decision 10.8.
6. **outbound/scheduler.** Its moves.tsv claimed `bench_support.rs:3-6` (`thread_cpu`) for a while during this pass; this
   crate now moves the whole file (row 105, M18: execute takes the per-file clocks). If scheduler takes it again, coverage.py
   reports two claimants: one of the two rows must go.
7. **checks/dataflow_paths.py and dataflow.md** (shared, not a crate): path a steps 22 and 26, path b steps 23 and 27
   (`ScanScratch::store`, `ScanScratch::parts`) become `HostTables` handed in `ScanInputs.hosted` and decoding through
   `ScanScratch::symbols`; the probe's `host_table`, `decode` and `l6_job` (lines 413-470) follow; `ScanUseCaseImpl::new`
   takes `E::Bind`; `FileLanguage::Claimed(ryo_execute::LanguageNumber(0))`; dataflow.md D15's row.
8. **PATTERN.md section 7** (shared): "A scratch may lend its own state to its owner (`ScanScratch::store`, `parts`)" is no
   longer true; and "never a store, a factory or a dictionary layer as an argument of their own" needs decision 14's answer.
9. **UNKNOWNS.md U-execute-04** names `ScanScratch::store`; its FACT line still holds (File cells numbered by the path's place).

## Owner questions

- **Decision 14 (sheet section 10, summary, DECISIONS.md 10.14, open).** A port this crate calls (`HostTables`,
  `ProjectTables`) is lent the worker's dictionary and a store writer for the call, as the language's
  `FactSource::fill(.., &mut Dictionary, &mut dyn TableFill)` is, against PATTERN.md section 7's "never .. a dictionary layer
  as an argument". **Recommend: allow it and say so in PATTERN.md** (build 139's `bind_tables` and `Layout::slice` write into
  the worker's run; nothing is copied; the `dyn` is the fill sink's).

## Not fixed in this pass

- **D4 (file length).** Proposal, by build 139 line counts (rewritten code may be shorter): `scan/use_case.rs` keeps the
  impls and the per-file orchestration (check_session.rs:1009-1178 and 1184-1645, about 630 lines, still over 400, so its
  first half, the screen passes and the fill between them, goes to a crate-private concept `domain/screening_pass/`; the cut
  line is to be read off the code); `domain/scanning/` keeps
  publishing (session.rs:285-301, 473-572; answer.rs:59-100, 199-231, 261-267; about 200); a concept `domain/carrying/`
  takes session.rs:573-626, frontier.rs:10-185, certificate.rs (about 280) and `domain/crossing_origins/` demand.rs:408-540
  and contribution.rs:321-414 (about 230); a concept `domain/completeness/` takes completeness.rs, coverage/service.rs,
  trust/service.rs, session.rs:302-397 and the `relation_read` value (about 350); `domain/file_relations/` takes named.rs:61-119,
  refusal.rs:102-140, finish/host.rs and session.rs:398-472 (about 240); `file_inputs/value.rs` splits into two values
  (`file_inputs`: packet.rs 1-156, 158-225; `file_columns`: packet.rs 241-595, reader.rs, host_columns.rs). Each concept needs
  its crate-private trait in `interface.rs` (PATTERN.md section 3), which is a design step, so it is listed rather than
  written into the work order here.
