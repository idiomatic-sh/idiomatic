# Build outbound/store

BEAD: ryo-fmx3.1.13.23.5.16            WORKTREE: /workspaces/ryo-build/store
BRANCH: claude/ryo-tree-store            PR BASE: claude/ryo-tree-tree
CRATE: crates/ryo/crates/outbound/idiomatic-sh-ryo-store  (library ryo_store)

C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts.

ryo_store owns the run's tables in memory: the one implementation of domain/table's contract (`ryo_table::Tables`,
`StoreFactory`, `TableRead`, `ColumnRead`, `TableWrite`, `TableFill`). It holds build 139's columnar tables, their
size-class column pool, the per-worker share of the pool, the Copy readers and cursors, the packed forms that carry a
   file's
tables out (`pack`, `renumber`, `population`), the packed answer rows (`write_answers`) and the lent-column translation
   through the
word cache. Execute, cross_file and operators reach it only through `ryo_table`'s traits, generic over the store; the
   two
edges build it once with `Stores::new(P, I)`, handing it the column pool (`P: ColumnPool`, build 139's
   `ColumnPoolService`)
and the `I: Instruments` adapter, and pass `Stores` as the `StoreFactory` to every `new` that needs one.

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.5.16 | this build (the BEAD line above) | open |
| ryo-fmx3.1.13.23.4.171.17 | the spec this build follows (spec.md section 0) | open |
| ryo-fmx3.1.13.23.4.14 | the crate's contract sheet (sheet.md) | open |

## 1. Inputs

| File | What it gives you |
|---|---|
| spec.md | what the crate is: contract, requirements, behaviour, decisions 1 to 19 |
| api.txt | the exact public interface (139 public lines above NO LONGER PUBLIC: 30 USE CASES, 100 PORTS, 9 FACTORIES) your built crate must equal |
| moves.tsv | every file or range to move, from where, and how it changes (73 rows) |
| tests.tsv | every test that must pass (36 rows) |
| sheet.md | the evidence: sections 5 (the interface), 5j (injection), 5t (files: every path), 5u (domain pattern), 6 (proof), 7 (perf gains), 8, 9, 10, Reconciled, Profiling |
| mechanisms.md | M1, M3, M4, M5, M6 (removed), M13, M47 |
| domain/table/api.txt | the contract you implement |
| ../../BUILD.md | the shared rules, the stubs (section 3 step 3), the lint settings, the PR stack |

Your dependencies are the generated stubs (BUILD.md section 3 step 3):

1. `git -C /workspaces/idiomatic-public-benchmark show "2a207464c:crates/ryo/Cargo.lock" > <scratch>/Cargo.lock`
2. `STUB_LOCK=<scratch>/Cargo.lock python3 C/checks/stub-workspace.py C <out>`
3. Enable `fixtures` on both table and measure stub dev-dependencies.

