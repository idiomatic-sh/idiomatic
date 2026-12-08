# Build domain/table

BEAD: ryo-fmx3.1.13.23.5.4            WORKTREE: /workspaces/ryo-build/table
BRANCH: claude/ryo-tree-table            PR BASE: claude/ryo-consumer-contracts
CRATE: crates/ryo/crates/domain/idiomatic-sh-ryo-table      (package idiomatic-sh-ryo-table, library ryo_table)

The package owns the exact role and suite-helper paths in [the first tree](spec.md#table-crate-directory-structure).
Read each helper through its named `#[test]` in the corresponding contract or allocation entry point. These keep
their `tests.tsv` path and libtest ID. The allocator starts a fresh child for each case before it calls its helper.
The shared fixture builders, fakes and recorder have no independent test cases.

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.5.4 | this build (the BEAD line above) | open |
| ryo-fmx3.1.13.23.4.171.5 | the spec this build follows (spec.md section 0) | open |
| none yet | a follow-up found while building (one per item in build-notes.md) | - |

## 1. Inputs

C = `$SHEETS` = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts. Your files: C/domain/table/{api.txt,
   moves.tsv,
tests.tsv, sheet.md}. Paths in moves.tsv are in /workspaces/idiomatic-public-benchmark at the named revision, read with
`git -C /workspaces/idiomatic-public-benchmark show "REV:PATH"`.

What you build: The table contract: the logical words every crate uses to read and write a table of cells, with no
   layout in any signature (no `cols`, `cells`, `Vec<Vec<..>>`).
The table crate has four concepts. `table/interface.rs` defines the store's
reader and writer contracts. `table/schema.rs` owns the shared `Shape`,
`table/service.rs` reads and resolves schema columns and owns the word translations, and `table/types.rs` owns
logical cell and row types and their conversions. `row_key/types.rs` holds
`InlineKey`; `row_key/service.rs` selects its inline or heap representation.
`row_lookup/types.rs` holds `ColumnIndex`, `IndexKey` and the caller-owned
`IndexSpare`. `row_lookup/service.rs` builds and probes the index and recycles its buffers. `store_factory/interface.rs`
opens each worker's store with the share defined in `store_factory/types.rs`.
  Outbound/store implements the store and factory contracts. Build 139's mechanisms move behind it unchanged: packed answer rows
   (`Answers`),
   the hand-over (`Packed`, the storage adapter adopting cross_file’s prepared columns, `renumber`),
   populations (`population` handed the step's shape), keyed reads that borrow (`rows_of`) or stop at the first hit
   (`find`), the validated fill and its first-bind snapshot, and `write_retained`. The worker constructs its index builder once with the root-selected kit.
   The store measures its own concrete contract implementations.

| File | What it gives you |
|---|---|
| spec.md | what the crate is: contract, requirements, behaviour, decisions |
| api.txt | the exact public interface your built crate must equal |
| moves.tsv | every file or range to move, from where, and how it changes |
| tests.tsv | every test that must pass |
| sheet.md | the evidence: build 139 and main quotes, the Files list (section 5t) |
| ../../BUILD.md | the shared rules, the stubs (section 3 step 3), the lint settings, the PR stack |
| ../../upgrades.md | The speed upgrades this crate carries are in `upgrades.md` section 6; they are part of this build, not later. |

- Normal dependencies are `ryo_measure`, `zerocopy =0.8.63` for primitive-slice hash compatibility plus `thiserror =2.0.20` for typed refusal diagnostics, `strum =0.27.2` for the emitted profiling-point name, and `rustc-hash =2.1.3` for the
  `ReservedWords` and `ColumnIndex` maps. The shared replay runner, DHAT and Divan are dev tooling.
  Use the package's own fixtures and local collaborators.

## 2. Success criteria

| ID | Criterion | Pass | Command | Who |
|---|---|---|---|---|
| S1 | Compiles clean | exits 0, no warning | `RUSTFLAGS=-Dwarnings cargo check --all-targets --all-features`; clippy `-D warnings` | Builder (item 9 BUILDER) |
| S2 | Public interface equals api.txt | prints nothing against the recorded public listing | `cargo public-api` + `checks/listing-diff.py` | Builder (item 9 BUILDER) |
| S3 | Every tests.tsv test passes | all 56 local rows pass, none ignored | nextest and doctests | Builder and Integrator (item 9) |
| S4 | Checklist A-N all PASS | every line PASS or n/a with its reason | section 4 | Builder + Integrator (before done) |
| S5 | Findings identical to build 139 | identical (BUILD.md section 3 step 4) | 12 workloads of `build/ports/short-check.sh` | Integrator (from the first layer that builds an image) |
| S6 | G1 instructions: `ryo_table` and the program total | no non-std crate of at least 1% of build 139's total (ryo_table judged on its own if it reaches 1%, else inside the total), and no total, more than **+0.2%** against build 139, on fastapi, dagster, hono, ripgrep, root (gate-nocopy.md:87) | Callgrind exclusive Ir by crate, median of 3 passes | Integrator (item 9 INTEGRATOR) |
| S7 | G3 allocator calls | no workload more than build 139's count **+0.5%** (gate-nocopy.md:89) | Callgrind allocator calls per bench | Integrator (item 9 INTEGRATOR) |
| S8 | G4 no test-only code in a release image | 0 symbols matching `Crossings`, `CountingStore`, `dhat` (gate-nocopy.md:90) | `nm --defined-only` over `tm`, `vec`, `vec_ts`, `vec_rust` | Integrator (item 9 INTEGRATOR) |
| S9 | Bar cell: dagster total CPU, one worker | `median(new) <= median(b139) x (1 + NF)`; build 139 nf139 18.167 CPU-s, NF 0.75% (gate-outcome.md §8.4, dagster CPU) | gate-window.py / gate-compare.py | Integrator (bead .27) (gate) |
| S10 | Bar cell: fastapi total CPU, one worker | nf139 1.990 CPU-s, NF 1.67% (gate-outcome.md §8.4, fastapi CPU) | as above | Integrator (bead .27) (gate) |
| S11 | Bar cell: Django, pandas total CPU, one worker | Django nf139 8.195 CPU-s, NF 1.30% (gate-outcome.md §8.4, Django CPU); pandas nf139 10.260 CPU-s, NF 1.85% (gate-outcome.md §8.4, pandas CPU) | as above | Integrator (bead .27) (gate) |
| S12 | Bar cell: peak, one worker (G2) | fastapi nf139 240.0 MiB, dagster 419.3 MiB, Django 386.1, pandas 361.3, NF 0.00% (gate-outcome.md §8.4, peak rows) | heap observer high water | Integrator (bead .27) (gate) |
| S13 | Bar-cell rule (every cell) | no cell worse than build 139 beyond that cell's measured noise floor, build 139 re-measured in the same window, medians of three passes, NF from nf139 (gate-outcome.md:40-56); an expected improvement that does not show is OWED (gate-outcome.md:57-60) | gate-outcome.md table | Integrator (bead .27) (gate) |
| S14 | Row 18 (answers) | peak no more than 1,510.0 MiB; retained answer rows no more than 58,324,039 bytes (perf-gains.tsv row 18; sheet.md section 7) | peak and retained answer rows | Integrator (gate) |
| S15 | Expected improvement: variant C table contract | −0.294% observed dagster Ir against build 139 (fastapi's -0.068% is INVALID by its noise rule until S1); inside the CPU floors, so it shows in G1 only (gate-outcome.md §8.7, variant C; domain/table/spec.md section 8) | G1 instructions | Integrator (gate) |
| S16 | Expected improvement: no column copies | 119,471 `owned_column_into` calls and 2,007,200 copied cells on dagster go; not timed (gate-outcome.md §8.7, no column copies) | dagster CPU cell and G3 | Integrator (gate) |
| S17 | Per-step seams | G1 Off budget | check the index-build point and matched row counts against the replay and exercised image | Integrator |

Orientation only (the gate re-measures build 139): fastapi 2.19 CPU-s, dagster 19.89, Django 8.89, pandas 10.93, tm one
   worker
22.618, start-up 317.9 ms, peak 267.3 MiB on fastapi (gates.tsv:3; sheet.md section 8b).

## 3. Steps

1. CREATE THE CRATE
   Cargo.toml: package idiomatic-sh-ryo-table, lib ryo_table. `[dependencies]`: idiomatic-instrumentation, rustc-hash
   =2.1.3, zerocopy =0.8.63, thiserror =2.0.20 and strum =0.27.2. `[dev-dependencies]`:
   the shared replay runner, dhat =0.3.3 and divan =0.1.21. The manifest declares no features.
   `[[bench]] name = "performance", harness = false`. As its own workspace root in your worktree: an empty `[workspace]`
   table, build 139's lock beside it.
   The public role files and their private tests are:

```text
src/
  lib.rs
  table.rs
  table/
    constants.rs
    errors.rs, errors_test.rs
    interface.rs, interface_test.rs
    schema.rs, schema_test.rs
    service.rs, service_test.rs
    types.rs, types_test.rs
  row_key.rs
  row_key/
    constants.rs
    service.rs, service_test.rs
    types.rs
  row_lookup.rs
  row_lookup/
    constants.rs
    service.rs, service_test.rs
    types.rs, types_test.rs
  store_factory.rs
  store_factory/
    interface.rs
    types.rs
```

The allocation target in `tests/allocations.rs` uses the crate's counting store and read checks.
Each `src/<concept>/service.rs` requires `benches/suites/<concept>.rs`. It holds at least one
`ReplayCase` implementation, and each implementing type ends in `Replay`. See the
[table directory structure](spec.md#table-crate-directory-structure) and
[shared trait](../../profiling.md#replaycase-and-the-shared-runner).

2. MOVE THE CODE

   `moves.tsv` gives the source revision, line range, destination role and transformation for every
   move. The index, inline row key, shared shape, word mappings,
   conversions, and store ports retain the behavior and crate-root names listed in `api.txt`.

   LEFT BEHIND (12 rows; the layout and its pool are outbound/store's work order):
   - 2a207464c:values/src/domain/rows/types.rs:1-4 `RowIndex` (`RowNumber` comes from variant C) and :8-17 `Table {
     kinds, cells, count }` (layout).
   - 2a207464c:values/src/domain/rows/service.rs:4-7 `column_in` (a slice helper) and :11-15 `push_row`
     (`TableWrite::row`, the store's).
   - 2a207464c:values/src/domain/rows.rs (module file; values dissolves).
   - 2a207464c:executor/src/finish.rs:100-137,139-141,145-147,154,164,169-171,185,187-191,216,292: `Ty`, `ty_of`, `V`,
     `Ty2`, `NULL_V` (`NULL`, :138, is the store's constants.rs),
     `Names`, `Tys`, `Table`, the pools, `PoolBudget`, `CLASSES`, `take_col`, `Drop for Table`, `impl Table`.
   - values' crate shell: Cargo.toml, README.md, src/cases.rs, src/cases_test.rs, src/domain.rs, src/lib.rs (each word
     went to the crate whose row names it).
   - Not moved by any table row: `finish::distinct`, fact_view.rs:1-175, `recycle::rc` (the store's).

3. MATCH THE PUBLIC INTERFACE
   USE CASES: the words other crates' use cases name: `ByteSpan`, `NO_SPAN`, `Half`, `NameText`, `Offset`,
   `Position`, `FileRenumbering`, `WordRenumbering` and their root re-exports.
   PORTS: `PackTables` owns `Table: Clone`, `Packed: StoredRead + Send + Sync`, sequential `columns` and representation `pack`.
   `Tables: PackTables` adds `Reader<'t>: TableRead + Copy`, `Prepared`, `Writer: TableWrite +
   TableFill`, `Filler: TableFill`, `Answers: StoredRead + Send + Sync + 'static`; `prepare`, `read`,
   `write`, `write_prefix`, `write_retained`, `write_filled`, `filled`, `Validated`, `raw`, `bind_words`, `bound`,
   `DistinctKeys`, `each_key`, `same_rows`, `distinct`, `release`, `renumber`, `population`,
   `Pieces`, `pieces`, `reach`, `AnswerWriter`, `write_answers`; `KeyReach` (two variants); `TableColumns` (`Cursor<'c>`,
   `column`); `TableRead` (`matching`, `rows_of`, `find`); `StoredRead` (`width`, `kind`, `rows`, `cell`); `MatchedRows`,
   `RowHit`; `ColumnRead: Copy` (`at`);
   AnswerWrite adopts the boxed payload and AnswerLocation for each kept row.
   `TableWrite` (`Table`, `row`, `column`, `gather`, `append`, `finish`); `TableFill` (`column`, `take`); `PackedColumn` (Original, Constant, Translated); `StoreFactory: Sync` (`Store`, `worker`); `WorkerShare`; `table::service::{word_map, own, run_word}`;
   `ReservedWords` (`new`, `reserve`); `Shape` (derived `Clone`, `From<Vec<ShapeColumn>>`, `columns`,
   `column_number`); `TableError` (ten variants, `Display`, `Error`); `CellKind` (six variants); `CellWord`,
   `ColumnName`, `ColumnNumber`, `Count`, `RowCount`, `RowNumber`, `ShapeColumn`; `IndexBuilder::build`, `ColumnIndex`,
   `get`, `give_back`, `key_of`, `IndexSpare`, `IndexKey`; `InlineKey` (`of`, `PartialEq`,
   `Eq`, `Hash`); the root re-exports.
   FACTORIES: `IndexBuilder::new(instruments)` binds the measuring capability when composing the worker.
   Must NOT be public: `Tables::lend` and `TableRead::column_into` (removed); no `From<Position>` or
   `From<ColumnNumber>`
   for usize; no `RowIndex`, `FactColumn`, `ColumnsView`.

4. WIRE ITS DEPENDENCIES (no flags)
   a) Constructors and factories:

   | Constructor / factory | What it is handed | Who calls it |
   |---|---|---|
   | `IndexBuilder::new(kit)` | store or operator worker | the store is built by an edge (`ryo_store`'s `Stores::new`, which takes pool and kit) and handed to callers as `F: StoreFactory` at their `new` |
   | `StoreFactory::worker(&self, WorkerShare)` (contract) | the job's active workers | execute (`ScanEnv::Stores`), project (`CrossFileUseCaseImpl<E: CrossFileEnv>`), operators (`FileBuffers::open`), once per job per worker |
   | `ryo_table::table::service::reserved_words(CellWord)` (value) | the run's absent word, then `reserve` per reserved word | execute, once per run (build 139's `public_words`) |
   | `ryo_table::table::service::word_map(WordRenumbering, ReservedWords)` (value) | the base words' run numbers and the reserved words | execute, first nonempty symbolic bind per slot; intern the new suffix and snapshot compact ids; moved into the slot by `bind_words` |
   | `CountingStore::new()` (local allocation test) | nothing | tests only |

   Callers are generic over `S: Tables`; `TableRead` keeps its GAT (not object-safe) on purpose: a `dyn` on the per-cell
      reads
   would add about +0.7% on dagster (sheet.md section 9, the table spike). The one `dyn` is `TableFill`, crossed twice
   per
   column of a fill.
   b) This crate must NEVER build or reach for: a store, a pool, a layout (`Vec<Vec<..>>`), the scheduler, a clock, a
      global or
      static, another crate's service. The store is handed in as `StoreFactory`; per-worker state is made from it into
         the
      worker's scratch (PATTERN.md section 7; check-di.py prints nothing).
   c) NO CONFIG FLAGS: no Cargo features, environment reads or mode arguments. Unit tests use cfg(test).
      Swappable part instead: the whole store, injected as `StoreFactory` at `new`; a second store is a second
      `StoreFactory` at the edge.
   d) Store and operators retain a builder constructed with their kit. They pass ordered keys and worker scratch to its `build` method.
      The index builder records one aggregate span. Its postings algorithm uses only its keys and scratch. The store retains the
      points for its concrete table operations. Item 6 lists per-row and per-cell exclusions.

5. WRITE THE TESTS (tests.tsv, 56 rows)
   Table owns all 56 rows, including 4 restated tests and 52 local cases. See [domain test suites](../../PATTERN.md#domain-test-suites).

   | Proves | Tests | File |
   |---|---|---|
   | public row lookup example | `row_lookup::service::get` (rustdoc) | src/row_lookup/service.rs |
   | public Django row lookups | `django_index_returns_captured_rows` | tests/suites/row_lookup/contract.rs |
   | warm row-index construction | `a_warm_index_build_allocates_nothing` | tests/suites/row_lookup/allocations.rs |
   | inline/heap boundary | `allocation_at_the_inline_boundary` | tests/suites/row_key/allocations.rs |
   | main's cases, restated | `the_cell_at_a_column_is_the_value_there`, `a_repeated_row_is_kept_once_the_first_in_place`, `rows_without_repeats_are_kept_as_they_are` | tests/suites/table/contract.rs |
   | main's refusal, restated | `a_column_past_the_row_is_refused` (`TableError::NoSuchColumn { name, shape }`) | src/table/service_test.rs |
   | the refusal texts | `each_refusal_prints_its_text` (build 139's texts) | src/table/errors_test.rs |
   | index-build measurement | `table_enters_every_point`, including direct and delegated entry and zero-row build | src/row_lookup/service_test.rs |
   | the moved index and row key | `an_index_answers_each_keys_rows_in_row_order`, `a_given_back_index_lends_its_buffers_to_the_next`; `an_inline_key_compares_and_hashes_as_its_cells` | src/row_lookup/service_test.rs; src/row_key/service_test.rs |
   | the shared shape | `a_shape_is_send_and_sync` (const assertion), `a_cloned_shape_shares_its_columns` | src/table/schema_test.rs |
   | prepare copies no column; fills | `prepare_allocates_the_same_for_two_and_two_hundred_columns`, `a_filled_symbol_cell_reads_as_its_run_word`, `a_fill_of_the_wrong_shape_is_refused` | tests/suites/table/allocations.rs and tests/suites/table/contract.rs |
   | warm write and release | `write_release_allocations_are_equal_at_n_and_4n` (equal calls at 1,000 and 4,000 rows, plus the 100,000-row stress case) | tests/suites/table/allocations.rs |
   | build 139's agreement case | `file_columns_match_owned_cells_in_the_executor_namespace` | tests/suites/table/contract.rs |
   | hot data stays in the store (NOCOPY, sheet 6e) | `a_reader_and_a_cursor_are_copy` (const assertion; compile_fail doctest: a reader holding a Vec fails E0204), `reading_n_cells_allocates_nothing` (N = 1,000 and 100,000; filled columns Number, Span, Flag), `a_cloned_table_shares_its_cells`, `a_fill_reuses_its_spare`, `a_filled_node_or_symbol_column_is_translated_once`, `set_calls_allocate_per_set_not_per_cell` | tests/suites/table/allocations.rs and tests/suites/table/contract.rs |
   | local allocation checks | `local_table_allocation_checks` (under `dhat::Alloc`), `crossings_count_each_call_once` | tests/suites/table/allocations.rs and tests/suites/table/contract.rs |
   | set calls by cursor; keyed reads | `gather_appends_rows_by_cursor`, `append_adds_every_row_of_a_reader`, `a_writer_carries_columns_then_takes_whole_columns`, `matching_lists_the_rows_of_one_key`, `rows_of_borrows_the_rows_of_one_key`, `find_stops_at_the_first_hit` | tests/suites/table/allocations.rs and tests/suites/table/contract.rs |
   | build 139's moved mechanisms | `a_packed_table_reads_as_its_table`, `renumber_maps_file_and_symbol_cells`, `a_population_reads_its_pieces_in_file_order`, `a_key_reads_only_its_files_pieces`, `answers_read_as_the_located_table`, `a_retained_table_reads_as_written` | tests/suites/table/allocations.rs and tests/suites/table/contract.rs |
   | worker slot, batched probes, populations, allocation and reads | `validated_slot_binds_once`, `keys_survive_one_batched_probe`, `population_equality_compares_piece_content`, `constant_extend_reuses_room`, `fact_reads_stay_borrowed` | tests/suites/table/allocations.rs and tests/suites/table/contract.rs |
   | the word map | `a_word_map_answers_base_own_reserved_and_absent_words` (base, own and reserved words read as their run words; NO_SYMBOL as the absent word) | src/table/service_test.rs |
   | the store factory | `worker_handles_keep_separate_tables` (`WorkerShare(Count::from(1))` and `(Count::from(4))`) | tests/suites/store_factory/contract.rs |
   | the layout is unreachable | `the_layout_cannot_be_reached` (compile_fail doctest) | src/table/interface.rs |

6. PROFILE
   TAKES INSTRUMENTS: `IndexBuilder::new(instruments)` binds the worker’s instruments. `build(keys, spare)` takes the ordered keys and worker scratch.
   POINTS: `table.row_lookup.build` (`TablePoint::BuildIndex`), once per index construction inside `build`.
   NOT MEASURED AT A POINT: each place below is per cell, per row or per token; measured out of process by crate
      `Tables::read` (a reader is a pointer copy): per-table
      `StoredRead::cell`: per-cell
      `ColumnRead::at`: per-cell
      `StoredRead::kind`, `StoredRead::rows`: per-table or column
      `TableColumns::column` (the cursor): per-column
      `TableRead::matching`: per-key
      `TableRead::rows_of`, `TableRead::find` (one key): per-key
      `ryo_table::row_lookup::service::get` (one key), `ryo_table::row_key::service::from_cells` (one row): per-row
      `AnswerWrite::answer`: per kept row under answer publication
      `TableWrite::row`: per-row
      `ryo_table::table::service::own` (one file word): per-token
      `ryo_table::table::service::run_word` (one cell's word): per-token
      `ryo_table::table::service::reserve` (one reserved word): per-token
   SWAPPABLE PARTS: the store as a whole (columnar, packed): already injected as `StoreFactory` at `new`; a second store
      is a
         second `StoreFactory` at the edge
   OWNS: none (the `Crossings` counters stay test-only)
   BENCH: `benches/performance.rs` runs the flat component replay cases on crate-owned captures.
      Check the Django index build and lookup results, the nine N/4N growth cases and the four/five-cell heap proof.
      The concrete store exercises its own microbenchmarks at work order .16 (I13).
   LANDING GATE: balanced `table.row_lookup.build` around the real index build, with input keys and indexed rows.
      Verify the point and row count in the metered workload and isolated replay. Price Off under G1.
   MAY IMPORT: instrumentation. Other normal dependencies are rustc-hash, zerocopy, strum and thiserror. The runner, Divan and DHAT enter through dev dependencies.
   DONE WHEN: I10, I11, I12

7. HOLD THE PERFORMANCE
   No code of this crate carries a gain; the listing is what these rows depend on (sheet.md section 7; perf-gains.tsv):

   | Perf gain it carries (row, what it is) | Where it lives in this crate | What in the interface it depends on |
   |---|---|---|
   | 18: typed admission and packed answer rows (peak 1,845.1 -> 1,510.0 MiB; retained 329,091,157 -> 58,324,039 B) | table/interface.rs | `Tables::Answers`, `write_answers` (M1); `Packed`, `pack`, `renumber` (M3, M4); one writer open per set, one boxed answer and location adopted per kept row |
   | 22: columns and indexes set up once per file | table/interface.rs, row_lookup/service.rs | `rows_of` (the store keeps one column's `ColumnIndex` with the table, built on the first ask); `Shape` read, not copied |
   | 23: shared project populations | table/interface.rs | `population(&Prepared, &[&Packed])`, pieces shared, never copied; `pieces`, `reach` and `find` hand kernels the pieces in hand (M5) |
   | 25: provider columns borrowed | table/interface.rs | `TableFill::column(Vec<CellWord>)` by value: no copy per column |
   | 30: joins read base views | table/interface.rs | `TableRead` `column` cursor and `rows_of`, no copy into the caller's buffer |
   | 32: row-id lists borrow the provider's index | table/interface.rs | `rows_of(column, key)` borrows the index's rows; `find` stops at the first hit; `matching` fills only a population's whole-key list |
   | 37: per-worker pools | table/interface.rs | `release`; `write(&Prepared, RowCount)` carries the room; `Table: Clone` keeps the pool inside the store |
   | 39: native reads as whole columns; text cells to run words through a word cache | table/interface.rs, table/service.rs | `TableColumns::column` (a `Copy` cursor, one call per column), `TableFill::column`, `filled(Filler), bind_words(slot, make_map)`, `ryo_table::table::service::run_word` |
   | 42: union and antijoin kernels prepared once per step | table/interface.rs | generic `R: TableRead` with cursors; one `gather` into the step's `Prepared` shape; union is `append` plus `distinct` |
   | 43: select prepared once per plan node | table/interface.rs | `filter` by cursor; one `gather`, one `distinct` per set |
   | 54: per-worker pool budget | store_factory/interface.rs | nothing here but `WorkerShare`: the share is the store's, the count the scheduler's |
   | spike C2 finding: `Shape` shared | table/schema.rs | one `Arc`, `Clone` a reference count, `Send + Sync`, `prepare` keeps a clone (decision 8; REQ-TABLE-07; sheet.md section 7) |

   Mechanisms it must not change (mechanisms.md): M1 (packed answer rows), M3 and M4 (cross_file’s `WorkerTransfer` translates retained identifiers; `PackTables::pack` stores the prepared columns;
   `renumber` is `CarriedBlock::receive`, no `lend`), M5
   (populations,
   of the step's shape), M6 REMOVED (no `column_into`: the keyed antijoin uses each_key for sorted unique left keys),
   M13 (a filled
   Symbol column read through the word map: base or own word, else reserved, else absent), M25 KEEP (variant C:
   `Reader<'t>: TableRead + Copy`, `ColumnRead: Copy`, `prepare` once per step, `write(&Prepared, RowCount)`,
   `distinct` in the store; measured -0.294% on dagster), M47 (`write_retained` is build 139's `Table::retained`:
   exact room, no pool).
   How each perf criterion is measured:

   | Criterion | Command and workload | Who |
   |---|---|---|
   | G1 by crate and total | `PRICE_BY_CRATE=1 price-root-split.py` on fastapi, dagster, hono, ripgrep, root after the gate's price-line-run (item 9) | Integrator |
   | G3 | `price-malloc-calls.py` on the same five (item 9) | Integrator |
   | G4 | `nm --defined-only` over `tm`, `vec`, `vec_ts`, `vec_rust` (item 9) | Integrator |
   | bar cells, row 18, expected improvements | gate-window.py and gate-compare.py (gate-outcome.md:76-79) | Integrator (bead .27) |
   | allocations per set | `cargo nextest run` (tests/allocations.rs and the NOCOPY cases) | Builder (stub-free), Integrator |

   The benchmarks that prove it:

   | Benchmark | What it proves for this crate | Command | Pass | Who |
   |---|---|---|---|---|
   | `benches/performance.rs` (Divan N/4N report) | `Shape` (`from`, `columns`, `clone`), `table::service::{word_map, own, run_word}`, `ColumnIndex` (`build`, `get`) and `ryo_table::row_key::service::from_cells` cost per column, word or row, at most 2% higher at 4N than at N in all fourteen candidate comparisons per operation | `cargo bench --manifest-path crates/ryo/tmp/Cargo.toml -p idiomatic-sh-ryo-table --bench performance -- --sample-count 3` | exits 0, three growth measures per bench | Integrator |
   | Django row-index replay | correct posting lists and comparable cost for the same real input | spec.md §9.1 | equal expected rows and matching build point and counts | Builder, Integrator |
   | the store's bench through `Stores` | every contract call (`tables/*`, `store_factory/worker`) | outbound/store's brief | as that brief | Integrator |
   | allocation tests | reads allocate nothing; set calls allocate per set; fills reuse their spare | `cargo nextest run --manifest-path crates/ryo/tmp/Cargo.toml -p idiomatic-sh-ryo-table` | passes | Builder (stub-free), Integrator |
   | price-line instructions by crate | G1 for ryo_table and the total; variant C's -0.294% on dagster | item 9 price-root-split.py loop | no BREACH line (gate-nocopy.md:87, :175-179) | Integrator |
   | allocator calls | G3; no column copies | item 9 price-malloc-calls.py loop | no BREACH line (gate-nocopy.md:89, :209) | Integrator |
   | 12-workload findings check | findings identical to build 139 | `bash /workspaces/ryo-poc-evidence/next/build/ports/short-check.sh` (BUILD.md section 3 step 4) | identical on all 12 | Integrator (bead .26) |
   | bar-table windows (window-nine, quiet-nine) | CPU one worker and peak cells | gate-window.py gate, gate-compare.py (gate-outcome.md:76-79) | exit 0 | Integrator (bead .27) |
   | the four images and `executor/tests/image_sources.rs` | they call the SDK, never a table type; the inputs test is kept passing as files move (sheet.md 8b, 8c) | the gate's image build | builds; test passes | Integrator |
   | operators `kernels`, `graphs` (main only) | kernels over tables; restored with operators, generic over `S: Tables` (sheet.md 8a, 8c) | operators' brief | as that brief | Integrator |
   | python `fillers` | column fills; the type names change, the measure does not | languages' brief | as that brief | Integrator |
   | linter parity benches | findings unchanged (covered by short-check.sh and the gate) | the gate (BUILD.md section 3 step 5) | parity scores unchanged | Integrator (bead .27) |

8. TASTEMAKER

   | Entry | What it holds |
   |---|---|
   | `crate-table` | the crate entry (`idiomatic.arch/crate`, tm-entries.md:25) |
   | `domain-table` | the domain spec placement, `contracts = ["tables", "store_factory"]` (`idiomatic.arch/domain`, tm-entries.md:26) |
   | `idiomatic.arch/internal-package-allowlist` | table declares instrumentation as its normal shared dependency and replay support as dev tooling |
   | `no-default-trait-methods` | workspace rule; includes table (tm-entries.md:297) |
   | `static-domain-interfaces` | workspace rule; `dyn` allowed only for `ryo_table::TableFill` (tm-entries.md:328) |
   | Cargo features | the table manifest declares none |
   | `no-cell-copies` | excludes this crate (tm-entries.md:390) |

## 4. Checklist

   C = the contracts folder; scripts run from C. Reasons and verifications from REVIEW-CHECKLIST.md.

   | Line | This crate's pass condition | How to verify | Who |
   |---|---|---|---|
   | A1 | api.txt sections | USE CASES, PORTS, FACTORIES, NO LONGER PUBLIC in order | Builder |
   | A2 | interfaces live beside their concept data | `Tables` and its reader/writer traits in `table/interface.rs`; `StoreFactory` in `store_factory/interface.rs` | Builder |
   | A3 | each port declared by its user or a shared crate | `Tables`, `StoreFactory` used by operators, execute, project; implemented by the store (sheet.md 5j) | Builder |
   | A4 | implementer has everything public | the store's stub and the probe type-check | Builder |
   | A5 | everything else private with a reason | api.txt NO LONGER PUBLIC (private mock types and unused const constructors listed with reasons) | Builder |
   | A6 | one factory per adapter, only edges call | no factory: an edge builds the store; tests use a local store | Builder |
   | A7 | built API equals api.txt | item 9 BUILDER listing-diff line prints nothing | Builder |
   | B1 | no public `Option` | `python3 checks/check-plain.py` prints nothing for table | Builder |
   | B2 | no bare primitives | check-plain.py | Builder |
   | B3 | one definition per concept | `python3 checks/check-types.py` | Builder |
   | B4 | enums list variants, structs fields | build against api.txt | Builder |
   | B5 | no layout word in a signature | no `cols`/`cells`/`Vec<Vec<..>>`; writers adopt completed column vectors (M16) and boxed answer words (M1); readers borrow | Builder |
   | C1 | long-lived dependencies through `new` | callers receive `StoreFactory` and the measuring kit | Builder |
   | C2 | no store in a method | `python3 checks/check-di.py` prints nothing for table | Builder |
   | C3 | methods take only what they act on | each call takes the table, shape or reader it acts on | Builder |
   | C4 | injected types generic | callers generic over `S: Tables` and index builders over `I: Instruments` | Builder |
   | C5 | `dyn` only where crossed once | only `TableFill` (`static-domain-interfaces`) | Integrator |
   | C6 | only edges name concrete implementations | names none | Builder |
   | C7 | local implementation exercises the port | private CountingStore and local probe types | Builder |
   | D1 | spec matches namespace | `idiomatic.arch/domain` (tm-entries.md:26) | Integrator |
   | D2 | files are concept dir + primitive | `python3 checks/check-files.py` prints nothing for table; tree equals item 1 | Builder |
   | D3 | one trait per concept, no I/O | contract concepts declare their ports in interface.rs | Builder |
   | D4 | no long file, no catch-all name | sheet.md 5t tree | Builder |
   | D5 | imports only what directions allow | sheet IMPORTS instrumentation equals MAY IMPORT; `python3 checks/check-graph.py` | Builder |
   | E1 | no open tm-entries.md section 5.15 row | every table row FIXED | Integrator |
   | E2 | `crate-table`, `domain-table` exist | tm-entries.md:25-26 | Integrator |
   | E3 | old-path rules re-listed | n/a: no rule hard-codes an old table path | - |
   | E4 | new rules drafted | `static-domain-interfaces`, `no-default-trait-methods` | Integrator |
   | F1 | each live gain names a listing item | row 18: `Answers`/`write_answers`, `Packed`/`pack`/`renumber`; item 6 table | Builder |
   | F2 | hot data stays in the store | `Reader<'t>: TableRead + Copy`, `ColumnRead: Copy`, `Table: Clone` a handle | Builder |
   | F3 | allocation and crossing tests listed | item 5 NOCOPY rows | Builder |
   | F4 | PERF names cells, rule, G1, improvements | Success table | Builder |
   | G1 | benchmarks reaching it still build | images name no table type; benchmarks sheet names no `ryo_table` type | Integrator |
   | G2 | gate stderr keys still produced | n/a: OWNS none, produces no key | - |
   | H1 | owns one thing | sheet.md section 1 | Builder |
   | H2 | each lever changeable inside one crate | sheet.md section 7 Aim 3 (levers land in the store or operators) | Builder |
   | H3 | self-contained tests | Package-owned captures, local collaborators and private tests. | Builder |
   | H4 | every export serves a caller | Check sheet section 9 and the B2 listing comparison. | Builder |
   | I1 | no open choice; DONE WHEN commands | `python3 checks/check-workorders.py` prints nothing for table | Builder |
   | I2 | moves.tsv covers every file | `python3 checks/coverage.py` 0 failures | Builder |
   | I3 | tests carried or explained | 4 restated source tests and 43 new local tests | Builder |
   | I4 | DONE WHEN commands run as written | item 9 | Builder |
   | I5 | contracts compile together | `python3 checks/stub-workspace.py` + cargo check 0/0 | Builder |
   | J1 | quoted signatures match | `python3 checks/check-quotes.py` | Builder |
   | J2 | ledger complete | `python3 checks/check-ledger.py` | Builder |
   | J3 | summary matches the listing | spec.md section 5 against api.txt (`renumber` with `FileRenumbering`, `WordRenumbering`) | Builder |
   | K1 | dataflow.dot matches | StoreFactory, Tables, StoredRead, TableRead, ColumnRead, TableWrite, AnswerWrite, TableFill and PackTables; cross_file owns its private mapper | Integrator |
   | K2 | dataflow.py passes | `python3 checks/dataflow.py` | Integrator |
   | K3 | probe type-checks | `cargo check -p idiomatic-sh-ryo-probe` 0/0 | Integrator |
   | K4 | fit of the moved code | compile tests/fit.rs with the locked stub; run its behavioral cases on the real crate | Builder |
   | L1 | no language concept | `python3 checks/leaks.py` | Builder |
   | L2 | no rule or linter concept | leaks.py | Builder |
   | L3 | engine names nothing a language declares | names no relation or kind | Builder |
   | L4 | benchmark packs not read | leaks.py + check-graph.py | Builder |
   | M1 | semantic relations need no contract change | logical cells only | Builder |
   | M2 | nothing assumes the parser | a fill is any `TableFill` writer | Builder |
   | M3 | repository-wide answers reachable | `Packed` and `population` | Builder |
   | M4 | an earlier phase could be added | no method assumes the per-file phase | Builder |
   | M5 | nothing semantic folded | api.txt | Builder |
   | N1 | wall time | `P1-wall` in the crate's profile (item 6 PROFILE) | Integrator |
   | N2 | CPU time | `P2-cpu` | Integrator |
   | N3 | phase clocks | n/a: no phase clock | - |
   | N4 | start-up | n/a: not a start-up owner | - |
   | N5 | warm and one edit | n/a: the table contract owns no session cache or edit request | - |
   | N6 | CPU samples | positive finite `P6-samples` for ryo_table in each exercising image (I11/I12) | Integrator |
   | N7 | off-CPU per point | off_cpu_ns from the table index-build point | Integrator |
   | N8 | call time per point | wall and CPU time for the same build | Integrator |
   | N9 | latency per point | latency quantiles for the exercised index-build point | Integrator |
   | N10 | thread utilisation | n/a: runs no workers | - |
   | N11 | start-up by crate | `P12-startup-ir` on each matching zero-file image | Integrator |
   | N12 | instructions, G1 | item 9 `PRICE_BY_CRATE=1` loop | Integrator |
   | N13 | inclusive instructions | `P14-inclusive` | Integrator |
   | N14 | cache misses | `P15-cache-misses` | Integrator |
   | N15 | branch mispredictions | `P16-branch-misses` | Integrator |
   | N16 | hardware counters | cycles and IPC, or `unsupported` | Integrator |
   | N17 | peak RSS | `P18-peak-rss` | Integrator |
   | N18 | peak heap | `P19-peak-heap` | Integrator |
   | N19 | heap at peak by crate | `P20-heap-at-peak` | Integrator |
   | N20 | allocator calls | workload profile `P21-alloc-calls` for ryo_table, raw attributed allocator calls; item 9 price-malloc-calls loop (G3) | Integrator |
   | N21 | allocated bytes | `P22-alloc-bytes` | Integrator |
   | N22 | allocations independent of N | `set_calls_allocate_per_set_not_per_cell`; `write_release_allocations_are_equal_at_n_and_4n` | Builder |
   | N23 | cell crossings | `reading_n_cells_allocates_nothing`, `crossings_count_each_call_once` | Builder |
   | N24 | retained bytes | n/a: keeps no answers past the run | - |
   | N25 | page faults | the crate's profile | Integrator |
   | N26 | context switches | the crate's profile | Integrator |
   | N27 | CPU migrations | the crate's profile | Integrator |
   | N28 | system calls | `P29-syscalls`: 0 (domain, no I/O) | Integrator |
   | N29 | file bytes | `P30-io-bytes`: 0 | Integrator |
   | N30 | kept-store size | n/a: table owns no persisted record store | - |
   | N31 | session counters | n/a: feeds none | - |
   | N32 | node counters | n/a | - |
   | N33 | rows in and out | input keys and indexed rows agree with the capture | Integrator |
   | N34 | outcomes | n/a: no outcome point; each `TableError` is counted at the caller's point that receives it (profiling.md:269) | - |
   | N35 | growth N and 4N | nine benches print the three growth measures | Integrator |
   | N36 | micro-bench covers public code | `Shape`, `WordMap`, `ColumnIndex`, `InlineKey` benched here (`ReservedWords` through `word_map/new`, `ryo_table::row_lookup::service::key_of` through `column_index/build`); the contract's calls by the store's bench | Builder writes, Integrator runs |
   | N37 | rule compile times | n/a: compiles no rules | - |
   | N38 | binary size by crate | build-profile P39 per linked image, verified against symbol sizes | Integrator |
   | N39 | compile time by crate | build-profile P40 for the table compilation unit, verified against Cargo timing | Integrator |
   | N40-N47 | each tool drives the crate's points | applicable clock, allocation, counts, trace, instructions, samples, heap and hardware evidence for the exercised build as specified in profiling.md | Integrator |
   | N48 | run counters | n/a: OWNS none, reads no run counter | - |
   | N49 | the kit in every service | each worker or replay receives a configured builder; only its constructor receives a kit | Builder |
   | N50 | typed points | private TablePoint::BuildIndex converts to the stable point name | Builder |
   | N51 | no point per cell/row/element/token | item 6 PROFILE NOT MEASURED AT A POINT, one line each | Builder |
   | N52 | swappable parts injected | the store as `StoreFactory` (spec.md section 9) | Builder |
   | N53 | only edges pick tools | no allocator counter of its own; the allocation binary uses `dhat` (ledger L2) | Builder |
   | N54 | zero cost off | composes nothing; G1 and G4–G6 in gate-nocopy.md §§8.1–8.6; I14 checks the receipts | Integrator |
   | N55 | per-step landing-gate line | record balanced index builds on the metered workload and price the Off path | Integrator |
   | N56 | PROFILE item complete | `python3 checks/profiling.py static domain/table` prints nothing | Builder |
   | N57 | IMPORTS names instrumentation | sheet and normal dependency graph both name instrumentation | Builder |
   | N58 | no withdrawn profiling design | profiling.py static | Builder |
   | N59 | appears in every per-crate measure | I11/I12 join build, bench, workload and zero-file receipts for ryo_table; reconcile raw evidence per §7 of REVIEW-CHECKLIST.md | Integrator |

The shape/columns benchmark resolves a name with column_number and borrows the resulting spelling. Word-map/new
seeds reserved identities. Column-index/build exercises key_of and the single ordered-key builder; get returns its index through
give_back. Inline-key/of probes a repeated borrowed key and reads it back. The store target opens
Stores::new with its own test pool and a bench-local no-op Instruments implementation, then runs
store_factory/worker and tables/* through
its public reader, writer, filler, packed and answer handles, including write_prefix and validated binding.

## 5. Done when

9. DONE WHEN:

Run Bash from the builder or integration checkout root with the paths in BUILD.md §1. Set T to the crate manifest
and ST to the store manifest in that checkout:

```bash
T=crates/ryo/crates/domain/idiomatic-sh-ryo-table/Cargo.toml
ST=crates/ryo/crates/outbound/idiomatic-sh-ryo-store/Cargo.toml
```

OUTDIR is the judged image directory and PRICE_COMPARE_TAG the paired price-line capture. Use the pinned table
benchmark REFERENCE_MANIFEST from profiling.md §9.4.
Run I11/I12 in one shell.

When migrating the index-build signature, update the consumers in `domain/table/tests/fit.rs` and
`domain/tree/tests/fit.rs` to retain `IndexBuilder::new(kit)` and call `indexes.build(keys, spare)`. Compile and
exercise the probes with the matching table listing during implementation.

### Builder checks on the actual crate PR head

Apply the [crate PR landing gate](../../BUILD.md#22-landing-a-crate-pr). Compile and test the real package and its
affected migrated consumers before stacking dependent work. Keep generated-interface fit probes separate.

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B1 | the crate compiles with every warning as an error | see B1 below | exits 0 with no warning |
| B2 | the public interface equals api.txt | see B2 below | prints nothing (rustdoc JSON of the crate may stand in for the text) |
| B3 | all applicable package tests pass | `cargo nextest run --manifest-path "$T" -p idiomatic-sh-ryo-table --no-fail-fast` | All applicable cases execute and pass on the PR head, with zero ignored or missing. |
| B4 | the doc tests pass | `cargo test --manifest-path "$T" --doc -p idiomatic-sh-ryo-table --no-fail-fast` | All applicable cases execute and pass on the PR head, with zero ignored or missing. |
| B5 | every tests.tsv test name is in the crate | see B5 below | prints nothing |
| B6 | clippy is clean | `cargo clippy --manifest-path "$T" -p idiomatic-sh-ryo-table --all-targets -- -D warnings` | exits 0 |

```bash
# B1: the crate compiles with every warning as an error.
RUSTFLAGS=-Dwarnings cargo check --manifest-path "$T" -p idiomatic-sh-ryo-table --all-targets --all-features --offline
# B2: the public interface equals api.txt.
cargo public-api --manifest-path "$T" -p idiomatic-sh-ryo-table -sss > /tmp/ryo_table.api \
  && python3 $C/checks/listing-diff.py ryo_table /tmp/ryo_table.api
# B5: every tests.tsv test name is in the crate.
tail -n +3 $C/domain/table/tests.tsv | awk -F'\t' '$4 ~ /idiomatic-sh-ryo-table/ {print $3}' | while read n; \
  do grep -rqF "$n" crates/ryo/crates/domain/idiomatic-sh-ryo-table || { echo "MISSING $n"; exit 1; }; done
```

### Integrator checks (bead .26, when the crate joins the integration branch; not yours)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | every tests.tsv test passes against the real crates | `cargo nextest run --manifest-path "$T" -p idiomatic-sh-ryo-table` | exits 0 |
| I2 | the doc tests pass | `cargo test --manifest-path "$T" --doc -p idiomatic-sh-ryo-table` | passes (the compile_fail doctests included) |
| I3 | the crate depends on exactly the listed crates | `cargo tree --manifest-path "$T" -p idiomatic-sh-ryo-table -e normal --depth 1` | lists idiomatic-instrumentation, rustc-hash 2.1.3, zerocopy 0.8.63, strum 0.27.2 and thiserror 2.0.20 |
| I4 | Tastemaker passes on the crate | `(cd crates/ryo && tm check)` | with the tree-built tm: no finding under crates/domain/idiomatic-sh-ryo-table |
| I5 | no old name or forbidden word remains in the crate tree | see I5 below | prints nothing |
| I6 | the command's check holds | see I6 below | prints 0 four times (G4; OUTDIR is the image folder the gate's `price-line-run.py REV OUTDIR ..` built, gate-nocopy.md step 1) |
| I7 | instructions within +0.2% of build 139 (gate G1) | see I7 below | prints no BREACH line: TOTAL and every non-std CRATE line at least 1% of build 139's total, ryo_table included, within +0.2% (G1; PRICE_COMPARE_TAG is the gate's price-line run tag) |
| I8 | allocator calls within +0.5% of build 139 (gate G3) | see I8 below | prints no BREACH line (G3: allocator calls no more than +0.5%) |
| I9 | findings identical to build 139 | `bash "$P/short-check.sh" "$PWD" --images "$OUTDIR"` | prints findings identical to build 139 on all 12 workloads |
| I10 | the crate bench runs at N and 4N | see I10 below | exits 0 and reports ns-per-element at N and 4N and growth-percent for all nine subjects |
| I13 | concrete store adapter microbenchmarks owned by .16 | `cargo bench --manifest-path "$ST" -p idiomatic-sh-ryo-store --bench performance -- --sample-count 3` | exits 0; factory and table operations emit both size measurements and growth-percent |
| I11 | the crate appears in every per-crate measure | see I11 below | every capture exits 0 and writes nonempty by-crate.json and observer receipts |
| I12 | the PROFILE item holds and no per-crate measure is missing | see I12 below | verifier exits 0 with no diagnostic |
| I14 | integrator checks the priced release, metered controls and default install after landing_nocopy | see I14 below | six successful G1–G6 receipts for this revision and run; readable symbol tables, plain METER absent, all metered controls exercised, sole installed CLI ryo |
| I15 | upgrade §6 index attribution after §§1–2 | see I15 below | both same-findings traces have positive call totals and Ir; price fastapi against 109,162 calls and 548,984,111 Ir, target about 391 M Ir and Python one-worker CPU beyond NF; record and explain remaining calls per §6.6 |

```bash
# I15: execute the published index attribution on the paired traces from gate-nocopy.md §8.1.
test -s "$C/upgrades.md" || exit 1
(
  set -eu -o pipefail
  cd "$P/.."
  export TAG="$PRICE_COMPARE_TAG"
  block=$(awk '/^### 6.3 /{section=1;next} section && /^### /{exit}
    section && /^```bash$/{code=1;next} code && /^```$/{exit} code{print}' "$C/upgrades.md")
  test -n "$block"
  bash -eu -o pipefail -c "$block"
)
# Exit 0 with nonempty index attribution and positive external call totals on both fastapi arms.
# I14: after running gate-nocopy.md §8 with REV, RUN and OUTDIR from that gate shell, check its receipts.
awk -F '\t' -v rev="$REV" -v run="$RUN" 'NF!=5 || $2!=0 || $3!=rev || $4!=run {exit 1}
  $1!=("G" NR) {exit 1} END {if (NR!=6) exit 1}' "$OUTDIR/nocopy.tsv"
# Exit 0 only for the six matching receipt rows. G4/G5 use the seven images and release CLI; G6 tests default install.
# I5: no old name or forbidden word remains in the crate tree.
if git grep -n -E 'pub struct (RowIndex|FactColumn|ColumnsView)\b|fn lend\(' -- crates/ryo/crates/domain/idiomatic-sh-ryo-table; then exit 1; else test "$?" -eq 1; fi
# I6: the command's check holds.
for i in tm vec vec_ts vec_rust; do
  symbols=$(nm --defined-only "$OUTDIR/$i") || exit 1
  test -n "$symbols" || exit 1
  if grep -Eq 'Crossings|CountingStore|dhat' <<< "$symbols"; then exit 1; fi
  echo 0
done
# I7: instructions within +0.2% of build 139 (gate G1).
for p in fastapi dagster hono ripgrep root; \
  do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 "$S"/price-root-split.py "$PRICE_COMPARE_TAG" || exit 1; \
  done
# I8: allocator calls within +0.5% of build 139 (gate G3).
for p in fastapi dagster hono ripgrep root; \
  do python3 "$S"/price-malloc-calls.py "$PRICE_COMPARE_TAG" $p || exit 1; done
# I10: the default package report prints all nine N/4N pairs.
cargo bench --manifest-path "$T" -p idiomatic-sh-ryo-table --bench performance -- --sample-count 3 || exit 1
# An optional --compare-growth checks a same-session reference. Permanent baseline storage
# and Asymptote registration require explicit approval.
# I11: collect independent build, crate bench, exercising workload and zero-file receipts.
test -d "$C" || exit 1
set -eu
CAP=$(mktemp -d)
benchmark-collector build-profile --out "$CAP/build"
# Exit 0: P39-binary-bytes on every linked image and P40-compile-s on the actual table compilation unit.
benchmark-collector profile crate:ryo_table --by-crate --observers all --out "$CAP/bench"
# Exit 0: ryo_table benchmark measures at N and 4N and the raw observer files.
for pair in vec:fastapi vec:dagster vec_ts:hono vec_rust:ripgrep tm:root; do
  img=${pair%:*}
  job=${pair#*:}
  # For image:tm, root selects the candidate SDK replay and zero-file its empty manifest.
  benchmark-collector profile "image:$img" "$job" --by-crate --observers all --out "$CAP/$job"
  # Exit 0: workload-specific by-crate.json and raw observer receipts.
  jq -e --arg t "image:$img" '.target==$t and (.kinds["P6-samples"].ryo_table |
    .unit=="samples" and (.value | type=="number" and .>0))' "$CAP/$job/by-crate.json" >/dev/null
  # Exit 0 only with a positive sample count attributed to ryo_table in this image.
  benchmark-collector profile "image:$img" zero-file --by-crate --observers all --out "$CAP/$job-zero"
  # Exit 0: P12-startup-ir for the matching image and zero-file request.
done
# I12: reconcile original source artifacts by library, workload, kind, target, components and unit.
python3 "$C/checks/profiling.py" static domain/table
# Exit 0, no diagnostics.
for job in fastapi dagster hono ripgrep root; do
  python3 "$C"/benchmarks/verify.py matrix-set "$CAP/build" "$CAP/bench" "$CAP/$job" "$CAP/$job-zero" ryo_table
  # Exit 0, no output. Reject missing rows, zero samples, wrong image/unit or empty raw evidence.
done
benchmark-collector profile image:vec_metered fastapi --by-crate --observers native --out "$CAP/metered"
# Exit 0 with original meter.txt and artifacts. Expect the table index-build point in the table library on an exercising workload.
python3 "$C/benchmarks/verify.py" meter "$CAP/metered"
# Exit 0, no output. Reconcile entered points per library and tool against the original meter and raw receipts.
```

Table scalar records and their reciprocal conversions live in `table/types.rs`.
Module functions in `table/service.rs` construct typed byte and literal values.
The row lookup's `IndexKey` conversions live in `row_lookup/types.rs`. Reciprocal From conversions preserve each representation and const
constructors serve static use on Count, Position, CellWord and NameText. Offset constructs NO_SPAN inside table.

For upgrades.md section 6, retain the dense/sparse builder from finish.rs:3854 in ryo_table::row_lookup::service::IndexBuilder::build.
After sections 1 and 2, count fastapi one-worker calls and instructions with the two commands in upgrades.md §6.3,
including positive call totals and the splitter’s full function attribution.
The reference is 109,162 calls and 548,984,111 instructions; the control costs about 391 M instructions. Gate Python
one-worker CPU beyond its noise floor and investigate any residual call excess before changing index code. Pair the
batched-key S1 path and the build 139 copy on fastapi and
dagster: equal findings including repeated left keys with unequal payloads, zero key copies outside store, G1 +0.2%,
per-cell floors and the 7.3% Tastemaker join gain. Dagster −0.294% is the observed spike, fastapi remains unproven.

Ordinary write takes all columns in one pool borrow. write_prefix takes only source.width() in one borrow.
Append copies that prefix; take and resize a pooled constant tail, or adopt a computed tail directly.
AnswerWrite::answer adopts each boxed typed row and its location. CountingPieces yields selected borrowed pieces in
order, including zero. same_rows checks original schema, size, ordered piece lengths/homes and shared storage before
values. Repeat admission reads the stored row count and width without materializing columns. each_key returns an owned sorted-distinct iterator for one
recursive batched probe.
Borrow<[CellWord]> supports allocation-free group hits and group emission. Constant primary equality still tests each
candidate in order until Hit. Only explicit false masks a payload. Pack resolves source paths/spellings in the
destination
transfer world, retaining raw NULL and refusing a missing destination absent id separately. Compact u32 ids snapshot
once per nonempty symbolic slot at bind. Retain the base by identity, intern only the new own suffix and clear it per
file.

## 6. If the work order is wrong

1. Stop on that item only.
2. Write the exact fix (file, line, replacement text) in `build-notes.md` beside this brief.
3. Carry on with the rest. The PM folds the fix into the contracts; never edit them yourself.

## 7. Do not

10. DO NOT:

| Rule |
|---|
| Add a public item or a method not on api.txt. |
| Share `Shape` behind anything but one `Arc`, or copy a column name or kind in `prepare`. |
| Give an interface method a default body. |
| Carry `From<Position>` or `From<ColumnNumber>` for usize (not on api.txt). |
| Copy a column out of the store anywhere, the keyed antijoin included: no owned cell list outside the fill. |
| Dispatch PackTables or StoreFactory through trait objects; their callers use generics. |
| Put a pool, a layout or `Vec<Vec<..>>` in the library (the test-only `CountingStore` keeps one `Vec<CellWord>` per column). |
| Keep an index's buffers in a thread-local or a static: the holder's `IndexSpare` holds them (`give_back`). |
| Give `InlineKey` a derived `Hash`: it hashes its cells as a `[u64]` slice, as build 139's. |
| Add a Cargo feature, import external test code, read the environment or add a mode argument. |
| Time, count or trace anything; import ryo_profile; build a kit or a tool inside the crate. |
| Remove a contract. |
| Touch any file outside this crate's folder, the files moves.tsv names and build-notes.md; never edit a contracts page. |

Decisions this build follows (DECISIONS.md 1.1, 1.2; spec.md section 10): logical words only, no layout in the
   interface; table is its own crate in domain. Decision 10: `write_filled` answers a `Filler`. The store validates it
   and bind_words installs the map once at the first eligible Symbol bind, and the store reads a filled Symbol
   column through
   `ryo_table::table::service::run_word`, as build 139's `fact_view` does. Decision 9: `PackTables::pack` takes the table, resolved origin and ordered column descriptors. Decision 8: prepared shapes share one Arc; transfer and receipt intern schemas by content. Decision
   13: execute writes typed rows through `write_answers`.
   Decision 14: a population's pieces are read in hand (`pieces`, `reach`, `find`). Decision 15: a keyed read
   borrows (`rows_of`) or stops at the first hit (`find`); `matching` fills a population's whole-key list. Decision 16:
   write_prefix gets the copied width and room from the source reader at open; column adopts each pooled constant or computed tail. Decision
   17: one `ColumnIndex` and one `InlineKey`, here, the index's buffers in the holder's `IndexSpare` (`keys`). Decision
   18: the reserved map shares through Rc; each slot owns compact ids. Decision 19: `population` checks provider
   agreement before prepared shape.
   `Tables::renumber` takes `FileRenumbering<'_>` and `WordRenumbering<'_>`.
