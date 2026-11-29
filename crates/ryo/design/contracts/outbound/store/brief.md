DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md): build 139's mechanisms move behind the contract, never redesigned: M1 `AnswerRows` (build 139's `Reported.rows`, `Row`, `Layout`, `Words`, finish/answer.rs) with `answers`; M3, M4 `pack` is `World::carry`, `lend` goes, `renumber` is `CarriedBlock::receive`, and `Population`/`CarriedBlock` (finish/population.rs 374-673) move here; M47 (29 Nov) `Store::write_retained`, build 139's `Table::retained`, called at its seven sites; M6 REMOVED 29 Nov (owner, 29 Nov: "unless we can capture this as a tm violation we need to stub it out right now"): no `column_into`, the keyed antijoin reads by cursor; M13 the lent-column translation through the word cache stays (decision 5). Each is stated in the sheet's decision (its MOVE line) and the listing.

```
BEAD: <id>            WORKTREE: <the new branch's worktree>
CRATE: crates/ryo/crates/outbound/idiomatic-sh-ryo-store
SHEET: build/ports/stage2/contracts/outbound/store/{sheet.md, api.txt, moves.tsv, tests.tsv}  (evidence repository; C below)
1. MOVE (moves.tsv, 52 rows: 2 path-only, 1 signature, 35 rewritten, 2 restored-main, 12 left-behind)
   2a207464c crates/ryo/crates/executor/src/finish.rs
              217-291, 3720-3756                    -> src/domain/tables/service.rs              impl ryo_table::Tables for Store (+ TableRead, ColumnRead, TableWrite, TableFill)
              155-168,192-215 + finish/recycle.rs 1-21,76-133 -> src/domain/tables/kept_room/value.rs   the thread-local size-class pool, unchanged policy
              161-163,186 (+ KEEP, IX_CELLS)        -> src/domain/tables/constants.rs            signature (typed counts)
              172-184 PoolBudget                    -> src/domain/tables/{stores, store}/value.rs  Stores (StoreFactory) and Store (the share, not Send)
              142-153,239-291, 3785-3989 (Index)    -> src/domain/tables/{prepared_shape, worker_table}/value.rs
   2a207464c .../finish/fact_view.rs 1-175          -> src/domain/tables/{worker_reader, worker_column}/value.rs   one Copy reader, the cursor, the one-pass translation
   2a207464c .../finish/population.rs 36-370, 674-710 -> src/domain/tables/packed_table/value.rs (+ value_test.rs)   PackedTable, pack, renumber (M3, M4); + population.rs 374-673 (Population, CarriedBlock, M4, M5) and finish/answer.rs (AnswerRows, M1) to the same tables/ values
   2a207464c .../reader_run/packet.rs 157,226-240 and language domain/facts/types.rs 265-277 -> prepared_shape (spare) and worker_writer (TableFill)
   f4ae3bd802 crates/ryo/crates/operators/src/domain/kept_room/** -> src/domain/tables/kept_room/   restored-main / rewritten (KeptRoom, Poolable; 11 rows)
   f4ae3bd802 crates/ryo/crates/execution_runtime/src/outbound/facts/{interface.rs, fixtures/contract.rs, adapters/memory/adapter_test.rs}
                                                    -> stores, store, fixtures/contract.rs, store/value_test.rs   rewritten (main's port shape and cases)
   f4ae3bd802 crates/ryo/crates/operators/tests/allocation.rs -> tests/allocations.rs; new tests/crossings.rs, tests/translation.rs
   f4ae3bd802 crates/ryo/crates/execution_runtime/benches/performance/facts/bench.rs -> benches/performance/store/bench.rs   restored-main
   LEFT BEHIND finish.rs 100-141 (Ty, V, NULL: typed cells are relations', kinds table's), 252-257, 3838-3846/3914-3956 (multi-column
               join hash: operators); recycle.rs 22-75 (row lists: operators); population.rs 371-673 (project); file_version.rs (tree, execute);
               packet.rs rest (execute); language node_table/** (domain/tree, 13.1 made); core memory/** (MemoryPort to lint, 13.2);
               main facts memory/spill adapters, words, fake, project-phase fixtures; main kept_room constants and module files
2. BUILD TO api.txt (58 public lines counted above # NO LONGER PUBLIC: 0 USE CASES, all PORTS (the ryo_table contract it implements and the
   types it names), Stores::new the one factory call; the sheet's SURFACE note says 59). The built crate's generated listing must equal it.
   Every field private; no Option; no dyn; Store, WorkerTable, WorkerReader, WorkerWriter not Send; Stores Send + Sync + Clone.
3. MAY IMPORT: ryo_table only (DI 28 Nov; not ryo_scheduler: the share is ryo_table::WorkerShare). Outside: rustc-hash. Feature
   crossings = ["idiomatic-sh-ryo-table/fixtures"], test-only. Dev: ryo_table with `fixtures`, the crate itself with `crossings`, divan.
4. TESTS (tests.tsv, 25 rows: 1 carried, 15 restated, 9 new). ryo_table's contract cases over Stores (the table work order's last row);
   the store's port contract (6 of main's facts cases restated, packed forms new); the share and the Send bounds; 11 pool rows; the
   three NOCOPY binaries (allocations, crossings, translation), each alone in its process.
5. PERF TO HOLD: perf rows 18 (packed answer rows: peak 1,510.0 MiB, retained 58,324,039 bytes on dagster), 22 (one index per column
   per table), 25 (filled columns read in place; TableFill::take), 37 (size-class pool, 32 MB, 1/16 cap: jemalloc -14 to -17%),
   54 (share per active worker), and the store's part of 9, 23, 32. Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139
   re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED.
   Gate cells: G1 instructions in ryo_store no more than +0.2% on fastapi and dagster (and hono, ripgrep, root) against build 139,
   pack/lend in the same image (decision 13.6); G2 peak memory at build 139 or better beyond noise on the nine benches, ten
   workers included; G3 allocator calls no more than +0.5%; G4 no Crossings, CountingStore or CountingAllocator symbol in the
   four release images.
   EXPECTED IMPROVEMENTS this crate carries (gate-outcome.md): variant C's reads behind the store (-0.068% fastapi, -0.294%
   dagster Ir); hot data never copied out (2,007,200 cells on dagster).
6. TASTEMAKER: crate-store, nu-hex-store (implements = [{ concept = "tables", crate = "ryo_table", interface = "Tables" }]),
   internal-package-allowlist with allowed-packages = ["idiomatic-sh-ryo-table"] (as tm-entries.md now has it, CONSIST 28 Nov
   item l); no-cell-copies and test-only-features (tm-entries.md section 6) pass on the crate.
7. DONE WHEN (C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts):
   cargo public-api -p idiomatic-sh-ryo-store -sss > /tmp/ryo_store.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_store /tmp/ryo_store.api   prints nothing (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations)
   cargo test -p idiomatic-sh-ryo-store --features crossings     (the 24 test rows of tests.tsv pass; none ignored)
   cargo bench -p idiomatic-sh-ryo-store --bench performance --no-run
   cargo tree -p idiomatic-sh-ryo-store --edges normal --depth 1 | grep 'idiomatic-sh-ryo'    prints itself and idiomatic-sh-ryo-table only
   git grep -n -E 'finish::(Table|PoolBudget|take_col)|recycle::|FilledColumns|FactsPort|KeptPool' -- crates/ryo    prints nothing
   gate-nocopy.md G1 (PRICE_BY_CRATE=1 row ryo_store), G2, G3, G4 print PASS
   tm check crates/ryo    passes crate-store, nu-hex-store, the allowlist, no-cell-copies, test-only-features with no new violation
8. DO NOT: change the pool's policy (POOL_CELLS, CLASSES, the 1/16 cap, thread-local pools); make Store or a table Send; hand out a
   column vector, a slice of words or an Rc; copy cells outside the packing; re-encode a word; import symbols, scheduler, tree or
   relations; add a trait of its own or a public item; build a spill adapter; enable `crossings` by default.

DECIDED: DECISIONS.md 13.2, accepted 29 Nov (owner: accept all picks for now): MemoryPort is inbound/lint's, not the store's
Not blocking: 13.1, 13.3, 13.4 made 28 Nov; 13.5 no longer asked (DI 28 Nov); 13.6 is the gate cell of line 5.
```