Ryo crates you import (2): idiomatic-sh-ryo-table, idiomatic-sh-ryo-measure. Not ryo_scheduler: the share is
`ryo_table::WorkerShare`. Outside crates: rustc-hash =2.1.3 (build 139's workspace version). Dev: divan and dhat =0.3.3.

## 2. Success criteria

| Criterion | Measure | Pass | Checked by | When |
|---|---|---|---|---|
| Compiles clean | `cargo check --all-targets --all-features`, clippy | 0 errors, 0 warnings | Builder (section 5) | in the worktree, against the stubs |
| Public interface equals api.txt | `cargo public-api -sss` through `checks/listing-diff.py` | prints nothing (139 public lines) | Builder (section 5) | in the worktree |
| Every tests.tsv test passes | `cargo test` | every test row of tests.tsv (36 rows) passes, none ignored; the three NOCOPY binaries alone in their process; stub failures listed as STUB-GAP at the Builder step | Builder; Integrator for the full run | worktree; bead .26 |
| Checklist A-N | section 4 | every line PASS or `n/a` with its reason | Builder and Integrator per row | before done |
| Findings identical to build 139 | `price-line-run.py` on fastapi, dagster, hono, ripgrep, root; the twelve workloads (`short-check.sh`) | findings equal build 139's | Integrator, gate | after the layer joins |
| Instructions in this crate and total (G1) | `price-root-split.py` with `PRICE_BY_CRATE=1`, pack, renumber, population and answers in the same image (decision 7) | CRATE ryo_store and TOTAL within +0.2% against build 139 (or ryo_store below the 1% floor) on fastapi, dagster, hono, ripgrep, root (gate-nocopy.md:13) | Integrator | after G1 step 1 |
| Allocator calls (G3) | `price-malloc-calls.py` | MALLOC within +0.5% on each of the five (gate-nocopy.md:15) | Integrator | as above |
| Peak memory (G2), one worker | window-nine cold, heap high water | `median(new) <= median(b139) x (1 + NF)`; dagster 419.3 MiB, Django 386.1, pandas 361.3, fastapi 240.0, each NF 0.00% (gate-outcome.md:300, :307, :314, :321; BUILD.md table) | Integrator, gate | quiet window |
| Peak memory (G2), ten workers | window-nine, heap high water | as above; dagster 1,492.5 MiB NF 0.19% (gate-outcome.md:299); Django 1,411.6 NF 1.18% (:306); fastapi 704.8 NF 0.52% (:320) | Integrator, gate | quiet window |
| Row 18 held | dagster | peak no more than 1,510.0 MiB; retained answer bytes no more than 58,324,039 (execute's P25 line measures it) | Integrator (execute's section 5) | after benchmarks joined |
| Test-only and real-tool symbols (G4, G5) | `nm --defined-only` over tm, vec, vec_ts, vec_rust, ryo | 0 symbols matching the patterns of gate-nocopy.md:90-91 (`Crossings`, `CountingStore`, `CountingAllocator`, `ryo_profile`, `idiomatic_sh_ryo_profile`, `profile_tools`, `InstrumentsOnAdapter`, `InstrumentsClockAdapter`, `InstrumentsRunCountersAdapter`, `RecordingInstruments`) (gate-nocopy.md:16-17) | Integrator | images built |
| Per-step seams' landing gate | Callgrind with `InstrumentsOff`, `PRICE_BY_CRATE=1`, `CRATE ryo_store` | `store.tables.prepare` (per step), and every other point of the locked spec (spec.md section 9): each +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff | Integrator | with G1 |
| Expected improvement: variant C's reads behind the store | G1 | -0.068% fastapi, -0.294% dagster instructions against build 139 (gate-outcome.md:605); fastapi fails its noise check; paired S1 remains open | Integrator | with G1 |
| Expected improvement: no column copies | the dagster CPU cell and G3 | 119,471 `owned_column_into` calls and 2,007,200 copied cells on dagster go (gate-outcome.md:606); not timed; dagster CPU b139 18.167 CPU-s NF 0.75% | Integrator, gate | with G1, G3 |
| Bar-cell rule | every cell | no cell worse than build 139 beyond that cell's measured noise floor, build 139 re-measured in the same window, medians of three passes, NF from nf139; an expected improvement that does not show is OWED (gate-outcome.md "The rule") | gate | quiet window |

## 3. Steps

1. CREATE THE CRATE
   Cargo.toml:
      [package] name = "idiomatic-sh-ryo-store"; [lib] name = "ryo_store"; [lints] workspace = true
      [dependencies] exactly: idiomatic-sh-ryo-table, idiomatic-sh-ryo-measure, rustc-hash
      [dev-dependencies] idiomatic-sh-ryo-table with features ["fixtures"]; idiomatic-sh-ryo-measure with features
         ["fixtures"] (`RecordingInstruments`); dhat (the allocation tests' global allocator, build 139's counter,
         ledger L2); divan
      [features] none (the `crossings` feature is gone: the crossing test counts through `RecordingInstruments` over the
         store's own points)
      [[bench]] name = "performance", harness = false
      No other Ryo crate (no symbols, scheduler, tree, relations).
   The src tree (sheet 5t; every file named by its primitive; each within 400 lines):

   ```text
   idiomatic-sh-ryo-store/
   ├── Cargo.toml   # the manifest
   ├── benches/   # benchmarks only; never built into the product
   │   ├── performance.rs   # the bench main (divan)
   │   └── performance/   # the bench workloads
   │       └── store/   # the `store` concept
   │           └── bench.rs   # read_keep_and_finish: two workers fill, read, release and pack
   ├── tests/   # integration tests, each its own binary
   │   ├── allocations.rs   # allocations do not grow with rows or the graph; alone in its process
   │   ├── crossings.rs   # crossings counted through RecordingInstruments equal the fixture's
   │   ├── translation.rs   # a filled column is translated at most once
   │   ├── points.rs   # store_enters_every_point
   │   └── pool.rs   # columns taken and given through the injected pool
   └── src/   # the crate's code, laid out by concept
       ├── lib.rs   # pub mod domain; #[cfg(test)] mod cases; the flat pub use of the sixteen root exports in moves.tsv
       ├── cases.rs   # the case-table harness, #[cfg(test)]
       ├── domain.rs   # pub mod tables; pub mod column_pool;
       └── domain/   # the domain concepts
           ├── tables.rs   # mod lines; no interface.rs: the interface is ryo_table::Tables
           ├── tables/   # the `tables` concept
           │   ├── types.rs   # StorePoint and its From<StorePoint> for PointName
           │   ├── service.rs   # impl ryo_table::Tables for Store; StoreFactory for Stores; TableRead, ColumnRead, TableWrite, TableFill
           │   ├── service_test.rs   # the packed block rows
           │   ├── value_test.rs   # private lazy-cache behavior cases
           │   ├── constants.rs   # POOL_CELLS, CLASSES, KEEP, NULL as typed counts
           │   ├── fixtures.rs   # module file: `mod` lines
           │   ├── fixtures/   # test fakes and the contract cases
           │   │   └── contract.rs   # the store's port contract check(stores), #[cfg(test)]
           │   ├── stores.rs   # module file: `mod` lines
           │   ├── stores/   # the `stores` concept
           │   │   ├── value.rs   # Stores (StoreFactory)
           │   │   └── value_test.rs   # the share per active worker
           │   ├── store.rs   # module file: `mod` lines
           │   ├── store/   # the `store` concept
           │   │   ├── value.rs   # Store (the share, not Send)
           │   │   └── value_test.rs   # main's memory adapter rows
           │   ├── prepared_shape.rs   # module file: `mod` lines
           │   ├── prepared_shape/   # the `prepared_shape` concept
           │   │   └── value.rs   # PreparedShape (+ the fill's spare)
           │   ├── worker_table.rs   # module file: `mod` lines
           │   ├── worker_table/   # the `worker_table` concept
           │   │   └── value.rs   # WorkerTable
           │   ├── worker_room.rs   # module file: `mod` lines
           │   ├── worker_room/   # the `worker_room` concept
           │   │   └── value.rs   # WorkerRoom (private): the store's IndexSpare, kept indexes, piece blocks
           │   ├── kept_indexes.rs   # module file: `mod` lines
           │   ├── kept_indexes/   # the `kept_indexes` concept
           │   │   ├── value.rs   # KeptIndexes (private): one ryo_table::ColumnIndex per column
           │   │   └── value_test.rs   # an index built once per column
           │   ├── worker_reader.rs   # module file: `mod` lines
           │   ├── worker_reader/   # the `worker_reader` concept
           │   │   ├── value.rs   # WorkerReader (Copy)
           │   │   └── value_test.rs   # Copy readers; filled and computed tables answer alike
           │   ├── worker_column.rs   # module file: `mod` lines
           │   ├── worker_column/   # the `worker_column` concept
           │   │   └── value.rs   # WorkerColumn (Copy)
           │   ├── worker_writer.rs   # module file: `mod` lines
           │   ├── worker_filler.rs   # module file: `mod` lines
           │   ├── worker_filler/   # the `worker_filler` concept
           │   │   └── value.rs   # WorkerFiller (a language's fill over the shape's spare)
           │   ├── worker_writer/   # the `worker_writer` concept
           │   │   ├── value.rs   # WorkerWriter
           │   │   └── value_test.rs   # a reset reclaims a local population
           │   ├── packed_words.rs   # module file: `mod` lines
           │   ├── packed_words/   # the `packed_words` concept
           │   │   ├── value.rs   # Words (private)
           │   │   └── value_test.rs   # every packed form reads back
           │   ├── packed_table.rs   # module file: `mod` lines
           │   ├── packed_table/   # the `packed_table` concept
           │   │   └── value.rs   # PackedTable
           │   ├── piece_block.rs   # module file: `mod` lines
           │   ├── piece_block/   # the `piece_block` concept
           │   │   └── value.rs   # PieceBlock (private): a packed block on this store, its postings, find
           │   ├── worker_pieces.rs   # module file: `mod` lines
           │   ├── worker_pieces/   # the `worker_pieces` concept
           │   │   └── value.rs   # WorkerPieces: the pieces `pieces` hands out
           │   ├── population.rs   # module file: `mod` lines
           │   ├── population/   # the `population` concept
           │   │   └── value.rs   # Population (private)
           │   ├── carried_block.rs   # module file: `mod` lines
           │   ├── carried_block/   # the `carried_block` concept
           │   │   ├── value.rs   # CarriedBlock (private)
           │   │   └── value_test.rs   # renumber; a declaration told by its content
           │   ├── answer_rows.rs   # module file: `mod` lines
           │   └── answer_rows/   # the `answer_rows` concept
           │       ├── value.rs   # AnswerRows
           │       └── value_test.rs   # answer rows read back cells and places
           ├── column_pool.rs   # module file: `mod` lines
           └── column_pool/   # the `column_pool` concept
               ├── interface.rs   # ColumnPool (Share, share, list, take, give)
               ├── types.rs   # PoolColumns
               ├── service.rs   # ColumnPoolService
               └── service_test.rs   # main's room and pool rows over give; a retained table takes no pooled column
   ```

   `tables/` has no `interface.rs`: its interface is `ryo_table::Tables`.

2. MOVE THE CODE (moves.tsv, 73 rows)
   Counts by kind: 54 rewritten + 16 left-behind + 1 path-only + 1 restored-main + 1 signature = 73.
   Revisions: F = 2a207464c:crates/ryo/crates/executor/src/finish (build 139), M = f4ae3bd802 (main). Destinations under
   src/ unless shown; "new" rows (source `-`) are files this crate creates.

   | Destination | Source -> kind | What changes |
   |---|---|---|
   | Cargo.toml, lib.rs, cases.rs, domain.rs, domain/tables.rs | 5 new (cases.rs path-only, copied per crate) | item 1's manifest; module files; the flat `pub use` of the sixteen root exports in moves.tsv |
   | domain/tables/service.rs, service_test.rs, value_test.rs, types.rs | F.rs:217-251, 258-272, 279-291 rewritten; F.rs:3720-3756 rewritten; three new | Store implements Tables. Probe distinct by borrowed slice before owning an InlineKey; each_key emits sorted unique words. The full table and factory suites run in tests/allocations.rs. |
   | domain/tables/constants.rs | F.rs:138, 161-163, 186 signature | POOL_CELLS (1 << 22, 32 MB), CLASSES (20), NULL (`u64::MAX`), KEEP as typed counts (ROW_CELLS is operators', IX_CELLS domain/table's) |
   | domain/column_pool.rs, interface.rs, types.rs, service.rs, service_test.rs | 3 new; F.rs:155-160, 165-168, 192-215 rewritten; F/recycle.rs:1-21, 76-133 rewritten; M kept_room/service_test.rs, kept_pool/value_test.rs rewritten | `ColumnPool { type Share; share; list(Count) -> PoolColumns; take(RowCount, Count, &mut PoolColumns); give(PoolColumns) }` (no default bodies; decision 11); `ColumnPoolService`: `POOL`, `POOL_LIMIT` and `PoolBudget` (as `PoolShare`), `COLS` behind the contract, one borrow per table; `RCS` (`rc`, `recycle`) private beside it; unchanged policy; main's room and pool rows restated over `give` (main's `KeptRoom`, `Poolable`, `KeptPool` not carried, decision 3) |
   | domain/tables/stores.rs, stores/value.rs | one new; F.rs:172-184 rewritten; M execution_runtime/src/outbound/facts/interface.rs:12-33 rewritten | `Stores<P, I>` (Send + Sync, Clone shares one run budget and its pools): `new(P, I)` and `impl StoreFactory`: `worker` calls `P::share` and the store keeps the guard (main's `FactsPort::worker` shape without Box) |
   | domain/tables/store/value.rs, value_test.rs | F.rs:172-184 rewritten; M facts/interface.rs:34-73 rewritten; M facts/adapters/memory/adapter_test.rs rewritten | `Store<P: ColumnPool, I>` (not Send): holds `P::Share`, whose drop restores the share (no `Drop` of its own; decision 12); main's `FactsWorker` mapped onto `Tables`; the memory adapter's 3 rows |
   | domain/tables/prepared_shape/value.rs | F.rs:142-144 rewritten; X/reader_run/packet.rs:157, 226-240 rewritten | a clone of the step's `Shape` (shared behind one `Arc`, a reference count; no column name or kind copied); the fill's spare columns, outside the size-class pool; the shape check of packet.rs:234-240 is `filled`'s refusal |
   | domain/tables/worker_table/value.rs | F.rs:148-153, 239-257, 288-291 rewritten | `WorkerTable<P: ColumnPool, I>`: every field private behind one shared handle (Clone shares, never copies; not Send); `Drop` of the last handle gives the columns back through `P::give` (a filled table's to its spare); `copy` goes |
   | domain/tables/kept_indexes/value.rs, value_test.rs; worker_room/value.rs | F.rs:3958-3989 rewritten; F/population.rs:171-197 rewritten; one new | one `ryo_table::ColumnIndex` per column of a table, built on the first `rows_of`, `matching` or `find`, kept in the table; a lent column's keys read in one pass into `IndexSpare::keys()` then `from_keys` (L71); the store's `WorkerRoom` holds the `IndexSpare`, the kept index allocations and each packed table's piece block (L36) |
   | domain/tables/worker_reader/value.rs, value_test.rs; worker_column/value.rs | F/fact_view.rs:1-175, 21-81, 133-149, 176-214 rewritten | one Copy reader (one pointer), the Copy cursor matched once per column, the lent column's one-pass translation through the word cache (M13), a filled Symbol cell read through `WordMap::run_word` (base or own word, else reserved, else absent; the map handed at `filled`), a filled Node cell without its file half; `rows_of` borrows a key's rows, `find` stops at the first hit (L5); build 139's reserved-cells test as it is |
   | domain/tables/worker_writer/value.rs, value_test.rs; worker_filler.rs, worker_filler/value.rs | language/src/domain/facts/types.rs:265-277 rewritten; four new | Acquire list metadata at write. Reserve only the copied prefix on its first write, in one batch. Append uses source.width() even for empty inputs. A computed tail Vec is adopted directly; an explicit take acquires its own column. Drop returns acquired buffers. Execute opens write_filled and lends WorkerFiller and the file dictionary. After return it snapshots only a nonempty symbol slot, refreshing a changed base and interning the new own suffix. Clear own-prefix state per file. Each slot retains its snapshot. Tables::filled checks width before lengths and adopts the columns. |
   | domain/tables/answer_rows/value.rs, value_test.rs | F/answer.rs:101-105 rewritten; one new; answer.rs:1-58, 268-340 are application/execute's (its moves.tsv) | AnswerWrite::answer adopts the finished Box<[CellWord]> and stores AnswerLocation separately. Execute types directly into that box's Vec; lint decodes through execute's AnswerWords. |
   | domain/tables/packed_words/value.rs | F/population.rs:36-49, 103-151 rewritten | `enum Words` (Constant, Sequence, Byte, Short, Int, Full) and `Words::pack`/`at`/`append`; the stored form stays behind (decision 17) |
   | domain/tables/packed_table/value.rs | F/population.rs:166-170, 205-238, 285 rewritten; X/check_session/frontier.rs:324-406 rewritten | Pack keeps every ordinal. Only an explicit false mask entry replaces its payload by constant NULL. The mapper borrows source paths, symbols, reserved and absent IDs and interns paths/spellings in transfer encounter order. Preserve NULL; refuse UnboundFile, UnboundNode, UnboundWord or MissingPublicNull before join. Join renumbers each distinct block once. PackedTable and AnswerRows allocate index storage only on their first keyed probe. Worker postings stay with the receiving store's block across populations. |
   | domain/tables/piece_block/value.rs; worker_pieces/value.rs | F/population.rs:152-165, 287-370 rewritten; one new | `PieceBlock`: a packed table on one worker store, its postings made on the first probe and kept for the store's life, shared by every population on the store (L36), `find` as `ColumnBlock::find`; `WorkerPieces`, the readers `pieces` hands out |
   | domain/tables/population/value.rs | F/population.rs:374-571 rewritten | Check every provider, including empty pieces, against the first. ProviderShapesDiffer carries existing and incoming shapes. Accumulate nonempty rows by checked usize addition (TooManyRows on overflow). After assembly compare the established shape to the prepared step (ShapesDiffer); no providers yield the prepared empty shape. same_rows compares original schema presence/content, row count and ordered nonempty pieces by length and home, then shared column identity before cell values. cells saturates rows times max(width,1), including all-routable and zero-width populations. Piece routing, full reads and postings follow decision 14. |
   | domain/tables/carried_block/value.rs, value_test.rs | F/population.rs:628-671 rewritten; :674-710 rewritten | Intern shapes by content on transfer and receipt. Remap File, Node origin and Symbol cells once. Empty home becomes zero without indexing files. |
   | domain/tables/fixtures.rs, fixtures/contract.rs | one new; M facts/fixtures/contract.rs:25-116, 276-336 rewritten | the store's port contract `check(stores)`, main's cases restated over `Tables` and `PackedTable` |
   | tests/allocations.rs, crossings.rs, translation.rs | M operators/tests/allocation.rs rewritten; two new | alone in its process with `dhat` (L2); the crossing test counts through `RecordingInstruments` over the store's points (no feature); a lent column is translated at most once |
   | benches/performance.rs, performance/store/bench.rs | one new; M execution_runtime/benches/performance/facts/bench.rs restored-main | `read_keep_and_finish`: two workers fill, read, release and pack through `Stores`/`Store` |

   LEFT BEHIND (16 rows; answer.rs:1-58, 268-340 are application/execute's rows):

   | Source | Goes to |
   |---|---|
   | F/recycle.rs:22-75 | row lists: domain/operators' `FileBuffers` |
   | M operators kept_room/types.rs, service.rs, kept_pool/value.rs, constants.rs, kept_room.rs, kept_pool.rs | not carried: build 139's size-class pool replaced them (decision 3) |
   | F/population.rs:50-102, 199-203, 239-284 | the stored block form, with its only maker stored_block.rs (decision 17) |
   | F/file_version.rs:1-70, 94-125 | domain/tree (`FileTree`; lines 71-93 are its rows), execute |
   | language/src/domain/node_table/** | domain/tree (decision 1) |
   | core/src/outbound/memory/** | `MemoryPort` is inbound/lint's (decision 2) |
   | M facts adapters (memory, spill), their module files, the facts words, the fake and project-phase fixtures | no spill adapter (decision 3); row-shaped words replaced by the store's tables |

   Also left (named in the sheet): F.rs:100-141 (`Ty`, `V`, `NULL`: relations' and the kinds table's), 3787-3927
   (`Index`, `key_of`: domain/table, L34), 3928-3957 (`index_of`, `table_index`: operators); population.rs:371-373
   (project); packet.rs rest (execute).

3. MATCH THE INTERFACE (api.txt, 139 lines)
   The built crate's generated listing must equal it.

   | Group | Lines | Items |
   |---|---|---|
   | USE CASES | 30 | no use case; `StorePoint` (22 variants), its `From<StorePoint> for PointName`, its derives and re-export (N50's point type) |
   | PORTS | 100 | the `ryo_table` contract it implements: `Stores<P, I>` (`StoreFactory`, `worker`, `Clone`), `Store<P: ColumnPool, I>` (`Tables`: `prepare`, `write`, `write_retained`, `write_filled`, `filled`, `read`, `distinct`, `release`, `pack`, `renumber`, `population`, `write_answers`, `pieces`, `reach`), `PreparedShape`, `PackedTable`, `AnswerRows`, `AnswerRowsWriter`, `WorkerPieces` (`Iterator`), `WorkerTable` (`Clone`, `Drop`), `WorkerReader` (`cell`, `column`, `find`, `kind`, `matching`, `rows`, `rows_of`), `WorkerColumn` (`at`), `WorkerWriter<P: ColumnPool, I>` (`append`, `column`, `finish`, `gather`, `row`; `TableFill::{take, column}`; `Drop`), `WorkerFiller` (`TableFill::{take, column}`); the `ColumnPool` contract (`Share`, `share`, `list`, `take`, `give`) and `PoolColumns`; `Debug` on every public struct |
   | FACTORIES (not a contract) | 9 | `ColumnPoolService` with `new`, its `ColumnPool` impl (`Share = PoolShare`), `PoolShare` and its `Drop`, the re-export; `Stores::new(P, I)`, called by the two edges only |

   Every field private (but `PoolColumns`'); no Option; no dyn; `Store`, `WorkerTable`, `WorkerReader`, `WorkerWriter`,
      `WorkerFiller`, `PreparedShape` not Send; `Stores` Send + Sync + Clone; `PackedTable`, `AnswerRows` Send + Sync.
   Must NOT be public (NO LONGER PUBLIC): the earlier `Stores::new()` and `Stores::new(I)` and the non-generic `Stores`,
   `Store`, `WorkerTable`, `WorkerReader`, `WorkerWriter`; the three-argument `write_filled`; `Drop` for `Store`; the
   per-column `ColumnPool::take`; `Store::lend` (M4); `WorkerReader::column_into` (M6 removed);
      main's
   `FactsPort`, `FactsWorker`, `FactsFinish` and their words; build 139's `finish::Table`, the pool functions,
      `PoolBudget`,
   `Index`, `recycle`, `fact_view`, `Packet.spare`, `FileVersion`, `population::Words` and `FilledColumns`.
      Crate-private:
   `KeptIndexes`, `WorkerRoom`, `PieceBlock`, `Words`, `Population`, `CarriedBlock`.

4. WIRE ITS DEPENDENCIES
   a) Constructors

   | Constructor / factory | What it is handed | Who calls it |
   |---|---|---|
   | `Stores::<P, I>::new(P, I)` | the column pool (`P: ColumnPool`, `ColumnPoolService` the one implementation the edges pass), the adapter `I: ryo_measure::Instruments` | the two edges (sdk, cli), once; `Stores` is then the `StoreFactory` handed to execute's, cross_file's and operators' `new` |
   | `ColumnPoolService::new()` | nothing (zero-sized; its state thread-local as build 139) | the two edges |
   | `StoreFactory::worker(WorkerShare) -> Store` | the job's share (`ryo_table::WorkerShare`: the workers active in a file-scan job; cross-file jobs and the coordinator pass `WorkerShare(Count::from(1))`) | execute's `ScanWorkers::open`, cross_file's jobs |

   Generic over `P` and `I`; no `dyn` anywhere.
   b) Never built or reached for here: a scheduler (the share comes in as `WorkerShare`), a memory reading (`MemoryPort`
      is
   lint's), a spill adapter, a clock, the symbols dictionary and the run's paths (the word map comes in with `filled`,
   the hand-over's numbers with `pack`'s `CarryNumbers`), a global beyond build 139's thread-locals (spec.md section 9
   lists them: `POOL`, `POOL_LIMIT`, `COLS` in `ColumnPoolService`; `RCS` beside it; the index buffers are
   `ryo_table::IndexSpare` in the store's `WorkerRoom`, not thread-locals), an `Instruments` adapter or a real tool.
   No method hands out a column vector, a slice of words or an Rc, but the pool contract's `PoolColumns` and the
   fill's spare.
   c) No config flags. No cargo feature at all; no environment read; no mode or boolean argument that picks an
      algorithm; no
   `cfg` switch outside `#[cfg(test)]`.

   | Build 139 flag in this code | Replaced by |
   |---|---|
   | the `crossings` test feature (`idiomatic-sh-ryo-table/fixtures`) | gone: tests/crossings.rs counts through `RecordingInstruments` over the store's own points |
   | build 139's keep switch (row 9) | gone: the memory budget enters only at `StoreFactory::worker(WorkerShare)` |
   | M6 `column_into` (the copying antijoin read) | removed: the keyed antijoin uses each_key |

   Two methods for two table lifetimes, never a flag: `write` and `write_retained` (M47, build 139's `Table::retained`
      at its
   seven sites). Swappable parts taken instead: the column pool (`ColumnPool`), and the whole store as the
      `StoreFactory`.
   Default compositions pass `InstrumentsOff`.

5. WRITE THE TESTS (tests.tsv, 36 rows)
   Counts: 17 restated, 19 new = 36.
   What they cover: ryo_table's contract cases over `Stores` (the table work order's last row) and its store_factory
      cases;
   the store's port contract (6 of main's facts cases restated, the packed forms new); the share and the Send bounds;
      the
   pool rows (main's 4 room and 7 pool rows, the injected-pool test); renumber, the answer rows, the column index and
   `write_retained`; the three NOCOPY binaries (allocations, crossings, translation), each alone in its process; the
   restored bench; the points test. Each test by name, grouped by file and what it proves:
   `src/domain/tables/service_test.rs` (new, 1): a population hands its pieces to be read in hand
      `a_population_hands_its_pieces_in_hand`
   `tests/allocations.rs` runs table_contract_cases_over_stores under its single profiler.
   `src/domain/tables/fixtures/contract.rs` (restated, 6): a filled table reads back what was written
      `appended_rows_are_read_back`, `the_next_file_replaces_the_rows_of_the_one_before`,
      `releasing_before_appending_keeps_nothing`, `words_wait_in_a_bucket_until_the_finish`,
      `a_worker_finished_on_its_own_holds_what_it_kept`, `packed_words_come_back_as_the_words_kept`
   `src/domain/tables/packed_words/value_test.rs` (new, 1): Constant, Sequence, Byte, Short, Int and Full each read
      back...
      `every_packed_form_reads_back_the_word_written`
   `src/domain/tables/stores/value_test.rs` checks a nested smaller budget on prewarmed stock and its restoration.
      `a_store_takes_its_share_of_the_pool`
   `src/domain/tables/stores/value.rs` (new, 1): compile_fail doctests: Store, WorkerTable, WorkerReader, WorkerWriter
      are...
      `stores_is_send_and_sync_and_worker_values_are_not_send`
   `src/domain/tables/worker_table/value.rs` (new, 1): compile_fail doctest on a private field of WorkerTable
      `the_layout_cannot_be_reached`
   `src/domain/tables/worker_reader/value_test.rs` (new, 1): const `fn copy<T: Copy>()` instantiated at WorkerReader<'_>
      an...
      `a_reader_and_a_column_are_copy`
   `src/domain/tables/worker_reader/value_test.rs` (restated, 2): a filled WorkerTable and a computed one answer the same
      c...
      `file_columns_match_owned_cells_in_the_executor_namespace`, `reserved_cells_are_not_file_dictionary_offsets`
   `src/domain/column_pool/service_test.rs` (restated, 1): rows a_buffer_within_the_cap_keeps_its_room_emptied,
      a_list_past_t...
      `succeeds`
   `src/domain/column_pool/service_test.rs` (restated, 2): rows a_dropped_table_is_kept_emptied_for_the_next_node,
      a_table_...
      `keeps_tables`, `keeps_indexes`
   `src/domain/tables/store/value_test.rs` (restated, 1): rows a_worker_that_wrote_nothing_has_no_rows_to_read,
      release_bou...
      `succeeds`
   `src/domain/tables/carried_block/value_test.rs` (restated, 1): on the shared `Shape`: shapes that differ in content
      stay two whatever room they took...
      `a_declaration_is_told_by_its_content_not_by_the_room_it_was_in`
   `src/domain/tables/carried_block/value_test.rs` (new, 1): `Tables::renumber` (build 139's `CarriedBlock::receive`,
      M4):...
      `renumber_maps_file_and_symbol_cells_and_keeps_the_rest`
   `src/domain/tables/answer_rows/value_test.rs` (new, 1): `Tables::write_answers` (build 139's `Reported.rows`, M1): each
      kept row's cells read back unchanged...
      `answer_rows_read_back_the_located_cells_and_places`
   `src/domain/tables/kept_indexes/value_test.rs` (new, 1): two keyed reads on one column of one table build its
      index...
      `an_index_is_built_once_per_column_and_kept`
   `src/domain/column_pool/service_test.rs` (new, 1): `Tables::write_retained` (build 139's `Table::retained`, M47): its
      co...
      `a_retained_table_takes_no_pooled_column`
   `src/domain/tables/worker_writer/value_test.rs` (new, 1): a refused fill frees its columns; the spare keeps the last
      `reset_reclaims_a_local_population_even_if_the_visit_failed_before_index`
   `tests/allocations.rs` (new, 2): allocations do not grow with rows or the graph; the table's NOCOPY cases over `Stores`
      `allocations_do_not_grow_with_rows_or_the_graph`, `store_runs_the_nocopy_contract_cases`
   `tests/crossings.rs` (new, 1): the same scripted sequence as table 6e `crossings_count_each_call_once`, on `Store`
      built...
      `crossings_on_the_real_store_match_the_fixture`
   `tests/translation.rs` (new, 1): column then at on every row of a lent column, twice: the translation runs at most
      once...
      `a_lent_column_is_translated_once_inside_the_store`
   `benches/performance/store/bench.rs` (restated, 1): two workers fill, read, release and pack through Stores/Store
      `read_keep_and_finish`
   `tests/allocations.rs` (restated, 1): against the store's `Population` (mechanisms.md M5): one read of a packed block
      ha...
      `the_facts_finish_reads_a_stored_population_without_copying_its_words`
   `src/domain/tables/service_test.rs` (restated, 2): against the store's packed blocks (`Tables::pack` and `Packed`
      reads,...
      `succeeds; refuses (6 case rows)`, `succeeds (4 case rows)`
   The same test calls each_worker_store_runs_the_table_cases with its dhat count closure.
   `tests/points.rs` (new, 1): the crate's services over `RecordingInstruments`(`RecordingInstruments::new()`) run the
      cra...
      `store_enters_every_point`
   `tests/pool.rs` (new, 1): `Stores::new(CountingPool, InstrumentsOff::new())` over a test `ColumnPool` that counts: a
      wri...
      `stores_take_and_give_columns_through_the_injected_pool`

6. PROFILE
   TAKES INSTRUMENTS: `Stores::new` (with the injected pool `P: ColumnPool`)   each `I:
      ryo_measure::instruments::interface::Instruments` (generic, never dyn); the edge hands a clone of its adapter
      (`ryo_measure::InstrumentsOff` in the product and gate images)
   POINTS: `store.factory.worker` (`FactoryWorker`); `store.tables.prepare` (`TablesPrepare`) (per step);
      `store.tables.write` (`TablesWrite`); `store.tables.write_retained` (`TablesWriteRetained`);
      `store.tables.write_filled` (`TablesWriteFilled`); `store.tables.distinct` (`TablesDistinct`);
      `store.tables.release` (`TablesRelease`); `store.tables.pack` (`TablesPack`); `store.tables.renumber`
      (`TablesRenumber`); `store.tables.population` (`TablesPopulation`); `store.tables.answers` (`TablesAnswers`);
      `store.reader.translate` (`ReaderTranslate`); `store.reader.index` (`ReaderIndex`); `store.population.postings`
      (`PopulationPostings`); `store.population.full` (`PopulationFull`); `store.writer.column` (`WriterColumn`);
      `store.writer.gather` (`WriterGather`); `store.writer.append` (`WriterAppend`); `store.writer.finish`
      (`WriterFinish`); `store.fill.take` (`FillTake`); `store.fill.column` (`FillColumn`); `store.pool.take`
      (`PoolTake`)
   OUTCOMES: none: `take` answers columns only; the refusals of `filled`, `pack` and `population` are counted at the
      caller's point that receives them
   NOT MEASURED AT A POINT: each place below is per cell, per row, per element or per token (or has no work of its own);
      measured out of process by crate
      `WordMap::run_word` (a filled Symbol cell's word): none: per-cell
      `Tables::read` (`WorkerReader`, a pointer copy): none: per-cell
      `WorkerReader::cell`: none: per-cell
      `WorkerColumn::at`: none: per-cell
      `WorkerReader::kind`, `WorkerReader::rows`: none: per-cell
      `WorkerReader::column` (the cursor, matched once per column): none: per-cell
      `WorkerReader::matching`, `rows_of`, `find` (`Index::get`, `ColumnBlock::find`): none: per-row
      `WorkerWriter::row` (`Table::push_row`): none: per-row
      `ColumnPoolService` (`ColumnPool::give`, `share`): none: per table given back or per store opened; enclosed by
         `store.tables.release` and `store.factory.worker`
   SWAPPABLE PARTS: swap the store as a whole (columnar, packed, another pool policy) -> injected: `Stores` is the
      `ryo_table::StoreFactory` the edge hands to execute, project and operators at `new`
      (spec.md section 9)
      the column pool -> injected through `Stores::new(P, I)`: `P: ColumnPool`
         (`ryo_store::domain::column_pool::interface::ColumnPool`, `share`/`list`/`take`/`give`), build 139's
         thread-local size-class pool `ColumnPoolService` the one implementation the edges pass; levers L34, L35
         become a second `ColumnPool`, not a second store
   OWNS: none
   BENCH: benches/performance.rs (divan, harness = false) through the crate's public `new` with `InstrumentsOff::new()`
      and its `fixtures`: main's `facts` restored over `Stores` (`read_keep_and_finish`), plus `tables/*`,
      `store_factory/worker`, each at N and 4N printing ns-per-element, ns-per-element-4n, growth-percent
   LANDING GATE: `store.tables.prepare` (per step): +0.2% instructions or less against build 139 on fastapi and dagster,
      with InstrumentsOff (`PRICE_BY_CRATE=1`, `CRATE ryo_store`)
      and the same bar, as the locked spec gives it (spec.md section 9), for `store.factory.worker`
         (per job per worker), `store.tables.write`, `write_retained`, `write_filled`, `release` (per table),
         `store.tables.distinct` (per set), `store.tables.pack` (per file per crossing), `store.tables.renumber` (per
         carried block), `store.tables.population` (per cross-file run), `store.tables.answers` (per rule per file),
         `store.reader.translate`, `store.reader.index`, `store.population.postings`, `store.population.full` (once per
         column or population), `store.writer.*` (per set, per table), `store.fill.take`, `store.fill.column` (per
         filled column), `store.pool.take` (once per batch of columns taken)
   MAY IMPORT: table, measure (idiomatic-sh-ryo-measure); dev: table and measure with features ["fixtures"]
      (RecordingInstruments), dhat (allocation counts)
   DONE WHEN: I11, I12, I13

7. HOLD THE PERFORMANCE
   Rows 18, 22, 25, 37, 54, and the store's part of 9, 23, 32, 39 (perf-gains.tsv; sheet.md section 7).

   | Perf gain it carries (perf row, what it is) | Where it lives in this crate | What in the interface it depends on |
   |---|---|---|
   | 9 keep switch and retention eviction removed (19.00 -> 16.61 s; 1,747.6 -> 1,478.5 MiB) | the memory budget enters only at the worker's store | `StoreFactory::worker(WorkerShare)` on `Stores` |
   | 18 packed answer rows (peak 1,845.1 -> 1,510.0 MiB; retained 329,091,157 -> 58,324,039 bytes on dagster) | packed_words, packed_table (`pack`, M3), carried_block (`renumber`, M4), answer_rows (`write_answers`, M1) | `Tables::{pack, renumber, write_answers}`, `AnswerWrite::answer`, `PackedTable`, `AnswerRows` |
   | 22 one index per column per table (set-ups 557,238 -> 24,973; -5.645 CPU-s) | kept_indexes: a `ryo_table::ColumnIndex` built on the first keyed read, kept in the table's shared inner (a Copy reader holds none), its buffers in the store's `IndexSpare` | `WorkerReader::{rows_of, matching, find}` |
   | 23 shared project populations (132.153 -> 120.127 CPU-s; 9,487.7 -> 1,874.2 MiB) | population: packed pieces read as one table in place, a piece shared, never copied (M5); piece_block: a block's postings made once per store (L36) | `Tables::population(&PreparedShape, &[&PackedTable])`, `TableRead::find` |
   | 25 filled columns read in place (django start-up 166.1 -> 77.6 ms; fastapi 0.97 -> 0.86 CPU-s) | the language fills the store's `WorkerFiller`; `filled` gives a table read with no copy; each column taken from the spare | `TableFill::{take, column}`, `Tables::filled` |
   | 32 row-id lists borrow the index (cold-list django 2.144 -> 0.961 s) | kept_indexes: `rows_of` borrows the key's rows from the kept index, as build 139's `Index::get` (L5) | `TableRead::rows_of` on `WorkerReader` |
   | 37 size-class pool, 32 MB, 1/16 cap (jemalloc -14 to -17%; second-half allocations -67 to -73%) | column_pool (`ColumnPoolService`); `release` and drop return to the worker's pools, one borrow per table; tables not Send | `ColumnPool::{list, take, give}`, `Stores::new(P, I)`, `Tables::release` |
   | 54 share per active worker (ten workers, peak down 7 to 10%) | store/value: the share set on the job's thread by `ColumnPool::share`, restored when the store drops its guard | `StoreFactory::worker(WorkerShare)` |
   | 39 text cells to symbol ids through a word cache (django 16.29 -> 13.93 CPU-s; `native_get` 229.2 M -> 12.5 M calls) | worker_reader: the filled column's one-pass translation through the word cache, cached in the filled table's inner (M13) | `Tables::filled(WorkerFiller, &WordMap)`, `WordMap::run_word`, `WorkerColumn::at` |

   Upgrades §4 and §6 keep constants on their worker and use the unchanged index builder. Price fastapi at six
   shards (412 bindings) and at one worker (index calls and Ir, target about 391 M Ir).

   Mechanisms you must not change (mechanisms.md): M1 `AnswerRows` written once per kept row by `write_answers`
   (rows as execute typed them); M2 the answer words are execute's `AnswerWords`, carried beside the rows in each
   `RuleAnswer::Rows`; M3 `pack` is `World::carry`'s per-column loop, handed the file, the read columns and
   `CarryNumbers`; M4 `lend` goes, `renumber` is `CarriedBlock::receive`; M5 `Population` read in place, its pieces
   in hand (`pieces`, `reach`, `find`), a block's postings kept per store (L36); M6 removed (no
   `column_into`, the keyed antijoin uses each_key); M13 the lent-column translation through the word cache stays; and
   `write_retained` is build 139's `Table::retained` (M47), called at its seven sites. The pool's policy (POOL_CELLS,
   CLASSES, the 1/16 cap, thread-local pools) is unchanged.
   How each perf criterion of the Success table is measured:

   | Criterion | Command and workload | Who |
   |---|---|---|
   | findings on the five | the `price-line-run.py` line of section 5 | Integrator |
   | G1 | the `PRICE_BY_CRATE=1` loop of section 5 over the five | Integrator |
   | G3 | the `price-malloc-calls.py` loop of section 5 | Integrator |
   | G2 peak cells | the `window-nine.sh ... cold` and `window-table.py` line of section 5 | Integrator |
   | G4, G5 | the `nm` loop of section 5 | Integrator |
   | row 18 | execute's `benchmark-collector profile image:vec dagster --observers heap` line | Integrator |
   | landing-gate lines | the G1 traces with `InstrumentsOff`, fastapi and dagster | Integrator |
   | NOCOPY | `cargo test -p idiomatic-sh-ryo-store --test allocations --test crossings --test translation`, each alone in its process | Integrator |

   The benchmarks that prove it:

   | Benchmark | What it proves for this crate | Command | Pass | Builder or Integrator |
   |---|---|---|---|---|
   | benches/performance.rs (divan): `facts` (`read_keep_and_finish`), `tables/*`, `store_factory/worker` | the store alone is no slower and grows no worse than linearly; held by the `performance/store` Asymptote lock | `cargo bench -p idiomatic-sh-ryo-store --bench performance --no-run` (builds), then `-- --sample-count 3` | exits 0; the run prints ns-per-element, ns-per-element-4n, growth-percent | Builder compiles it; Integrator runs it |
   | the crate's profile | every per-crate measure reports `ryo_store` | `benchmark-collector profile crate:ryo_store --by-crate --observers all --out /tmp/ryo_store-profile` then `profiling.py outputs` | no `MISSING` line | Integrator |
   | allocation, crossing, translation tests | no per-cell allocation; crossings equal the fixture's counts; a lent column translated at most once | `cargo test -p idiomatic-sh-ryo-store --test allocations --test crossings --test translation` | passes, each alone in its process | Integrator |
   | price lines by crate (Callgrind) | exclusive Ir of `ryo_store` and the total; allocator calls | the `PRICE_BY_CRATE=1` and `price-malloc-calls.py` loops of section 5 | within +0.2% and +0.5% | Integrator |
   | bar-table window (peak) | every peak cell, one and ten workers | the `window-nine.sh` line of section 5 | at or below b139's median x (1 + NF) | Integrator |
   | lint images `vec`, `vec_ts`, `vec_rust`, `tm` | everything here runs on every file; they reach it through the SDK only | built by the gate's images.sh | build unchanged | Integrator, gate |
   | python `fillers` provider bench | the fill into the store's writer (no Asymptote lock yet; the languages' work order registers it) | the languages' work order | as stated there | Integrator (languages) |
   | operators `kernels`, `graphs` | name no store: their inputs come through the table's reference store; the real layout is timed here and in the images | the operators' work order | as stated there | Integrator (operators) |
   | twelve-workload findings | the engine gives build 139's findings | `bash /workspaces/ryo-poc-evidence/next/build/ports/short-check.sh <rev>` | every step PASS | Integrator after the layer, gate |
   | Ruff, Oxlint, Clippy parity | every table read and written gives the same answers | `python3 $EVIDENCE/build/one-engine/scripts/three-scores.py gate<rev>` (benchmarks/brief.md DONE WHEN) | prints SCORES ruff 12770 of 13967, oxlint 2644 of 2687, clippy 1015 of 1015 | gate |

   The store prints no stderr key or tracing event the gate reads; the gate sees it only through G1's per-crate split.

8. TASTEMAKER

   | Entry | What it holds |
   |---|---|
   | `crate-store` (section 2) | the crate at crates/outbound/idiomatic-sh-ryo-store |
   | `nu-hex-store` (section 2) | nu-hex 0.4.0 with `concept-implements = [{ concept = "tables", crate = "ryo_table", interface = "Tables" }]` (tm-entries.md:182) |
   | `internal-package-allowlist` | allowed-packages = ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-measure"] |
   | `no-cell-copies` (section 6) | scoped to the crates that read tables through the contract; the store implements the contract, so its checks are about the store's callers |
   | `test-only-features` (section 6) | the measure fixtures stay out of release |
   | `service-takes-instruments`, `instruments-composed-at-edge`, `no-local-timing` (section 10b) | the measuring rules |

## 4. Checklist

| # | Check | How you verify it for this crate | Builder or Integrator |
|---|---|---|---|
| A1 | api.txt has exactly USE CASES, PORTS, FACTORIES, then NO LONGER PUBLIC | api.txt:48 USE CASES, :83 PORTS, :177 FACTORIES, :188 NO LONGER PUBLIC | Builder |
| A2 | each use case one trait named like its directory; nothing else public but reachable types | no use case of its own; USE CASES holds only `StorePoint` (N50's point type); PORTS is the table contract it implements | Builder |
| A3 | each port declared by the crate that uses it | declares no port but `ColumnPool`; implements `ryo_table`'s (api.txt header) | Builder |
| A4 | everything an implementer needs for a port is public | `python3 C/checks/stub-workspace.py C <out>` then `RUSTFLAGS=-Dwarnings cargo check --all-targets`: 0 errors, 0 warnings; the item compiles in your crate | Builder |
| A5 | everything else private, with a reason under NO LONGER PUBLIC | api.txt:188-: each private item with its reason | Builder |
| A6 | one factory per adapter; only edges call factories | one factory, `Stores::new`; only the two edges call it | Builder |
| A7 | built public API equals api.txt line for line | section 5 Builder checks: `cargo public-api ... -sss` through `checks/listing-diff.py ryo_store` prints nothing | Builder |
| B1 | no `Option` public anywhere | `python3 C/checks/check-plain.py C` prints nothing for outbound/store | Builder |
| B2 | no bare primitives in public signatures or fields | `python3 C/checks/check-plain.py C` prints nothing for outbound/store | Builder |
| B3 | one definition per concept; every type in exactly one listing | `python3 C/checks/check-types.py C` prints nothing for outbound/store | Builder |
| B4 | every enum lists its variants, every struct its fields | `python3 C/checks/stub-workspace.py C <out>` then `RUSTFLAGS=-Dwarnings cargo check --all-targets`: 0 errors, 0 warnings; the item compiles in your crate | Builder |
| B5 | no layout word in a signature | the slices are the table listing's trait signatures (api.txt header) | Builder |
| C1 | long-lived dependencies injected once, through `new` | `Stores::new(P, I)` once; `Stores` injected at scan's, cross_file's and operators' `new` | Builder |
| C2 | no use-case or port method takes or returns the worker's store | `python3 C/checks/check-di.py C` prints nothing for outbound/store | Builder |
| C3 | methods take only what they act on, plus lent dictionary and writers | each call takes the table, shape or packed block it acts on (api.txt PORTS) | Builder |
| C4 | injected types generic; more than three dependencies means one environment trait | `P` and `I` generic; two collaborators, no environment trait | Builder |
| C5 | `dyn` only where crossed once per call or file, never on a domain trait | no `dyn` anywhere | Builder |
| C6 | only edges name concrete implementations | only the two edges call `Stores::new` and `ColumnPoolService::new` | Builder |
| C7 | a fixture can implement each use case and port in a few lines; a test drives the crate through fakes | tests `table_contract_cases_over_stores`, `each_worker_store_runs_the_table_cases`, `stores_take_and_give_columns_through_the_injected_pool`, `store_enters_every_point` pass | Builder |
| D1 | the crate's spec matches its namespace | nu-hex 0.4.0 (outbound): tm-entries.md `nu-hex-store` | Builder |
| D2 | every destination path is a concept directory plus a primitive file name | `python3 C/checks/check-files.py C` prints nothing for outbound/store | Builder |
| D3 | each concept's behaviour one trait in interface.rs, implemented in service.rs | contract concept `tables/` (interface is `ryo_table::Tables`) and `column_pool/` (`ColumnPool` implemented in service.rs) | Builder |
| D4 | no file over the length rule; no catch-all names | every file under the 400-line rule (sheet 5t); section 5 Integrator checks `tm check` passes | Integrator |
| D5 | imports only what the directions allow; IMPORTS equals MAY IMPORT | `python3 C/checks/check-graph.py C` prints nothing for outbound/store | Builder |
| E1 | no open row in tm-entries.md section 5.15 for the crate | tm-entries.md section 5.15 V66, V87 FIXED; the entries present at tm-entries.md:181-183 | Builder |
| E2 | `crate-<name>` and its spec entry exist in tm-entries.md at the new path | tm-entries.md `crate-store`, `nu-hex-store`, the allowlist with `idiomatic-sh-ryo-measure` | Builder |
| E3 | any rule hard-coding an old path has its new version | no old-path entry (a new crate) | Builder |
| E4 | every new rule the crate relies on is drafted | `no-cell-copies` (excludes the store), `test-only-features`, the three profiling rules drafted in tm-entries.md | Builder |
| F1 | every live gain names an item on the listing that keeps it | each row of step 7 names the listing item that keeps it | Builder |
| F2 | hot data stays in the store: readers borrow, cursors Copy, no owned cell lists | readers and cursors Copy (test `a_reader_and_a_column_are_copy`); the store is where cells live | Builder |
| F3 | allocation and crossing tests listed where the crate touches hot data | tests.tsv rows tests/allocations.rs, crossings.rs, translation.rs exist and pass | Integrator |
| F4 | the work order names the gate cells, the bar-cell rule, G1 +0.2%, and every expected improvement | the Success table: gate cells, the bar-cell rule, G1 +0.2%, each improvement with its cell | Builder |
| G1 | every benchmark that reaches the crate still builds and measures the same thing | main's `facts` bench restored to the store (`benches/performance/store/bench.rs`); `--no-run` builds | Builder |
| G2 | stderr keys and tracing events the gate reads are still produced | the store prints nothing the gate reads (step 7) | Builder |
| H1 | "Owns" is one thing, without "and" | sheet.md section 1: "The run's tables in memory" | Builder |
| H2 | each perf lever could be changed inside this crate alone | levers L25, L31-L35 inside the store (L34, L35 a second `ColumnPool`); L39 not carried | Builder |
| I1 | no open choice; every DONE WHEN line starts with a command | `python3 C/checks/check-workorders.py C` prints nothing for outbound/store | Builder |
| I2 | moves.tsv covers every file of the concept, paths and ranges real | `python3 C/checks/coverage.py C` prints nothing for outbound/store | Builder |
| I3 | tests.tsv carries every old test or says why; contract tests for each port | tests.tsv 36 rows carried or restated with reasons; the table's contract cases over `Stores` | Builder |
| I4 | every DONE WHEN command runs as written, its result stated | run each section 5 line as written; each prints its stated result | Builder |
| I5 | the contracts still compile together | `python3 C/checks/stub-workspace.py C <out>` then `RUSTFLAGS=-Dwarnings cargo check --all-targets`: 0 errors, 0 warnings; the item compiles in your crate | Builder |
| J1 | every quoted signature matches the code at its revision | `python3 C/checks/check-quotes.py C` prints nothing for outbound/store | Builder |
| J2 | the ledger has no trait without a fate | `python3 C/checks/check-ledger.py C` prints nothing for outbound/store | Builder |
| J3 | the spec matches the listing | spec.md section 5 shows `Stores::new(P, I)`, `write_filled`, the named renumbering maps, `StorePoint` and the imports as api.txt does | Builder |
| K1 | the crate's nodes and edges in dataflow.dot match its listing | dataflow.dot: the store's adapters and its factory `Stores::new` | Builder |
| K2 | checks/dataflow.py passes | `python3 C/checks/dataflow.py C` prints nothing for outbound/store | Builder |
| K3 | the composition probe type-checks | `cargo check -p idiomatic-sh-ryo-probe` in the stub workspace, `-D warnings`: 0 errors 0 warnings | Integrator |
| L1 | no language concept outside languages/ | `python3 C/checks/leaks.py C` prints nothing for outbound/store | Builder |
| L2 | no linter or benchmark rule concept | `python3 C/checks/leaks.py C` prints nothing for outbound/store | Builder |
| L3 | every relation, kind and word is declared by a language | no relation, kind or word named (api.txt header); `python3 C/checks/leaks.py C` prints nothing | Builder |
| L4 | benchmark packs live only under tools/ and languages/*/benchmarks/ | `python3 C/checks/leaks.py C` prints nothing for outbound/store | Builder |
| M1 | a new family of semantic relations needs no contract change | a new relation family is a new table of the same contract | Builder |
| M2 | nothing assumes a relation is filled by the parser | it holds cells, not where they come from | Builder |
| M3 | repository-wide answers can reach the rules | `population` reads every file's packed pieces as one table | Builder |
| M4 | a whole-program phase before the per-file one could be added | pack, renumber, population serve any phase order | Builder |
| M5 | nothing semantic is folded or dropped | packed forms keep every word (test `every_packed_form_reads_back_the_word_written`) | Builder |
| N1 | wall time P1 | section 5 Integrator checks: `profiling.py outputs /tmp/ryo_store-profile --crate ryo_store` prints no MISSING line for it | Integrator |
| N2 | CPU time P2 | section 5 Integrator checks: `profiling.py outputs /tmp/ryo_store-profile --crate ryo_store` prints no MISSING line for it | Integrator |
| N3 | phase clocks P3 under build 139's names | n/a: produces no phase clock (P3 `n`) | - |
| N4 | start-up P4 | n/a: no start-up of its own (P4 `n`) | - |
| N5 | warm and one edit P5 | n/a: no warm or edit figure (P5 `n`) | - |
| N6 | CPU samples P6 | section 5 Integrator checks: `profiling.py outputs /tmp/ryo_store-profile --crate ryo_store` prints no MISSING line for it | Integrator |
| N7 | off-CPU P7 at every point | section 5 Integrator checks: `profiling.py outputs /tmp/ryo_store-profile --crate ryo_store` prints no MISSING line for it | Integrator |
| N8 | call time P8 at every point | section 5 Integrator checks: `profiling.py outputs /tmp/ryo_store-profile --crate ryo_store` prints no MISSING line for it | Integrator |
| N9 | latency distribution P9 | section 5 Integrator checks: `profiling.py outputs /tmp/ryo_store-profile --crate ryo_store` prints no MISSING line for it | Integrator |
| N10 | thread utilisation P11 | n/a: runs no workers (P11 `n`) | - |
| N11 | start-up by crate P12 | section 5 Integrator checks: `profiling.py outputs /tmp/ryo_store-profile --crate ryo_store` prints no MISSING line for it | Integrator |
| N12 | instructions P13; +0.2% G1; `PRICE_BY_CRATE=1` in the brief | section 5 Integrator checks: the `PRICE_BY_CRATE=1` loop exits 0 with CRATE ryo_store and TOTAL within +0.2% | Integrator |
| N13 | inclusive instructions and calls P14 | section 5 Integrator checks: `profiling.py outputs /tmp/ryo_store-profile --crate ryo_store` prints no MISSING line for it | Integrator |
| N14 | simulated cache misses P15 | section 5 Integrator checks: `profiling.py outputs /tmp/ryo_store-profile --crate ryo_store` prints no MISSING line for it | Integrator |
| N15 | branch mispredictions P16 | section 5 Integrator checks: `profiling.py outputs /tmp/ryo_store-profile --crate ryo_store` prints no MISSING line for it | Integrator |
| N16 | hardware counters P17 (or `unsupported`) | section 5 Integrator checks: `profiling.py outputs /tmp/ryo_store-profile --crate ryo_store` prints no MISSING line for it | Integrator |
| N17 | peak RSS P18 | section 5 Integrator checks: `profiling.py outputs /tmp/ryo_store-profile --crate ryo_store` prints no MISSING line for it | Integrator |
| N18 | peak heap P19; G2 | section 5 Integrator checks: the window-nine line's peak cells (G2); `profiling.py outputs` shows `P19-peak-heap` | Integrator |
| N19 | heap at peak by crate P20 | section 5 Integrator checks: `profiling.py outputs /tmp/ryo_store-profile --crate ryo_store` prints no MISSING line for it | Integrator |
| N20 | allocator calls P21; G3 +0.5% | section 5 Integrator checks: the `price-malloc-calls.py` loop (G3); `profiling.py outputs` shows `P21-alloc-calls` | Integrator |
| N21 | allocated bytes P22 | section 5 Integrator checks: `profiling.py outputs /tmp/ryo_store-profile --crate ryo_store` prints no MISSING line for it | Integrator |
| N22 | allocations independent of N P23: an allocation test | tests.tsv `allocations_do_not_grow_with_rows_or_the_graph`: the per-file count constant at N and 4N | Integrator |
| N23 | cell crossings P24: a crossing test | tests.tsv `crossings_on_the_real_store_match_the_fixture`, `a_lent_column_is_translated_once_inside_the_store`: owned cells 0 | Integrator |
| N24 | retained bytes P25 as a DONE WHEN line | n/a: P25 is execute's (store `n`); row 18's retained bar is held in item 6 and measured by execute | - |
| N25 | page faults P26 | section 5 Integrator checks: `profiling.py outputs /tmp/ryo_store-profile --crate ryo_store` prints no MISSING line for it | Integrator |
| N26 | context switches P27 | section 5 Integrator checks: `profiling.py outputs /tmp/ryo_store-profile --crate ryo_store` prints no MISSING line for it | Integrator |
| N27 | CPU migrations P28 | section 5 Integrator checks: `profiling.py outputs /tmp/ryo_store-profile --crate ryo_store` prints no MISSING line for it | Integrator |
| N28 | system calls by crate P29 | section 5 Integrator checks: `profiling.py outputs /tmp/ryo_store-profile --crate ryo_store` prints no MISSING line for it | Integrator |
| N29 | file bytes by crate P30 | section 5 Integrator checks: `profiling.py outputs /tmp/ryo_store-profile --crate ryo_store` prints no MISSING line for it | Integrator |
| N30 | kept-store size P31 | n/a: keeps no records past the run (P31 `n`) | - |
| N31 | session counters P32 keep build 139's names | n/a: feeds no session counter (P32 `n`) | - |
| N32 | node counters P33 | n/a: counts no node runs (P33 `n`) | - |
| N33 | rows in and out P34 at row-making points | section 5 Integrator checks: `profiling.py outputs /tmp/ryo_store-profile --crate ryo_store` prints no MISSING line for it | Integrator |
| N34 | outcomes P35 counted at a point | none of its own: `filled`, `pack` and `population` refuse with `TableError`, counted at the caller's point (spec.md section 9) | - |
| N35 | growth P36: N and 4N | `python3 C/checks/profiling.py static outbound/store` prints nothing | Builder |
| N36 | micro-bench P37 over every public method | `python3 C/checks/profiling.py static outbound/store` prints nothing | Builder |
| N37 | per-rule compile and case times P38 | n/a: compiles no rules (P38 `n`) | - |
| N38 | binary size by crate P39 | section 5 Integrator checks: `profiling.py outputs /tmp/ryo_store-profile --crate ryo_store` prints no MISSING line for it | Integrator |
| N39 | compile time by crate P40 | section 5 Integrator checks: `profiling.py outputs /tmp/ryo_store-profile --crate ryo_store` prints no MISSING line for it | Integrator |
| N40 | tool: clock rows per point | section 5 Integrator checks: `profiling.py outputs /tmp/ryo_store-profile --crate ryo_store` prints no MISSING line for it | Integrator |
| N41 | tool: allocations rows per point | section 5 Integrator checks: `profiling.py outputs /tmp/ryo_store-profile --crate ryo_store` prints no MISSING line for it | Integrator |
| N42 | tool: counts; tests.tsv has `<crate>_enters_every_point` | `python3 C/checks/profiling.py static outbound/store` prints nothing | Builder |
| N43 | tool: trace span per point | section 5 Integrator checks: `profiling.py outputs /tmp/ryo_store-profile --crate ryo_store` prints no MISSING line for it | Integrator |
| N44 | tool: instructions at the points | section 5 Integrator checks: `profiling.py outputs /tmp/ryo_store-profile --crate ryo_store` prints no MISSING line for it | Integrator |
| N45 | tool: samples markers | section 5 Integrator checks: `profiling.py outputs /tmp/ryo_store-profile --crate ryo_store` prints no MISSING line for it | Integrator |
| N46 | tool: heap row per point | section 5 Integrator checks: `profiling.py outputs /tmp/ryo_store-profile --crate ryo_store` prints no MISSING line for it | Integrator |
| N47 | tool: hardware row per point | section 5 Integrator checks: `profiling.py outputs /tmp/ryo_store-profile --crate ryo_store` prints no MISSING line for it | Integrator |
| N48 | run counters read only through the adapter; 0 under `InstrumentsOff` | n/a: reads none of build 139's run counters | - |
| N49 | every crossed constructor takes `I: Instruments`, generic | `python3 C/checks/profiling.py static outbound/store` prints nothing | Builder |
| N50 | typed points: `<Crate>Point` and its `From` | `python3 C/checks/profiling.py static outbound/store` prints nothing | Builder |
| N51 | no point inside a per-cell/row/element/token loop | `python3 C/checks/profiling.py static outbound/store` prints nothing | Builder |
| N52 | every part worth swapping injected through `new` | SWAPPABLE PARTS: the store as a whole (`StoreFactory`) and the column pool (`ColumnPool` through `Stores::new(P, I)`) | Builder |
| N53 | only edges pick the tools; no clock, counter or span in the crate | `python3 C/checks/profiling.py static outbound/store` prints nothing | Builder |
| N54 | zero cost off: G1, G4, G5 | section 5 Integrator checks: the `nm` loop successful nm for each image and zero forbidden matches; the G1 loop within +0.2% | Integrator |
| N55 | each per-step point has its landing-gate line | `python3 C/checks/profiling.py static outbound/store` prints nothing | Builder |
| N56 | the PROFILE block with its labels and DONE WHEN | `python3 C/checks/profiling.py static outbound/store` prints nothing | Builder |
| N57 | IMPORTS and MAY IMPORT name `measure` | `python3 C/checks/profiling.py static outbound/store` prints nothing | Builder |
| N58 | no withdrawn profiling design on the listing | `python3 C/checks/profiling.py static outbound/store` prints nothing | Builder |
| N59 | the crate appears in every per-crate measure | section 5 Integrator checks: `profiling.py outputs /tmp/ryo_store-profile --crate ryo_store` prints no MISSING line for it | Integrator |

## 5. Done when

9. DONE WHEN:

### Builder checks (in your worktree, against the stubs; these finish the bead)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B1 | the crate compiles with every warning as an error | `RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-store --all-targets --all-features --offline` | exits 0 with no warning |
| B2 | listing-diff compares supported item shapes; the pool integration test imports the public paths | see B2 below | prints nothing |
| B3 | every test that reaches no stub body passes | `cargo test -p idiomatic-sh-ryo-store --no-fail-fast` | none ignored; each failing test panics at a stub's `todo!()` (a path under the stub workspace) and build-notes.md lists it by name as STUB-GAP |
| B4 | clippy is clean | `cargo clippy -p idiomatic-sh-ryo-store --all-targets --all-features -- -D warnings` | exits 0 |
| B5 | no copying read, no `lend`, no feature, no `dyn`, no real tool, no clock in the crate | see B5 below | prints nothing |
| B6 | the PROFILE item and the listing agree | `python3 $C/checks/profiling.py static outbound/store` | prints nothing |

```bash
# B2: list the built crate's public items and compare them with api.txt.
cargo public-api -p idiomatic-sh-ryo-store -sss > /tmp/ryo_store.api && \
  python3 $C/checks/listing-diff.py ryo_store /tmp/ryo_store.api && \
  cargo check --quiet -p idiomatic-sh-ryo-store --test pool --offline
# B5: the crate names none of the withdrawn designs.
git grep -n -E 'column_into|fn lend|feature = "crossings"|dyn [A-Z]|ryo_profile|Instant::now' \
  -- crates/ryo/crates/outbound/idiomatic-sh-ryo-store/src
```

### Integrator checks (bead .26, when the crate joins the integration branch; not yours)

`<tag>`, `<REV>`, `<OUTDIR>` are the gate's run tag, revision and image folder (gate-nocopy.md).

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | every tests.tsv row passes against the real crates | `cargo test -p idiomatic-sh-ryo-store` | passes every test row of tests.tsv (36 rows), none ignored |
| I2 | the restored bench builds | `cargo bench -p idiomatic-sh-ryo-store --bench performance --no-run` | exits 0 |
| I3 | the crate imports table and measure only | `cargo tree -p idiomatic-sh-ryo-store --edges normal --depth 1 \| grep 'idiomatic-sh-ryo'` | prints itself, idiomatic-sh-ryo-table and idiomatic-sh-ryo-measure only |
| I4 | build 139's table, pool and fill code is gone from the tree | see I4 below | prints nothing |
| I5 | findings equal build 139's on the five gate workloads | see I5 below | writes both arms' traces, findings equal build 139's |
| I6 | instructions within +0.2% of build 139 (gate G1) | see I6 below | exits 0: CRATE ryo_store and TOTAL within +0.2% (or ryo_store below the 1% floor) |
| I7 | allocator calls within +0.5% of build 139 (gate G3) | see I7 below | exits 0: MALLOC within +0.5% on each |
| I8 | peak memory at or below build 139 (gate G2) | see I8 below | prints every peak cell of new at or below b139's median x (1 + that cell's NF) |
| I9 | no real tool or test-only code in a release image (G4, G5) | see I9 below | successful nm for each image and zero forbidden matches |
| I10 | Tastemaker passes on the crate | `tm check crates/ryo` | passes crate-store, nu-hex-store, the allowlist, no-cell-copies, test-only-features with no new violation |
| I11 | the crate bench runs at N and 4N | `cargo bench -p idiomatic-sh-ryo-store --bench performance -- --sample-count 3` | exits 0 and prints the three growth measures for each bench |
| I12 | the crate appears in every per-crate measure | `benchmark-collector profile crate:ryo_store --by-crate --observers all --out /tmp/ryo_store-profile` | exits 0 and writes /tmp/ryo_store-profile/by-crate.json |
| I13 | no per-crate measure is missing | `python3 $C/checks/profiling.py outputs /tmp/ryo_store-profile --crate ryo_store` | prints nothing |

```bash
# I4: no caller still names build 139's table, pool, fill or main's facts port.
git grep -n -E 'finish::(Table|PoolBudget|take_col)|recycle::|FilledColumns|FactsPort|KeptPool' \
  -- ':(glob)crates/ryo/crates/**/src/**/*.rs' ':(exclude,glob)**/*_test.rs' ':(exclude,glob)**/fixtures/**'
# I5: Callgrind traces of both arms on the five gate workloads.
PRICE_COMPARE_TAG=<tag> python3 $S/price-line-run.py <REV> <OUTDIR> cg fastapi dagster hono ripgrep root
# I6: instruction counts by crate, compared with build 139.
for p in fastapi dagster hono ripgrep root; do
  PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 $S/price-root-split.py <tag> || exit 1
done
# I7: allocator calls, compared with build 139.
for p in fastapi dagster hono ripgrep root; do
  python3 $S/price-malloc-calls.py <tag> $p || exit 1
done
# I8: the peak-memory cells, cold, in a quiet window, against build 139 re-measured beside it.
bash /workspaces/ryo-poc-evidence/next/build/codex/lane.sh window \
  bash /workspaces/ryo-poc-evidence/next/build/tm-int/scripts/window-nine.sh <tag> \
  "b139=$REFERENCE_IMAGES@$REFERENCE_REVISION,new=<OUTDIR>@<REV>" cold && \
  python3 /workspaces/ryo-poc-evidence/next/build/tm-int/scripts/window-table.py <tag>-new
# I9: IMG is the release image directory. Require successful extraction for each gate.
for i in tm vec vec_ts vec_rust ryo; do
  g5='ryo_profile|idiomatic_sh_ryo_profile|profile_tools|InstrumentsOnAdapter'
  g5="$g5|InstrumentsClockAdapter|InstrumentsRunCountersAdapter|RecordingInstruments"
  symbols=$(nm --defined-only "$IMG/$i") || exit 1
  if grep -Eq "$g5" <<<"$symbols"; then exit 1; fi
  if [[ $i != ryo ]] && grep -Eq 'Crossings|CountingStore|dhat' <<<"$symbols"; then exit 1; fi
done
```

## 6. If the work order is wrong

1. Stop on that item only.
2. Write the exact fix (file, line, replacement text) in `build-notes.md` beside this brief.
3. Carry on with the rest. The PM folds the fix into the contracts; never edit them yourself.

## 7. Do not

10. DO NOT:

| Rule |
|---|
| change the pool's policy (POOL_CELLS, CLASSES, the 1/16 cap, thread-local pools) |
| make `Store` or a table Send |
| hand out a column vector, a slice of words or an Rc |
| copy cells outside the packing; re-encode a word |
| import symbols, scheduler, tree or relations |
| add a trait of its own (beyond `ColumnPool`) or a public item |
| build a spill adapter |
| add any cargo feature (the `crossings` feature is gone), an environment read or a mode argument |
| bring back `column_into` (M6) or `lend` (M4) |
| time, count or trace anything outside the injected adapter, import ryo_profile, or build an adapter or a tool here |
| put a point inside a per-cell, per-row, per-element or per-token loop |
| use `Option` in a public signature or a bare primitive; silence a lint or check in any form (`#[allow]`, `#[expect]`, an allow list) |
| touch another crate, the workspace manifest or lock, `main`, CI, or the contracts (write a wrong instruction's fix in build-notes.md) |
