DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
PICKS 29 Nov (owner: "sure whatever those look fine"; PENDING.md): Pick 6: the store implements `Tables::write_filled` and keeps build 139's translation of a lent Symbol column through the word cache (fact_view.rs:25; perf row 39), reading the `WordMap` execute hands it once per file.
RECONCILE 29 Nov (bead ryo-fmx3.1.13.23.4.164; reconcile.md; sheet section "RECONCILE 29 Nov"): `renumber` takes the table's named maps; this crate claims answer.rs and population.rs's lines into `answer_rows/`, `population/`, `carried_block/` (moves.tsv); tests.tsv runs the table's `store_factory` contract cases.
MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md): build 139's mechanisms move behind the contract, never redesigned: M1 `AnswerRows` (build 139's `Reported.rows`, `Row`, `Layout`, `Words`, finish/answer.rs) with `answers`; M3, M4 `pack` is `World::carry`, `lend` goes, `renumber` is `CarriedBlock::receive`, and `Population`/`CarriedBlock` (finish/population.rs 374-673) move here; M47 (29 Nov) `Store::write_retained`, build 139's `Table::retained`, called at its seven sites; M6 REMOVED 29 Nov (owner, 29 Nov: "unless we can capture this as a tm violation we need to stub it out right now"): no `column_into`, the keyed antijoin reads by cursor; M13 the lent-column translation through the word cache stays (decision 5). Each is stated in the sheet's decision (its MOVE line) and the listing.

