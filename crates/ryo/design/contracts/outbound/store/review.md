# outbound/store: re-review against REVIEW-CHECKLIST.md (29 Nov, bead ryo-fmx3.1.13.23.4.153)

Brief: `briefs/rereview.md`. Read: REVIEW-CHECKLIST.md, PATTERN.md, mechanisms.md, checks/review-prechecks.md, dataflow.md,
leaks.md, gate-outcome.md, gate-nocopy.md, stub-compile.md, tm-entries.md, tm-violations.md, perf-gains.tsv, and this crate's
sheet.md, api.txt, summary.md, brief.md, moves.tsv, tests.tsv; code read at 2a207464c and f4ae3bd802.

Scripts run 29 Nov, for this crate (checks/*.py; not stub-workspace.py and not cargo, per the brief): check-plain, check-types,
check-quotes, check-graph, check-di, check-ledger, coverage, tests-coverage, leaks, dataflow and decisions print nothing for
outbound/store. Before the revision check-files printed one line (no section 5t Files list) and check-workorders one
(brief.md:54, a gate line that is not a command); after it both print nothing for this crate. Other crates' lines in the last runs
(check-types, check-di, dataflow's ryoql parse, decisions for screen, corpus and sdk) come from reviewers editing them at the
same time. A4, A5, B4, I5 and K3 are judged from the last recorded results and my own reading, not re-run: stub-compile.md
(29 Nov: 29 crates, cold `cargo check --all-targets -D warnings`, 0 errors, 0 warnings; the store's `impl Tables for Store` with its
four associated types, defects 8-10 settled) and dataflow.md:3 (the probe type-checks cold, 0 errors, 0 warnings). Moving
`Stores::new` from PORTS to FACTORIES does not change what the stub generator writes (it reads every section but NO LONGER PUBLIC
the same way), and dataflow.py still makes `Stores::new()` a factory node after the move (run 29 Nov, 0 failures, before another
crate's edit broke its parse).

## The table

| check | before | fix | after |
|---|---|---|---|
| A1 | FAIL: `Stores::new` sat under PORTS while FACTORIES read "none: an edge builds nothing here", against sheet 5j ("FACTORIES: `Stores::new`"); under FACTORIES sat stray comments and a dangling fragment (api.txt:118-122 before) | `Stores::new` moved to FACTORIES; the errors note and the two crate-internal traits moved to the header | PASS: api.txt has USE CASES (none), PORTS (64 lines), FACTORIES (1), then NO LONGER PUBLIC |
| A2 | PASS: no use case; every public type is reachable from the impls' associated types (Table, Reader, Prepared, Writer, Packed, Answers, Cursor, Store) | none | PASS |
| A3 | PASS: every trait implemented (`Tables`, `TableRead`, `ColumnRead`, `TableWrite`, `TableFill`, `StoreFactory`) is declared by domain/table, used by operators, execute, project and lint | none | PASS |
| A4 | PASS (stub-compile.md: the store crate builds against table's traits; not re-run) | none | PASS (reading: no signature changed) |
| A5 | PASS (stub-compile.md; NO LONGER PUBLIC holds `lend` and `column_into` with reasons, api.txt:126-127 before) | none | PASS |
| A6 | FAIL: the one factory was listed as a port | moved to FACTORIES, tagged; only the SDK and the command line call it (dataflow.md rows 6-7; edges/sdk/sheet.md:371) | PASS |
| A7 | PASS: brief DONE WHEN line 1 runs `checks/listing-diff.py ryo_store` | its "rustdoc JSON may stand in" alternative dropped (I4) | PASS |
| B1 | PASS (check-plain) | none | PASS |
| B2 | PASS (check-plain) | none | PASS |
| B3 | PASS (check-types: no store type defined twice) | none | PASS |
| B4 | PASS (stub-compile.md) | none | PASS |
| B5 | FAIL: api.txt:11-12 said "slices of words ... absent", but `Store::renumber(.., &[CellWord], &[CellWord])` carries two bare slices used as maps (file cells, symbol cells), a layout word; the other slices (`row`, `column`, `gather`, `matching`, `take`) are the table listing's trait shapes PATTERN.md section 8 accepts | header corrected and tagged; the two maps listed for table below | FAIL until domain/table names the two maps (Needs other crates 1); the store's lines follow table's |
| C1 | PASS: `Stores::new()` takes nothing; the store holds no collaborator | none | PASS |
| C2 | PASS (check-di: nothing for the store; `StoreFactory::worker` is the factory itself) | none | PASS |
| C3 | PASS: each call takes the table, shape, packed piece or column it acts on | none | PASS |
| C4 | PASS: no injected collaborator, no generic service | none | PASS |
| C5 | PASS: no `dyn` on any line; the fill sink's `&mut dyn TableFill` is the language listing's | none | PASS |
| C6 | FAIL: sheet section 8 named `ryo_store` as a dev-dependency of operators' benches and python's `fillers` bench (PATTERN.md section 7: "not even as a dev-dependency") | section 8: operators' benches build over the table's reference store; python's uses a collecting `TableFill` (as languages/moves.tsv:322 already says) | PASS |
| C7 | PASS: tests.tsv:3 runs ryo_table's contract cases over `Stores`; callers' tests use the table's reference store, a few lines | none | PASS |
| D1 | PASS: `nu-hex-store` (nu-hex 0.4.0, `concept-implements` tables; tm-entries.md:122) | none | PASS |
| D2 | FAIL: no section 5t Files list (check-files) | sheet 5t written: the whole tree, every file a primitive or a `<dir>.rs` holding mod lines | PASS (check-files prints nothing for the store) |
| D3 | FAIL: moves.tsv put main's two traits `KeptRoom` and `Poolable` and the pool, itself named `struct KeptRoom`, into one `tables/kept_room/value.rs` (a trait in a value file, one name for a struct and a trait); the column `Index` was a second struct in `worker_table/value.rs` | `kept_room/` and `poolable/` are concepts (`interface.rs`, `service.rs`; Poolable's answers in `types.rs`); the pool is `tables/column_pool/value.rs` (`ColumnPool`); the index `tables/column_index/value.rs`; moves rows and tests.tsv rows follow | PASS |
| D4 | FAIL: `packed_table/value.rs` was to hold population.rs 36-370 and 374-673 (about 640 lines; `idiomatic.arch/file-length` max 400) | split by struct: `packed_words` (36-152), `packed_table` (153-370), `population` (374-571), `carried_block` (572-673, its test 674-710) | PASS: the largest file is `answer_rows/value.rs`, about 260 lines |
| D5 | PASS (check-graph; IMPORTS `table` = MAY IMPORT `ryo_table`), though sheet 9's Directions bullet still named `scheduler` | bullet corrected (J3) | PASS |
| E1 | PASS: V66 and V87 FIXED; V87 cites "sheet 5t Files", which now exists | none | PASS |
| E2 | PASS: `crate-store`, `nu-hex-store` and the allowlist at the new path (tm-entries.md:121-123) | none | PASS |
| E3 | PASS: `no-cell-copies` excludes and `test-only-features` names the new path | none | PASS |
| E4 | PASS: `no-cell-copies`, `test-only-features` drafted (tm-entries.md section 6) | none | PASS |
| F1 | FAIL: sheet 7 said "5 rows"; perf-gains.tsv rows 9, 23, 32 name outbound/store and had no item; row 39 is the store's by M13 | rows 9 (`StoreFactory::worker`), 23 (`Tables::population`), 32 (`matching`, `ColumnIndex`), 39 (the lent column's translation) added; row 18 and 54 restated (`pack`/`renumber`/`answers`; `WorkerShare` from execute) | FAIL for row 39 only: no listing line hands the file's word map to the store (decision 13.8, Needs other crates 2); rows 9, 18, 22, 23, 25, 32, 37, 54 PASS |
| F2 | PASS: readers and cursors `Copy`, one shared table handle, owned cell lists only the fill's spare, no `dyn` | none | PASS |
| F3 | PASS: tests.tsv rows for allocations, crossings and translation, each alone in its process | a test for row 22's index kept per column added | PASS |
| F4 | FAIL: G1 read "pack/lend in the same image (decision 13.6)" (`lend` gone; the gate decision is 7); the two improvements lacked the cell that must show them | G1 names pack, renumber, population, answers and decision 13.7; variant C in the G1 cell, the dropped copies in dagster CPU and G3 | PASS |
| G1 | FAIL: sheet 8 had the fillers bench on `Stores::new().worker(WorkerCount(1))` and the lint images opening stores "through lint" | rows restated: the images through execute's `ScanWorkers::open`; the fillers and operators benches name no store; the store's own bench restored | PASS |
| G2 | PASS: the store's code at build 139 writes no stderr key or tracing event (0 in its five files); the gate reads it only by G1's per-crate split | stated in sheet 8 | PASS |
| H1 | FAIL: "how their cells are laid out in memory, and where that memory comes from" | "The run's tables in memory." in sheet 1, summary and api.txt | PASS |
| H2 | PASS: pool policy, packing, index, answers and the translation's cache sit inside the crate; row 39's map crosses until 13.8 | sheet 7's "would still cross" line restated | PASS |
| I1 | FAIL: brief.md:54 "gate-nocopy.md G1 ... print PASS" is not a command | five gate commands (price-line-run, price-root-split by crate, price-malloc-calls, window-nine with window-table, nm) | PASS (check-workorders prints nothing for the store) |
| I2 | FAIL: the crate's `answer_rows`, `population` and `carried_block` files had no row here (their lines are moved by execute's, symbols' and project's rows); the brief left population.rs 371-673 to project | reference rows `from .. (moved by ..)` added, as coverage.py requires (one owner per line); brief LEFT BEHIND is now 371-373 | PASS (coverage: 0 failures); the claims belong here (Needs other crates 3) |
| I3 | FAIL: the old code's tests are all carried or explained, but `renumber`, `answers` and `write_retained`, listed calls, had no contract case | four new rows: renumber, answers, the column index, write_retained | PASS (32 rows: 1 carried, 16 restated, 15 new) |
| I4 | FAIL: "rustdoc JSON may stand in" (two commands in one), "the 24 test rows" (28 rows then), the gate line in prose | one listing command; "32 test rows"; the gate lines as commands with their expected results | PASS |
| I5 | PASS (stub-compile.md 0 errors, 0 warnings) | none | PASS (reading) |
| J1 | PASS (check-quotes: 0 failures) | none | PASS |
| J2 | PASS (check-ledger: 0 failures) | none | PASS |
| J3 | FAIL: the summary's PORTS listed `lend` and missed `write_retained`, `renumber`, `population`, `answers`, with "api.txt (133 lines)" and a stale Tastemaker row; sheet 5 said "8 types and 2 inherent functions ... 48 lines"; api.txt's STATUS said variant C had not run and IMPORTS named `scheduler`; moves rows 8, 37 and tests row 9 still said `lend` | each restated from the listing as it is, tagged | PASS |
| K1 | PASS: dataflow.dot cluster_ryo_store has the seven adapter types and the factory `Stores::new()`, 8 implements edges to ryo_table, builds from the SDK (2) and the command line (1) | none | PASS |
| K2 | PASS (dataflow.py: 0 failures) | none | PASS; the missing word map (F1) is a consumed value no listing makes, which the script cannot see |
| K3 | PASS (dataflow.md:3: the probe 0 errors, 0 warnings) | none | PASS (reading) |
| L1 | PASS (leaks.py; prose that names a corpus or a language is outside its scope by leaks.md) | none | PASS |
| L2 | PASS (leaks.py) | none | PASS |
| L3 | PASS: the store names no relation or kind; cell kinds are the table's | none | PASS |
| L4 | PASS: no benchmark pack is read; the store's bench is its own divan bench | none | PASS |

Fails before: A1, A6, B5, C6, D2, D3, D4, F1, F4, G1, H1, I1, I2, I3, I4, J3 (16). Fails after: B5 and F1 (row 39), both waiting
on other crates and, for F1, the owner.

## Needs other crates (for the reconcile pass)

1. **domain/table, `Tables::renumber`** (B5): the two `&[CellWord]` maps are bare slices used as maps. Name them, e.g.
   `ryo_table::FileRenumbering<'a>` and `ryo_table::WordRenumbering<'a>` (newtypes over the slice, build 139's
   `CarriedBlock::receive` arguments); the store's line follows.
2. **domain/table, application/execute, domain/symbols: the word map** (F1, K2; DECISIONS.md 13.8). Build 139 translates a lent
   Symbol column through maps the packet makes once per file (`packet.rs:104-120`) and `fact_view::Column::Words` reads
   (`fact_view.rs:25`). M13 keeps that in the store; no listing hands the maps over. The symbols listing's header says "translated
   by its caller", the language listing and this sheet say "the store translates". Recommended: table adds one call that takes an
   opaque per-file `WordMap` (e.g. `Tables::write_filled(&mut self, &Self::Prepared, RowCount, &WordMap) -> Self::Writer`), execute
   makes it from the file's `Dictionary` and the worker's, and symbols' header follows.
3. **application/execute moves.tsv:47, :100-103; domain/symbols moves.tsv:39-40; application/project moves.tsv:66-67** (I2):
   their destinations are this crate's files. Hand the claims to outbound/store (their rows become `from .. (moved by
   outbound/store)` and this crate's reference rows become claims), so one builder writes each file and
   `checks/crate-map-from-moves.py` gives those lines to `ryo_store` in G1's per-crate split (today it gives them to the claiming
   crate). Destinations to follow: population.rs 374-571 to `tables/population/value.rs`, 572-673 to
   `tables/carried_block/value.rs` (not `packed_table/value.rs`). symbols row 39's note ("replaced by a FrozenDictionary of only the
   texts kept") is stale since M2 kept `answer::Words` inside the store's rows.
4. **application/execute moves.tsv:54** (`answer/report.rs`): "becomes `RuleAnswer::{Rows { table, ..` predates M1; the `rows`
   field is now the store's `AnswerRows` (`RuleAnswer::Rows { rows: S::Answers }`).
5. **perf-gains.tsv row 9** (shared file): its interface column reads `ryo_store::Stores::worker(WorkerCount)`; it is
   `ryo_table::StoreFactory::worker(WorkerShare)` since DI 28 Nov.
6. **domain/operators sheet**: say that its restored `kernels` and `graphs` benches build over the table's reference store, not
   `ryo_store` (PATTERN.md section 7); this sheet's section 8 now says so.

## Owner questions

- **13.8: how a file's word map reaches the store's translation.** My pick: the store translates, as build 139's `fact_view`
  does, and execute hands it the file's map once per file through one table-listing call (sheet section 10 decision 8,
  summary 8). Why: it moves build 139's mechanism whole (perf row 39, django 16.29 -> 13.93 CPU-s) and copies nothing out of the
  store; the alternative, execute translating each Symbol column itself, moves the translation out of the reader where
  build 139 does it.