```
BEAD: <id>            WORKTREE: <the new branch's worktree>
CRATE: crates/ryo/crates/outbound/idiomatic-sh-ryo-store
SHEET: build/ports/stage2/contracts/outbound/store/{sheet.md, api.txt, moves.tsv, tests.tsv}  (evidence repository; C below)
1. MOVE (moves.tsv, 59 rows: 2 path-only, 1 signature, 42 rewritten, 2 restored-main, 12 left-behind; files as sheet 5t) [changed: RECHECK-SHARED 29 Nov: N52: was 57 (40 rewritten): `column_pool/interface.rs` and its module file] [changed: REVIEW 29 Nov: D2, D3, D4, I2: was 52 rows]
   2a207464c crates/ryo/crates/executor/src/finish.rs
              217-291, 3720-3756                    -> src/domain/tables/service.rs              impl ryo_table::Tables for Store (+ TableRead, ColumnRead, TableWrite, TableFill)
              155-168,192-215 + finish/recycle.rs 1-21,76-133 -> src/domain/column_pool/service.rs   the thread-local size-class pool (`ColumnPoolService`, implementing `ColumnPool`), unchanged policy [changed: RECHECK-SHARED 29 Nov: N52: the column pool injected through `Stores::new` (PATTERN.md section 9 rule 5 names a pool; the coordinator's decision 4): was the value `tables/column_pool/value.rs`]
              161-163,186 (+ KEEP, IX_CELLS)        -> src/domain/tables/constants.rs            signature (typed counts)
              172-184 PoolBudget                    -> src/domain/tables/{stores, store}/value.rs  Stores (StoreFactory) and Store (the share, not Send)
              142-153,239-291                       -> src/domain/tables/{prepared_shape, worker_table}/value.rs
              3787-3912,3958-3989 (Index)           -> src/domain/tables/column_index/value.rs   one column's index, kept in the table
   2a207464c .../finish/fact_view.rs 1-175          -> src/domain/tables/{worker_reader, worker_column}/value.rs   one Copy reader, the cursor, the one-pass translation
   2a207464c .../finish/population.rs 36-152    -> src/domain/tables/packed_words/value.rs   the packed column forms (`Words::pack`)
              153-370                               -> src/domain/tables/packed_table/value.rs   PackedTable, pack (M3)
              374-571, 572-673 (+ 674-710 test)     -> src/domain/tables/{population, carried_block}/value.rs (+ carried_block/value_test.rs)   Population (M5), CarriedBlock and renumber (M4); the lines are moved by application/project/moves.tsv:66-67 into these files
   2a207464c .../finish/answer.rs 1-58,101-198,232-260,268-341 -> src/domain/tables/answer_rows/value.rs   AnswerRows and answers (M1); moved by application/execute/moves.tsv:47, :100-103 and domain/symbols/moves.tsv:39-40 into this file
   2a207464c .../reader_run/packet.rs 157,226-240 and language domain/facts/types.rs 265-277 -> prepared_shape (spare) and worker_writer (TableFill)
   f4ae3bd802 crates/ryo/crates/operators/src/domain/kept_room/** -> src/domain/{kept_room, poolable}/ (traits, impls, types) and src/domain/column_pool/ (KeptPool folded) [changed: RECHECK-SHARED 29 Nov: N52: the column pool injected through `Stores::new` (PATTERN.md section 9 rule 5 names a pool; the coordinator's decision 4): was src/domain/tables/column_pool/]   restored-main / rewritten (KeptRoom, Poolable; 11 rows)
   f4ae3bd802 crates/ryo/crates/execution_runtime/src/outbound/facts/{interface.rs, fixtures/contract.rs, adapters/memory/adapter_test.rs}
                                                    -> stores, store, fixtures/contract.rs, store/value_test.rs   rewritten (main's port shape and cases)
   f4ae3bd802 crates/ryo/crates/operators/tests/allocation.rs -> tests/allocations.rs; new tests/crossings.rs, tests/translation.rs
   f4ae3bd802 crates/ryo/crates/execution_runtime/benches/performance/facts/bench.rs -> benches/performance/store/bench.rs   restored-main
   LEFT BEHIND finish.rs 100-141 (Ty, V, NULL: typed cells are relations', kinds table's), 252-257, 3838-3846/3914-3956 (multi-column
               join hash: operators); recycle.rs 22-75 (row lists: operators); population.rs 371-373 (project) [changed: REVIEW 29 Nov: I2: was 371-673; 374-673 are this crate's files (above)]; file_version.rs (tree, execute);
               packet.rs rest (execute); language node_table/** (domain/tree, 13.1 made); core memory/** (MemoryPort to lint, 13.2);
               main facts memory/spill adapters, words, fake, project-phase fixtures; main kept_room constants and module files
2. BUILD TO api.txt (104 public lines above # NO LONGER PUBLIC: 30 USE CASES (`StorePoint`, its variants, impls and re-export), 69 PORTS (the ryo_table contract it implements and the
   types it names, `write_filled` included, and the `ColumnPool` contract), 5 FACTORIES (`ColumnPoolService` with its `new`, impl and re-export; `Stores::new(P, I)`, called by the two edges only)) [changed: RECHECK-SHARED 29 Nov: N52: the column pool injected through `Stores::new` (PATTERN.md section 9 rule 5 names a pool; the coordinator's decision 4): was 96 (30, 65, 1)] [changed: RECHECK 29 Nov: A1, A7: was "65 public lines: 0 USE CASES, 64 PORTS", before PROFILING's lines and the missing `write_filled`] [changed: REVIEW 29 Nov: A1, A6: was "58 ... the sheet's SURFACE note says 59"]. The built crate's generated listing must equal it.
   Every field private; no Option; no dyn; Store, WorkerTable, WorkerReader, WorkerWriter not Send; Stores Send + Sync + Clone.
3. MAY IMPORT: ryo_table only (DI 28 Nov; not ryo_scheduler: the share is ryo_table::WorkerShare). Outside: rustc-hash. Feature  [changed: PROFILING 29 Nov: + measure (idiomatic-sh-ryo-measure, the injected kit); dev: idiomatic-sh-ryo-measure with features ["fixtures"]]
   crossings = ["idiomatic-sh-ryo-table/fixtures"], test-only. Dev: ryo_table with `fixtures`, the crate itself with `crossings`, divan.
   [changed: PROFILING 29 Nov: settlement 5: the store's `crossings` feature is dropped; its crossing test counts through `RecordingCounts::enters` over the store's own points (`Stores::new(RecordingKit)`), no feature]; dev: idiomatic-sh-ryo-measure with features ["fixtures"]
4. TESTS (tests.tsv, 35 rows: 1 carried, 16 restated, 18 new [changed: RECHECK-SHARED 29 Nov: N52: + `stores_take_and_give_columns_through_the_injected_pool`; was 34, 17 new]) [changed: RECHECK 29 Nov: I3: was "32 rows: 1 carried, 16 restated, 15 new"; RECONCILE's factory row and PROFILING's points row came since] [changed: REVIEW 29 Nov: I3: was 25 rows; renumber, answers, the column index and write_retained gained rows]. ryo_table's contract cases over Stores (the table work order's last row);
   the store's port contract (6 of main's facts cases restated, packed forms new); the share and the Send bounds; 11 pool rows; the
   three NOCOPY binaries (allocations, crossings, translation), each alone in its process.
5. PERF TO HOLD: perf rows 18 (packed answer rows: peak 1,510.0 MiB, retained 58,324,039 bytes on dagster), 22 (one index per column
   per table), 25 (filled columns read in place; TableFill::take), 37 (size-class pool, 32 MB, 1/16 cap: jemalloc -14 to -17%),
   54 (share per active worker), and the store's part of 9 (the budget at `StoreFactory::worker`), 23 (`Population` over shared
   pieces, read in place), 32 (`matching` on the lent reader) and 39 (the lent column's one-pass translation, M13; its map's way
   in is DECISIONS.md 13.8) [changed: REVIEW 29 Nov: F1: rows 9, 23, 32, 39 named with the item that keeps each (sheet 7)]. Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139
   re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED.
   Gate cells: G1 instructions in ryo_store no more than +0.2% on fastapi and dagster (and hono, ripgrep, root) against build 139,
   pack, renumber, population and answers in the same image (decision 13.7) [changed: REVIEW 29 Nov: F4: was "pack/lend ... (decision 13.6)"; `lend` left with M4 and the gate decision is 7]; G2 peak memory at build 139 or better beyond noise on the nine benches, ten
   workers included; G3 allocator calls no more than +0.5%; G4/G5 no `profile_tools`, `RecordingCounts`, Crossings, CountingStore or CountingAllocator
   symbol in `tm`, `vec`, `vec_ts`, `vec_rust` and the release `ryo` [changed: RECHECK 29 Nov: N54: was "no Crossings, CountingStore or
   CountingAllocator symbol in the four release images"; gate-nocopy.md G5 adds the real tools and the release `ryo`].
   EXPECTED IMPROVEMENTS this crate carries (gate-outcome.md): variant C's reads behind the store: -0.068% fastapi, -0.294%
   dagster instructions against build 139, shown in the G1 cell (inside the window's noise, so in G1 only); no column copies:
   119,471 `owned_column_into` calls and 2,007,200 copied cells on dagster go, shown in the dagster CPU cell and G3 (not timed) [changed: REVIEW 29 Nov: F4: each improvement now names the cell that must show it].
6. TASTEMAKER: crate-store, nu-hex-store (implements = [{ concept = "tables", crate = "ryo_table", interface = "Tables" }]),
   internal-package-allowlist with allowed-packages = ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-measure"] (tm-entries.md's line
   still names table alone, CONSIST 28 Nov item l: a shared change reported in recheck/outbound-store.md) [changed: RECHECK 29 Nov: E2:
   was `["idiomatic-sh-ryo-table"]`, which refuses item 3's measure import]; no-cell-copies and test-only-features (tm-entries.md section 6) pass on the crate.
7. DONE WHEN (C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts; the five gate lines run from /workspaces/ryo-poc-evidence/next/build by the integrator, gate-nocopy.md, where <tag>, <REV>, <OUTDIR> are the gate's run tag, revision and image folder):
   cargo public-api -p idiomatic-sh-ryo-store -sss > /tmp/ryo_store.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_store /tmp/ryo_store.api   prints nothing (CONSIST 28 Nov: checks/listing-diff.py normalises paths, whitespace and the listing's notations) [changed: REVIEW 29 Nov: I4: "rustdoc JSON may stand in" dropped: one command]
   cargo test -p idiomatic-sh-ryo-store     the 34 test rows of tests.tsv pass, none ignored [changed: RECHECK 29 Nov: I4: was 32] [changed: REVIEW 29 Nov: I4: was 24]
   cargo bench -p idiomatic-sh-ryo-store --bench performance --no-run    exits 0 (builds the restored bench) [changed: RECHECK 29 Nov: I4: no expected result was stated]
   cargo tree -p idiomatic-sh-ryo-store --edges normal --depth 1 | grep 'idiomatic-sh-ryo'    prints itself, idiomatic-sh-ryo-table and idiomatic-sh-ryo-measure only  [changed: PROFILING 29 Nov: + idiomatic-sh-ryo-measure, the injected kit]
   git grep -n -E 'finish::(Table|PoolBudget|take_col)|recycle::|FilledColumns|FactsPort|KeptPool' -- crates/ryo    prints nothing
   PRICE_COMPARE_TAG=<tag> python3 one-engine/scripts/price-line-run.py <REV> <OUTDIR> cg fastapi dagster hono ripgrep root    writes both arms' traces, findings equal build 139's [changed: REVIEW 29 Nov: I1, I4: the five gate lines replace "gate-nocopy.md G1 (PRICE_BY_CRATE=1 row ryo_store), G2, G3, G4 print PASS", which was not a command]
   for p in fastapi dagster hono ripgrep root; do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 one-engine/scripts/price-root-split.py <tag> || exit 1; done    exits 0: CRATE ryo_store and TOTAL within +0.2% (or ryo_store below the 1% floor)
   for p in fastapi dagster hono ripgrep root; do python3 one-engine/scripts/price-malloc-calls.py <tag> $p || exit 1; done    exits 0: MALLOC within +0.5% on each
   codex/lane.sh window bash tm-int/scripts/window-nine.sh <tag> "b139=$REFERENCE_IMAGES@$REFERENCE_REVISION,new=<OUTDIR>@<REV>" cold && python3 tm-int/scripts/window-table.py <tag>-new    every peak cell of new at or below b139's median x (1 + that cell's NF from nf139)
   for i in tm vec vec_ts vec_rust ryo; do nm --defined-only <OUTDIR>/$i | grep -cE 'profile_tools|RecordingCounts|Crossings|CountingStore|CountingAllocator'; done    prints 0 five times [changed: RECHECK 29 Nov: N54: G5's real-tool names and the release `ryo` added; was four images, three names]
   tm check crates/ryo    passes crate-store, nu-hex-store, the allowlist, no-cell-copies, test-only-features with no new violation
8. DO NOT: change the pool's policy (POOL_CELLS, CLASSES, the 1/16 cap, thread-local pools); make Store or a table Send; hand out a
   column vector, a slice of words or an Rc; copy cells outside the packing; re-encode a word; import symbols, scheduler, tree or
   relations; add a trait of its own or a public item; build a spill adapter; enable `crossings` by default (settlement 5: the feature is gone; add no feature).
9. PROFILE (profiling.md; PATTERN.md section 9; REVIEW-CHECKLIST.md N; locked spec profiling-beads/13-store.md)  [changed: PROFILING 29 Nov: new item]
   TAKES INSTRUMENTS: `Stores::new` (with the injected pool `P: ColumnPool`, [changed: RECHECK-SHARED 29 Nov: N52: the column pool injected through `Stores::new` (PATTERN.md section 9 rule 5 names a pool; the coordinator's decision 4)])   each `I: ryo_measure::instruments::interface::Instruments` (generic, never dyn), or `E::Instruments` of its environment; the edge hands a clone of its kit (`ryo_scheduler::GateKit` in the product and gate images)
   POINTS: `store.factory.worker` (`FactoryWorker`); `store.tables.prepare` (`TablesPrepare`) (per step); `store.tables.write` (`TablesWrite`); `store.tables.write_retained` (`TablesWriteRetained`); `store.tables.write_filled` (`TablesWriteFilled`); `store.tables.distinct` (`TablesDistinct`); `store.tables.release` (`TablesRelease`); `store.tables.pack` (`TablesPack`); `store.tables.renumber` (`TablesRenumber`); `store.tables.population` (`TablesPopulation`); `store.tables.answers` (`TablesAnswers`); `store.reader.translate` (`ReaderTranslate`); `store.reader.index` (`ReaderIndex`); `store.population.postings` (`PopulationPostings`); `store.population.full` (`PopulationFull`); `store.writer.column` (`WriterColumn`); `store.writer.gather` (`WriterGather`); `store.writer.append` (`WriterAppend`); `store.writer.finish` (`WriterFinish`); `store.fill.take` (`FillTake`); `store.fill.column` (`FillColumn`); `store.pool.take` (`PoolTake`)
   NOT MEASURED AT A POINT: each place below is per cell, per row, per element or per token (or has no work of its own); measured out of process by crate
      the answer words behind their lock (`answer::Words`): none: per-row
      `Tables::read` (`WorkerReader`, a pointer copy): none: per-cell
      `WorkerReader::cell`: none: per-cell
      `WorkerColumn::at`: none: per-cell
      `WorkerReader::kind`, `WorkerReader::rows`: none: per-cell
      `WorkerReader::column` (the cursor, matched once per column): none: per-cell
      `WorkerReader::matching` (`Index::get`): none: per-row
      `WorkerWriter::row` (`Table::push_row`): none: per-row
      `ColumnPoolService` (`ColumnPool::take`, `give`): none: per column taken or given back; enclosed by `store.tables.write` and `store.tables.release` [changed: RECHECK-SHARED 29 Nov: N52: the column pool injected through `Stores::new` (PATTERN.md section 9 rule 5 names a pool; the coordinator's decision 4)]
   SWAPPABLE PARTS: swap the store as a whole (columnar, packed, another pool policy) -> already injected: `Stores` is the `ryo_table::StoreFactory` the edge hands to execute, project and operators at `new` (profiling-beads/13-store.md:42) [changed: RECHECK 29 Nov: N52, N56: the line was cut off at "operators a"]
      the column pool -> injected through `Stores::new(P, I)`: `P: ColumnPool` (`ryo_store::domain::column_pool::interface::ColumnPool`, `take`/`give`), build 139's thread-local size-class pool `ColumnPoolService` the one implementation the edges pass; levers L34, L35 become a second `ColumnPool`, not a second store [changed: RECHECK-SHARED 29 Nov: N52: the column pool injected through `Stores::new` (PATTERN.md section 9 rule 5 names a pool; the coordinator's decision 4); was "not injected on its own: it stays inside the store, thread-local as build 139 has it" (profiling-beads/13-store.md:46, superseded)]
   OWNS: none
   BENCH: benches/performance.rs (divan, harness = false) through the crate's public `new` with `Kit::all_off()` and its `fixtures`: main's `facts` restored over `Stores`, plus `tables/*`, `store_factory/worker`, each at N and 4N printing ns-per-element, ns-per-element-4n, growth-percent
   LANDING GATE: `store.tables.prepare` (per step): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff (`PRICE_BY_CRATE=1`, `CRATE ryo_store`)
      and the same bar, as the locked spec gives it (profiling-beads/13-store.md:110-125), for `store.factory.worker` (per job per worker), `store.tables.write`, `write_retained`, `write_filled`, `release` (per table), `store.tables.distinct` (per set), `store.tables.pack` (per file per crossing), `store.tables.renumber` (per carried block), `store.tables.population` (per cross-file run), `store.tables.answers` (per rule per file), `store.reader.translate`, `store.reader.index`, `store.population.postings`, `store.population.full` (once per column or population), `store.writer.*` (per set, per table), `store.fill.take`, `store.fill.column` (per filled column), `store.pool.take` (per column taken)
      [changed: RECHECK 29 Nov: N55: was "none (no per-step point)"; `store.tables.prepare` is crossed once per step (profiling-beads/13-store.md:11) and the locked spec carries a landing-gate line for every point]
   MAY IMPORT gains: measure (idiomatic-sh-ryo-measure); dev: idiomatic-sh-ryo-measure with features ["fixtures"] (RecordingKit, CountingAllocator)
   DO NOT: time, count or trace anything outside the injected kit; import profile_tools; build a kit or a tool inside the crate; put a point inside a per-cell, per-row, per-element or per-token loop
   DONE WHEN:
   cargo bench -p idiomatic-sh-ryo-store --bench performance -- --sample-count 3   exits 0 and prints the three growth measures for each bench
   benchmark-collector profile crate:ryo_store --by-crate --observers all --out /tmp/ryo_store-profile   exits 0 and writes /tmp/ryo_store-profile/by-crate.json
   python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static outbound/store && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/ryo_store-profile --crate ryo_store   prints nothing

DECIDED: DECISIONS.md 13.2, accepted 29 Nov (owner: accept all picks for now): MemoryPort is inbound/lint's, not the store's
Not blocking: 13.1, 13.3, 13.4 made 28 Nov; 13.5 accepted with its MOVE line (the translation stays in the store); 13.6 no longer asked (DI 28 Nov); 13.7 is the gate cell of line 5.
Owner question (REVIEW 29 Nov): DECISIONS.md 13.8, how a file's word map reaches the store's lent-column translation; the store's pick (summary 8) adds one table-listing call, not this crate's line, and this work order follows the table listing as reconciled.
```
