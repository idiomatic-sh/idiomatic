# Build domain/table

BEAD: ryo-fmx3.1.13.23.5.4            WORKTREE: /workspaces/ryo-build/table
BRANCH: claude/ryo-tree-table            PR BASE: claude/ryo-tree-measure
CRATE: crates/ryo/crates/domain/idiomatic-sh-ryo-table      (package idiomatic-sh-ryo-table, library ryo_table)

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
   layout in any signature (no `cols`, `cells`, `Vec<Vec<..>>`). It has two contract concepts and no service: `tables/`
   (`Tables` with its handles `TableRead`, `ColumnRead`, `TableWrite`, `TableFill`, the cell and row words, `Shape`,
   `WordMap`, `ReservedWords`, `TableError`, `CarryNumbers`, `NO_SPAN`) and `store_factory/` (`StoreFactory`,
   `WorkerShare`), and two values moved whole from build 139 that the store and operators share: `column_index/`
   (`ColumnIndex` with `key_of`, `IndexSpare` with `keys`, `IndexKey`) and `inline_key/` (`InlineKey`).
   outbound/store implements both; the edge injects Stores::new(pool, kit) into ScanEnv and CrossFileEnv. Each worker
   opens its
   store through FileBuffers::open(factory, share). Build 139's mechanisms move behind it unchanged: packed answer rows
   (`Answers`),
   the hand-over (`Packed`, `pack` handed the file, the retained ordinals and the hand-over's numbers, `renumber`),
   populations (`population` handed the step's shape), keyed reads that borrow (`rows_of`) or stop at the first hit
   (`find`), the validated fill and its first-bind snapshot, and `write_retained`. The crate imports no
   Ryo crate and takes no instruments: its contract calls are measured at the store's points.

| File | What it gives you |
|---|---|
| spec.md | what the crate is: contract, requirements, behaviour, decisions |
| api.txt | the exact public interface your built crate must equal |
| moves.tsv | every file or range to move, from where, and how it changes |
| tests.tsv | every test that must pass |
| sheet.md | the evidence: build 139 and main quotes, the Files list (section 5t) |
| ../../BUILD.md | the shared rules, the stubs (section 3 step 3), the lint settings, the PR stack |
| ../../upgrades.md | The speed upgrades this crate carries are in `upgrades.md` section 6; they are part of this build, not later. |

- Your dependencies are the generated stubs (BUILD.md section 3 step 3). This crate imports no Ryo crate; its one
  outside crate is rustc-hash =2.1.3 (`ReservedWords`' and `ColumnIndex`'s maps, build 139's `FxHashMap`).
  Dev-dependencies: dhat =0.3.3 (the allocation binary's counter, build 139's; ledger L2), divan =0.1.21 (build 139's
  workspace version). No Ryo crate, not even as a dev-dependency.

## 2. Success criteria

| ID | Criterion | Pass | Command | Who |
|---|---|---|---|---|
| S1 | Compiles clean | exits 0, no warning | `RUSTFLAGS=-Dwarnings cargo check --all-targets --all-features`; clippy `-D warnings` | Builder (item 9 BUILDER) |
| S2 | Public interface equals api.txt | prints nothing (204 public lines) | `cargo public-api` + `checks/listing-diff.py` | Builder (item 9 BUILDER) |
| S3 | Every tests.tsv test passes | all 48 rows pass, none ignored | nextest and doctests | Builder and Integrator (item 9) |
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
| S17 | Per-step seams | - | n/a: no point in this crate, so no landing-gate line | - |

Orientation only (the gate re-measures build 139): fastapi 2.19 CPU-s, dagster 19.89, Django 8.89, pandas 10.93, tm one
   worker
22.618, start-up 317.9 ms, peak 267.3 MiB on fastapi (gates.tsv:3; sheet.md section 8b).

## 3. Steps

1. CREATE THE CRATE
   Cargo.toml: package idiomatic-sh-ryo-table, lib ryo_table. `[dependencies]`: rustc-hash =2.1.3. `[dev-dependencies]`:
   dhat =0.3.3, divan =0.1.21. The manifest declares no features.
   `[[bench]] name = "performance", harness = false`. As its own workspace root in your worktree: an empty `[workspace]`
   table, build 139's lock beside it.
   The tree to create (sheet.md 5t):

   ```text
   idiomatic-sh-ryo-table/                # the crate folder
   ├── Cargo.toml                         # dependencies and bench target
   ├── README.md                          # the sheet's Owns sentence
   ├── LICENSE                            # symlink to ../../../../../LICENSE
   ├── benches/                           # the crate's bench
   │   └── performance.rs                 # divan: the values at N and 4N (item 6 BENCH)
   ├── tests/                             # the allocation test target, alone in its process
   │   ├── support/                      # private modules of the allocation test
   │   │   ├── reads.rs                   # private named checks run by allocations.rs
   │   │   ├── crossings.rs               # local read and write counters
   │   │   └── store.rs                   # local Tables and StoreFactory mock
   │   └── allocations.rs                 # dhat::Alloc as #[global_allocator]; set calls allocate per set
   └── src/                               # the crate's code
       ├── lib.rs                         # pub mod tables, store_factory, column_index, inline_key; `pub use`
       ├── column_index.rs                # mod index_key; pub mod value, types, index_spare; pub(crate) mod constants;
       │                                  # #[cfg(test)] mod value_test;
       ├── column_index/                  # one column's index, a value moved whole (ledger L34)
       │   ├── value.rs                   # ColumnIndex (build, from_keys, get, give_back, key_of)
       │   ├── value_test.rs              # the index's unit tests
       │   ├── types.rs                   # IndexKey
       │   ├── index_key.rs       # pub mod value;
       │   ├── index_key/value.rs # key representation and conversions
       │   ├── index_spare.rs             # pub mod value;
       │   ├── index_spare/               # the holder's kept index buffers, a value (ledger L71)
       │   │   └── value.rs               # IndexSpare (keys)
       │   └── constants.rs               # the kept buffers' caps and the dense bound, pub(crate)
       ├── inline_key.rs                  # pub mod value; pub(crate) mod constants; #[cfg(test)] mod value_test;
       ├── inline_key/                    # a row's key held inline, a value moved whole (ledger L35)
       │   ├── value.rs                   # InlineKey: of; PartialEq, Eq, Hash over the cells as `[u64]`
       │   ├── value_test.rs              # the key's unit tests
       │   └── constants.rs               # INLINE, the cells held inline, pub(crate)
       ├── store_factory.rs               # pub mod interface; pub mod types;
       ├── store_factory/                 # the per-worker store opener, a contract concept (no service.rs)
       │   ├── interface.rs               # StoreFactory
       │   └── types.rs                   # WorkerShare
       ├── tables.rs                      # pub mod interface, types, constants, errors, shape, word_map;
       │                                  # #[cfg(test)] mod errors_test;
       └── tables/                        # the store's contract, a contract concept (no service.rs)
           ├── interface.rs               # Tables, StoredRead, TableRead, ColumnRead, TableWrite, AnswerWrite, TableFill, CarryNumbers (no default bodies)
           ├── types.rs                   # ByteSpan, CellKind, CellWord, ColumnName, ColumnNumber, Count, FileRenumbering,
           │                              # Half, MatchedRows, NameText, Offset, Position, RowCount, RowHit,
           │                              # RowNumber, ShapeColumn, WordRenumbering
           ├── constants.rs               # NO_SPAN (ledger L12)
           ├── errors.rs                  # TableError: its ten refusals, Display with build 139's texts, Error
           ├── errors_test.rs             # each_refusal_prints_its_text
           ├── shape.rs                   # pub mod value; #[cfg(test)] mod value_test;
           ├── shape/                     # the step's column list, a value
           │   ├── value.rs               # Shape: one Arc<[ShapeColumn]>; From, columns, column_number
           │   └── value_test.rs          # the shape's unit tests
           ├── half.rs  # pub mod value;
           ├── half/value.rs  # representation, conversions and const construction
           ├── name_text.rs  # pub mod value;
           ├── name_text/value.rs  # representation, conversions and const construction
           ├── offset.rs  # pub mod value;
           ├── offset/value.rs  # representation, conversions and const construction
           ├── position.rs  # pub mod value;
           ├── position/value.rs  # representation, conversions and const construction
           ├── cell_word.rs  # pub mod value;
           ├── column_name.rs      # pub mod value;
           ├── column_name/value.rs # owned spelling and conversions
           ├── cell_word/value.rs  # representation, conversions and const construction
           ├── column_number.rs  # pub mod value;
           ├── column_number/value.rs  # representation, conversions and const construction
           ├── count.rs  # pub mod value;
           ├── count/value.rs  # representation, conversions and const construction
           ├── row_count.rs  # pub mod value;
           ├── row_count/value.rs  # representation, conversions and const construction
           ├── row_number.rs  # pub mod value;
           ├── row_number/value.rs  # representation, conversions and const construction
           ├── word_map.rs                # pub mod value; #[cfg(test)] mod value_test;
           └── word_map/                  # the lent Symbol column's word map, a value
               ├── value.rs               # WordMap: per-slot compact ids
               ├── reserved_words.rs      # pub mod value;
               ├── reserved_words/        # reserved run ids
               │   └── value.rs           # ReservedWords: new, reserve
               └── value_test.rs          # the word map's unit tests
   ```

2. MOVE THE CODE (moves.tsv, 80 rows)
   Count per kind: path-only 2, signature 11, rewritten 46, restored-main 4, from-branch (claude/spike-table-port) 5,
   left-behind 12 (sum 80). T = crates/ryo/crates/domain/idiomatic-sh-ryo-table.

   | Concept | Source (rev:path:lines) | Destination | Kind | What changes |
   |---|---|---|---|---|
   | tables | d98af47df8:executor/src/finish/table_port.rs:24-77 | T/src/tables/interface.rs | from-branch | variant C traits rewritten to api.txt: `TablePort` -> `Tables`; `TableRead::Column` -> `Cursor`; no `column_into`; `Writer` gains `+ TableFill`; `write_prefix`, `Filler`, `write_filled`, `filled`, `raw`, `bind_words`, `bound`; `Packed`, `pack` (home, read columns, `CarryNumbers`), `renumber`, `write_retained`, `population(&Prepared, ..)` (refusing), `Pieces`, `pieces`, `reach` (a population's pieces in hand; the absent key reads every piece), `Answers`, `AnswerWriter`, `write_answers`; `TableRead::rows_of` and `find` beside `matching`; `TableWrite::column(Vec<CellWord>)`; `TableFill { take, column }`; `CarryNumbers { file, word }` |
   | tables | d98af47df8:table_port.rs:9-12 | scalar value.rs per moves.tsv; types.rs re-exports | from-branch | `RowNumber with private u32` (main's `RowIndex` renamed and narrowed) |
   | tables | d98af47df8:table_port.rs:14-16 | T/src/tables/column_name/value.rs | from-branch | opaque boxed spelling, String conversions and borrowed AsRef<str>; types.rs re-exports ColumnName |
   | tables | d98af47df8:table_port.rs:18-22 | T/src/tables/shape/value.rs | from-branch | `Shape` becomes a value: field private, one `Arc<[ShapeColumn]>`, so a derived `Clone` is a reference count and `Shape` is `Send + Sync`; `From<Vec<ShapeColumn>>`, `columns()`; `prepare` keeps a clone (decision 8; sheet.md section 7, the table spike) |
   | tables | 98fd2fdee9:executor/src/finish/table_store.rs:13-32 | T/tests/support/crossings.rs | from-branch | the CROSSED counters renamed per sheet 6e (`Crossings`: set-level, per cell, per column, `gathered_cells`); `copied_cells` and the `column_into` counters dropped |
   | tables | 2a207464c:executor/src/finish.rs:276-278 | T/src/tables/shape/value.rs | rewritten | `Table::col` becomes the public `Shape::column_number(&self, NameText) -> Result<ColumnNumber, TableError>`, the one name lookup operators' prep calls |
   | tables | 2a207464c:values/src/domain/rows/types.rs:5-7 | scalar value.rs per moves.tsv; types.rs re-exports | signature | RowCount with private usize |
   | tables | 2a207464c:relations/src/domain/relations/types.rs:23-25, 27-29, 53-55, 57-59, 218-233 | scalar value.rs per moves.tsv; types.rs re-exports | signature (4), path-only (CellKind in types.rs) | `Offset`, `Position` (its `From<Position> for usize` not carried), `Half`, `Count`, `CellKind` (six variants) |
   | tables | 2a207464c:relations/src/domain/terms/types.rs:82-84 | scalar value.rs per moves.tsv; types.rs re-exports | signature | NameText with private borrowed text |
   | tables | 2a207464c:language/src/domain/facts/types.rs:279-289 | scalar value.rs per moves.tsv; types.rs re-exports | rewritten | private CellWord; its doctest imports ryo_table::CellWord and constructs with From |
   | crate | 2a207464c:values/LICENSE | T/LICENSE | rewritten | symlink to ../../../../../LICENSE |
   | tables | 2a207464c:values/src/domain/rows/errors.rs | T/src/tables/errors.rs | signature | `RowsError` -> public `TableError`; `NoSuchColumn { name: ColumnName, shape: Shape }` plus the refusals of `filled`, `population`, `pack` and `CarryNumbers` (api.txt); hand-written `Display` (build 139's texts, spec.md 5.4) and `Error`, no `Copy` |
   | column_index | 2a207464c:executor/src/finish.rs:3787-3912 | T/src/column_index/value.rs | rewritten | build 139's `Index` moved whole as `ColumnIndex` (`build`, `from_keys`, `get` answering `MatchedRows`, an absent key the empty slice); `IX_SCRATCH`/`IX_KEPT` become `IndexSpare`'s fields (its own value); the `Drop` becomes `give_back`; `build_column` is the store's |
   | column_index | 2a207464c:executor/src/finish.rs:3914-3927 | T/src/column_index/value.rs | signature | `ColumnIndex::key_of(impl Iterator<Item = CellWord>) -> IndexKey` (ledger L71) |
   | column_index | new (from finish.rs:3794-3814) | T/src/column_index/index_spare/value.rs, T/src/column_index/index_spare.rs | rewritten (2 rows) | `IndexSpare` (Default, Debug), its own value; `keys(&mut self) -> Vec<IndexKey>`, the scratch key list cleared, as `IX_SCRATCH.with(take)` (finish.rs:3848) |
   | column_index | new | T/src/column_index/index_key/value.rs, constants.rs, value_test.rs, T/src/column_index.rs | rewritten | types.rs re-exports IndexKey; `IndexKey with private u64`; the caps (`IX_CELLS` and the rest), pub(crate); the unit tests; the module file |
   | inline_key | 2a207464c:executor/src/finish/inline_key.rs:1-54 | T/src/inline_key/value.rs | rewritten | `Key` as `InlineKey` (`of(&[CellWord])`), `PartialEq`, `Eq`, `Hash` over the cells as a `[u64]` slice, as build 139's; `List` stays operators' |
   | inline_key | new | T/src/inline_key/constants.rs, value_test.rs, T/src/inline_key.rs | rewritten (3 rows) | `INLINE` (4), pub(crate); the unit test; the module file |
   | tables | 2a207464c:relations/src/domain/relations/constants.rs:180-184 | T/src/tables/constants.rs | signature | `NO_SPAN: ByteSpan`, the absent span beside its type (relations re-exports it) |
   | tables | 2a207464c:values/src/domain/plan_parts/types.rs:52-54 | scalar value.rs per moves.tsv; types.rs re-exports | signature | `ColumnIndex(pub u32)` renamed `ColumnNumber`; its `From<ColumnIndex> for usize` (56-64) not carried |
   | tables | 2a207464c:relations/src/domain/relations/types.rs:166-173 | T/src/tables/types.rs | signature | `Span { start, end }` renamed `ByteSpan` |
   | tables | f4ae3bd802:values/src/domain/rows/service_test.rs | T/src/tables/shape/value_test.rs | restored-main | `a_column_past_the_row_is_refused` restated as a `Shape::column_number` refusal |
   | tables | f4ae3bd802:values/src/domain/rows/service_test.rs:16-22 | T/tests/support/reads.rs | restored-main | `the_cell_at_a_column_is_the_value_there` restated against `StoredRead::cell` |
   | tables | f4ae3bd802:operators/src/domain/distinct_rows/service_test.rs | T/tests/support/reads.rs | restored-main | its two rows restated against `Tables::distinct` |
   | crate | — | T/tests/allocations.rs | new | the binary that declares `dhat::Alloc` as its global allocator and runs its private checks over `CountingStore`, reading `dhat::HeapStats::get().total_blocks` (ledger L2) |
   | tables | new | T/src/tables/types.rs | rewritten (2 rows) | `ShapeColumn { pub name: ColumnName, pub kind: CellKind }`; `FileRenumbering<'a>`, `WordRenumbering<'a>` |
   | tables | new (from 2a207464c:executor/src/finish/fact_view.rs:176-214, moved by outbound/store) | T/tests/support/reads.rs | rewritten | `file_columns_match_owned_cells_in_the_executor_namespace` restated |
   | tables | new | T/tests/support/reads.rs | new | Private named cases on the local store, called by tests/allocations.rs. |
   | tables | new | T/tests/support/store.rs | rewritten | `CountingStore` (Send + Sync, one `Vec<CellWord>` per column, test-only; CountingPieces borrows zero or more selected pieces): implements `Tables` and `StoreFactory`, counts into atomics read as `Crossings`; `CountingTable`, `CountingReader`, `CountingColumn`, `CountingWriter` are private test types |
   | tables | new | T/src/tables.rs, T/src/tables/shape.rs | rewritten | module files, as in item 1 |
   | store_factory | new | T/src/store_factory/interface.rs | rewritten | `StoreFactory: Sync { type Store: Tables; fn worker(&self, WorkerShare) -> Self::Store }`; the share it divides is build 139's `PoolBudget::for_workers` (finish.rs:170-184), which stays the store's |
   | store_factory | new | T/src/store_factory/types.rs | rewritten | `WorkerShare(pub Count)` |
   | store_factory | new | T/src/store_factory.rs | rewritten | module file |
   | crate | new | T/src/lib.rs, T/Cargo.toml, T/README.md | rewritten (3 rows) | mod lines and flat `pub use`; manifest as item 1; the Owns sentence |
   | bench | new | T/benches/performance.rs | rewritten | divan: `shape/from`, `shape/columns`, `shape/clone`, `word_map/new`, `word_map/own`, `word_map/run_word`, `column_index/build`, `column_index/get`, `inline_key/of` at N and 4N columns, words or rows |
   | tables | new | T/src/tables/word_map.rs | rewritten | module file: `pub mod reserved_words; pub mod value; #[cfg(test)] mod value_test;` |
   | tables | packet.rs:103-120 | T/src/tables/word_map/value.rs | rewritten | WordMap snapshots base and own u32 ids for the first nonempty symbolic bind per slot; run_word uses indexed, reserved, then absent fallback. |
   | tables | reader.rs:30-49 | T/src/tables/word_map/reserved_words.rs and reserved_words/value.rs | rewritten | ReservedWords shares the private reserved u32 map through Rc and holds the absent id. |
   | tables | new | T/src/tables/errors_test.rs | rewritten | Display cases for all ten variants. |
   | tables | new | T/src/tables/word_map/value_test.rs | rewritten | `a_word_map_answers_base_own_reserved_and_absent_words` |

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
   PORTS: `Tables` (`Table: Clone`, `Reader<'t>: TableRead + Copy`, `Prepared`, `Writer: TableWrite +
   TableFill`, `Filler: TableFill`, `Packed` and `Answers: StoredRead + Send + Sync + 'static`; `prepare`, `read`,
   `write`, `write_prefix`, `write_retained`, `write_filled`, `filled`, `Validated`, `raw`, `bind_words`, `bound`,
   `DistinctKeys`, `each_key`, `same_rows`, `cells`, `distinct`, `release`, `pack`, `renumber`, `population`,
   `Pieces`, `pieces`, `reach`, `AnswerWriter`, `write_answers`); `KeyReach` (two variants); `TableRead` (`Cursor<'c>`,
   `column`, `matching`, `rows_of`, `find`); `StoredRead` (`width`, `kind`, `rows`, `cell`); `MatchedRows`,
   `RowHit`; `ColumnRead: Copy` (`at`);
   AnswerWrite adopts the boxed payload and AnswerLocation for each kept row.
   `TableWrite` (`Table`, `row`, `column`, `gather`, `append`, `finish`); `TableFill` (`column`, `take`); `CarryNumbers`
   (`file`, `word`); `StoreFactory: Sync` (`Store`, `worker`); `WorkerShare`; `WordMap` (`new`, `own`, `run_word`);
   `ReservedWords` (`new`, `reserve`); `Shape` (derived `Clone`, `From<Vec<ShapeColumn>>`, `columns`,
   `column_number`); `TableError` (ten variants, `Display`, `Error`); `CellKind` (six variants); `CellWord`,
   `ColumnName`, `ColumnNumber`, `Count`, `RowCount`, `RowNumber`, `ShapeColumn`; `ColumnIndex` (`build`,
   `from_keys`, `get`, `give_back`, `key_of`), `IndexSpare` (`keys`), `IndexKey`; `InlineKey` (`of`, `PartialEq`,
   `Eq`, `Hash`); the root re-exports.
   FACTORIES: none. The library exports production code only.
   Must NOT be public: `Tables::lend` and `TableRead::column_into` (removed); no `From<Position>` or
   `From<ColumnNumber>`
   for usize; no `RowIndex`, `FactColumn`, `ColumnsView`.

4. WIRE ITS DEPENDENCIES (no flags)
   a) Constructors and factories:

   | Constructor / factory | What it is handed | Who calls it |
   |---|---|---|
   | none in this crate | - | the store is built by an edge (`ryo_store`'s `Stores::new`, which takes pool and kit) and handed to callers as `F: StoreFactory` at their `new` |
   | `StoreFactory::worker(&self, WorkerShare)` (contract) | the job's active workers | execute (`ScanEnv::Stores`), project (`CrossFileUseCaseImpl<E: CrossFileEnv>`), operators (`FileBuffers::open`), once per job per worker |
   | `ReservedWords::new(CellWord)` (value) | the run's absent word, then `reserve` per reserved word | execute, once per run (build 139's `public_words`) |
   | `WordMap::new(WordRenumbering, ReservedWords)` (value) | the base words' run numbers and the reserved words | execute, first nonempty symbolic bind per slot; intern the new suffix and snapshot compact ids; moved into the slot by `bind_words` |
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
   d) Measuring: executable values run within measured caller boundaries. Every contract call is measured by its
   implementer
         at the
      store's `StorePoint`s. Deliberately no point at the per-cell, per-row and per-token calls listed under NOT
         MEASURED AT A
      POINT below; they are measured out of process by crate. Item 6 PROFILE is the form checks/profiling.py reads.

5. WRITE THE TESTS (tests.tsv, 48 rows)
   All 48 rows belong to table: 4 restated tests and 44 new tests. 23 of them are the contract's checks, built in the
   checks crate (item 5b); the rest run in this crate.

   | Proves | Tests | File |
   |---|---|---|
   | main's cases, restated | `the_cell_at_a_column_is_the_value_there`, `a_repeated_row_is_kept_once_the_first_in_place`, `rows_without_repeats_are_kept_as_they_are` | the checks crate's src/lib.rs |
   | main's refusal, restated | `a_column_past_the_row_is_refused` (`TableError::NoSuchColumn { name, shape }`) | src/tables/shape/value_test.rs |
   | the refusal texts | `each_refusal_prints_its_text` (build 139's texts) | src/tables/errors_test.rs |
   | the moved index and row key | `an_index_answers_each_keys_rows_in_row_order`, `a_given_back_index_lends_its_buffers_to_the_next`; `an_inline_key_compares_and_hashes_as_its_cells` | src/column_index/value_test.rs; src/inline_key/value_test.rs |
   | the shared shape | `a_shape_is_send_and_sync` (const assertion), `a_cloned_shape_shares_its_columns` | src/tables/shape/value_test.rs |
   | prepare copies no column | `prepare_allocates_the_same_for_two_and_two_hundred_columns` | tests/support/reads.rs |
   | fills | `a_filled_symbol_cell_reads_as_its_run_word`, `a_fill_of_the_wrong_shape_is_refused` | the checks crate's src/lib.rs |
   | warm write and release | `write_release_allocations_are_equal_at_n_and_4n` (equal calls at 1,000 and 4,000 rows, plus the 100,000-row stress case) | tests/allocations.rs |
   | build 139's agreement case | `file_columns_match_owned_cells_in_the_executor_namespace` | tests/support/reads.rs |
   | hot data stays in the store (NOCOPY, sheet 6e) | `a_reader_and_a_cursor_are_copy` (const assertion; compile_fail doctest: a reader holding a Vec fails E0204), `reading_n_cells_allocates_nothing` (N = 1,000 and 100,000; filled columns Number, Span, Flag), `a_cloned_table_shares_its_cells`, `a_fill_reuses_its_spare`, `a_filled_node_or_symbol_column_is_translated_once`, `set_calls_allocate_per_set_not_per_cell` | tests/support/reads.rs |
   | local allocation checks | `local_table_allocation_checks` (under `dhat::Alloc`), `crossings_count_each_call_once` | tests/allocations.rs |
   | set calls by cursor; keyed reads | `gather_appends_rows_by_cursor`, `append_adds_every_row_of_a_reader`, `a_writer_carries_columns_then_takes_whole_columns`, `matching_lists_the_rows_of_one_key`, `rows_of_borrows_the_rows_of_one_key`, `find_stops_at_the_first_hit` | the checks crate's src/lib.rs |
   | build 139's moved mechanisms | `a_packed_table_reads_as_its_table`, `renumber_maps_file_and_symbol_cells`, `population_reads_its_pieces_in_file_order`, `population_refuses_a_piece_of_another_shape`, `a_key_reads_only_its_files_pieces`, `answers_read_as_the_located_table`, `a_retained_table_reads_as_written` | the checks crate's src/lib.rs |
   | the population's construction cost on the local store | `a_population_reads_its_pieces_in_file_order` | tests/support/reads.rs |
   | worker slot, allocation and reads | `validated_slot_binds_once`, `retention_charge_saturates`, `constant_extend_reuses_room`, `fact_reads_stay_borrowed` | tests/support/reads.rs |
   | batched probes, population equality | `keys_survive_one_batched_probe`, `population_equality_compares_piece_content` | the checks crate's src/lib.rs |
   | the word map | `a_word_map_answers_base_own_reserved_and_absent_words` (base, own and reserved words read as their run words; NO_SYMBOL as the absent word) | src/tables/word_map/value_test.rs |
   | the store factory | `worker_handles_keep_separate_tables` (`WorkerShare(Count::from(1))` and `(Count::from(4))`) | the checks crate's src/lib.rs |
   | the carry numbers | `file_reuses_or_assigns_an_id`, `word_propagates_a_refusal` | the checks crate's src/lib.rs |
   | the layout is unreachable | `the_layout_cannot_be_reached` (compile_fail doctest) | src/tables/interface.rs |

5b. BUILD THE CHECKS CRATE (spec 5.5)
   Path `crates/ryo/crates/domain/idiomatic-sh-ryo-table-test` (`crates/domain/idiomatic-sh-ryo-table-test`), package
   idiomatic-sh-ryo-table-test, lib `ryo_table_test`, `publish = false`, `[dependencies]` idiomatic-sh-ryo-table only,
   no features. It exports one `pub fn` per check of spec 5.5's promises table, generic over its trait, and the
   macros `ryo_table_test::tables_cases!(<make>)` (`<make>` builds a `Tables` store),
   `ryo_table_test::store_factory_cases!(<make>)` (`<make>` builds a `StoreFactory`) and
   `ryo_table_test::carry_numbers_cases!(<make>)` (`<make>` builds a `CarryNumbers`), each expanding to one `#[test]`
   per check. It exports no fake, mock or helper, builds its inputs and expected answers itself and checks promises
   only, never layout or speed. This crate does not implement its own traits, so it runs no `_cases!` call.

6. PROFILE
   TAKES INSTRUMENTS: none: value methods execute inside the caller’s measured boundary; every point of the table
      contract
         is placed by its implementer inside `ryo_store`, named by `StorePoint`.
   POINTS: none (no point of its own; see TAKES INSTRUMENTS)
   NOT MEASURED AT A POINT: each place below is per cell, per row or per token; measured out of process by crate
      `Tables::read` (a reader is a pointer copy): per-table
      `StoredRead::cell`: per-cell
      `ColumnRead::at`: per-cell
      `StoredRead::kind`, `StoredRead::rows`: per-table or column
      `TableRead::column` (the cursor): per-column
      `TableRead::matching`: per-key
      `TableRead::rows_of`, `TableRead::find` (one key): per-key
      `ColumnIndex::get` (one key), `InlineKey::of` (one row): per-row
      `AnswerWrite::answer`: per kept row under answer publication
      `CarryNumbers::file`: per home and mapped File cell under pack
      `CarryNumbers::word`: per mapped Symbol cell under pack
      `TableWrite::row`: per-row
      `WordMap::own` (one file word): per-token
      `WordMap::run_word` (one cell's word): per-token
      `ReservedWords::reserve` (one reserved word): per-token
   SWAPPABLE PARTS: the store as a whole (columnar, packed): already injected as `StoreFactory` at `new`; a second store
      is a
         second `StoreFactory` at the edge
   OWNS: none (the `Crossings` counters stay test-only)
   BENCH: benches/performance.rs (divan, harness = false) through the crate's public values: `shape/from`,
      `shape/columns`, `shape/clone`,
         `word_map/new`, `word_map/own`, `word_map/run_word`, `column_index/build`, `column_index/get`,
         `inline_key/of`, each at N and 4N columns, words or rows, printing
         ns-per-element, ns-per-element-4n,
         growth-percent; the contract's calls (`tables/*`, `store_factory/worker`) are benched by the store's bench
            through `Stores`
   LANDING GATE: none (no per-step point)
   MAY IMPORT: no Ryo crate in [dependencies] (the crate takes no kit; rustc-hash only); dev only: dhat (the
      allocation binary's counter), divan
   DONE WHEN: I10, I11, I12, I13

7. HOLD THE PERFORMANCE
   No code of this crate carries a gain; the listing is what these rows depend on (sheet.md section 7; perf-gains.tsv):

   | Perf gain it carries (row, what it is) | Where it lives in this crate | What in the interface it depends on |
   |---|---|---|
   | 18: typed admission and packed answer rows (peak 1,845.1 -> 1,510.0 MiB; retained 329,091,157 -> 58,324,039 B) | tables/interface.rs | `Tables::Answers`, `write_answers` (M1); `Packed`, `pack`, `renumber` (M3, M4); one writer open per set, one boxed answer and location adopted per kept row |
   | 22: columns and indexes set up once per file | tables/interface.rs, column_index/value.rs | `rows_of` (the store keeps one column's `ColumnIndex` with the table, built on the first ask); `Shape` read, not copied |
   | 23: shared project populations | tables/interface.rs | `population(&Prepared, &[&Packed])`, pieces shared, never copied; `pieces`, `reach` and `find` hand kernels the pieces in hand (M5) |
   | 25: provider columns borrowed | tables/interface.rs | `TableFill::column(Vec<CellWord>)` by value: no copy per column |
   | 30: joins read base views | tables/interface.rs | `TableRead` `column` cursor and `rows_of`, no copy into the caller's buffer |
   | 32: row-id lists borrow the provider's index | tables/interface.rs | `rows_of(column, key)` borrows the index's rows; `find` stops at the first hit; `matching` fills only a population's whole-key list |
   | 37: per-worker pools | tables/interface.rs | `release`; `write(&Prepared, RowCount)` carries the room; `Table: Clone` keeps the pool inside the store |
   | 39: native reads as whole columns; text cells to run words through a word cache | tables/interface.rs, tables/word_map/value.rs | `TableRead::column` (a `Copy` cursor, one call per column), `TableFill::column`, `filled(Filler), bind_words(slot, make_map)`, `WordMap::run_word` |
   | 42: union and antijoin kernels prepared once per step | tables/interface.rs | generic `R: TableRead` with cursors; one `gather` into the step's `Prepared` shape; union is `append` plus `distinct` |
   | 43: select prepared once per plan node | tables/interface.rs | `filter` by cursor; one `gather`, one `distinct` per set |
   | 54: per-worker pool budget | store_factory/interface.rs | nothing here but `WorkerShare`: the share is the store's, the count the scheduler's |
   | spike C2 finding: `Shape` shared | tables/shape/value.rs | one `Arc`, `Clone` a reference count, `Send + Sync`, `prepare` keeps a clone (decision 8; REQ-TABLE-07; sheet.md section 7) |

   Mechanisms it must not change (mechanisms.md): M1 (packed answer rows), M3 and M4 (`pack` is `World::carry`, handed
   the file, retained ordinals and the mapper lent by FileHandover::numbers;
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
   | `benches/performance.rs` (divan; Asymptote `performance/table`) | `Shape` (`from`, `columns`, `clone`), `WordMap` (`new`, `own`, `run_word`), `ColumnIndex` (`build`, `get`) and `InlineKey::of` cost per column, word or row, flat from N to 4N | `cargo bench -p idiomatic-sh-ryo-table --bench performance -- --sample-count 3` | exits 0, three growth measures per bench | Integrator |
   | the store's bench through `Stores` | every contract call (`tables/*`, `store_factory/worker`) | outbound/store's brief | as that brief | Integrator |
   | allocation tests | reads allocate nothing; set calls allocate per set; fills reuse their spare | `cargo nextest run -p idiomatic-sh-ryo-table` | passes | Builder (stub-free), Integrator |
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
   | `idiomatic.arch/internal-package-allowlist` | for table, no Ryo dependency, not even a dev-dependency (tm-entries.md:85) |
   | `no-default-trait-methods` | workspace rule; includes table (tm-entries.md:297) |
   | `static-domain-interfaces` | workspace rule; `dyn` allowed only for `ryo_table::TableFill` (tm-entries.md:328) |
   | Cargo features | the table manifest declares none |
   | `no-cell-copies` | excludes this crate (tm-entries.md:390) |

## 4. Checklist

   C = the contracts folder; scripts run from C. Reasons and verifications from REVIEW-CHECKLIST.md.

   | Line | This crate's pass condition | How to verify | Who |
   |---|---|---|---|
   | A1 | api.txt sections | USE CASES, PORTS, FACTORIES, NO LONGER PUBLIC in order | Builder |
   | A2 | one trait per concept named for its directory | `Tables` in `tables/`, `StoreFactory` in `store_factory/` | Builder |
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
   | C1 | long-lived dependencies through `new` | no service; `StoreFactory` is what callers take at `new` | Builder |
   | C2 | no store in a method | `python3 checks/check-di.py` prints nothing for table | Builder |
   | C3 | methods take only what they act on | each call takes the table, shape or reader it acts on | Builder |
   | C4 | injected types generic | callers generic over `S: Tables`; no service here | Builder |
   | C5 | `dyn` only where crossed once | only `TableFill` (`static-domain-interfaces`) | Integrator |
   | C6 | only edges name concrete implementations | names none | Builder |
   | C7 | local implementation exercises the port | private CountingStore and local probe types | Builder |
   | D1 | spec matches namespace | `idiomatic.arch/domain` (tm-entries.md:26) | Integrator |
   | D2 | files are concept dir + primitive | `python3 checks/check-files.py` prints nothing for table; tree equals item 1 | Builder |
   | D3 | one trait per concept, no I/O | contract concepts declare their ports in interface.rs | Builder |
   | D4 | no long file, no catch-all name | sheet.md 5t tree | Builder |
   | D5 | imports only what directions allow | sheet IMPORTS none equals MAY IMPORT; `python3 checks/check-graph.py` | Builder |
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
   | H3 | self-contained tests | No Ryo dependencies, Cargo features or exported test helpers. | Builder |
   | H4 | every export serves a caller | Check sheet section 9 and the B2 listing comparison. | Builder |
   | I1 | no open choice; DONE WHEN commands | `python3 checks/check-workorders.py` prints nothing for table | Builder |
   | I2 | moves.tsv covers every file | `python3 checks/coverage.py` 0 failures | Builder |
   | I3 | tests carried or explained | 4 restated source tests and 40 new local tests | Builder |
   | I4 | DONE WHEN commands run as written | item 9 | Builder |
   | I5 | contracts compile together | `python3 checks/stub-workspace.py` + cargo check 0/0 | Builder |
   | J1 | quoted signatures match | `python3 checks/check-quotes.py` | Builder |
   | J2 | ledger complete | `python3 checks/check-ledger.py` | Builder |
   | J3 | summary matches the listing | spec.md section 5 against api.txt (`renumber` with `FileRenumbering`, `WordRenumbering`) | Builder |
   | K1 | dataflow.dot matches | StoreFactory, Tables, StoredRead, TableRead, ColumnRead, TableWrite, AnswerWrite, TableFill and CarryNumbers; project implements the private mapper (dataflow.dot:444,453–460; private cross_file body → CarryNumbers at :588) | Integrator |
   | K2 | dataflow.py passes | `python3 checks/dataflow.py` | Integrator |
   | K3 | probe type-checks | `cargo check -p idiomatic-sh-ryo-probe` 0/0 | Integrator |
   | K4 | fit of the moved code | compile fit.rs with the locked stub; run its behavioral cases on the real crate | Builder |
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
   | N7 | off-CPU per point | n/a: takes no kit; timed at the store's `StorePoint`s (profiling.md:242) | - |
   | N8 | call time per point | n/a: as N7 (profiling.md:243) | - |
   | N9 | latency per point | n/a: as N7 (profiling.md:244) | - |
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
   | N33 | rows in and out | n/a: makes no rows at a point | - |
   | N34 | outcomes | n/a: no outcome point; each `TableError` is counted at the caller's point that receives it (profiling.md:269) | - |
   | N35 | growth N and 4N | nine benches print the three growth measures | Integrator |
   | N36 | micro-bench covers public code | `Shape`, `WordMap`, `ColumnIndex`, `InlineKey` benched here (`ReservedWords` through `word_map/new`, `ColumnIndex::key_of` through `column_index/build`, `IndexSpare::keys` through `column_index/build`); the contract's calls by the store's bench | Builder writes, Integrator runs |
   | N37 | rule compile times | n/a: compiles no rules | - |
   | N38 | binary size by crate | build-profile P39 per linked image, verified against symbol sizes | Integrator |
   | N39 | compile time by crate | build-profile P40 for the table compilation unit, verified against Cargo timing | Integrator |
   | N40-N47 | each tool drives the crate's points | n/a: POINTS none (clock, allocations, counts, trace, instructions, samples, heap, hardware: eight lines) | - |
   | N48 | run counters | n/a: OWNS none, reads no run counter | - |
   | N49 | the kit in every service | n/a: no constructor | - |
   | N50 | typed points | n/a: POINTS none; no `PointName(` on the listing | - |
   | N51 | no point per cell/row/element/token | item 6 PROFILE NOT MEASURED AT A POINT, one line each | Builder |
   | N52 | swappable parts injected | the store as `StoreFactory` (spec.md section 9) | Builder |
   | N53 | only edges pick tools | no allocator counter of its own; the allocation binary uses `dhat` (ledger L2) | Builder |
   | N54 | zero cost off | composes nothing; G1 and G4–G6 in gate-nocopy.md §§8.1–8.6; I14 checks the receipts | Integrator |
   | N55 | per-step landing-gate line | n/a: no per-step point | - |
   | N56 | PROFILE item complete | `python3 checks/profiling.py static domain/table` prints nothing | Builder |
   | N57 | IMPORTS names measure | n/a: takes no kit; no measure dependency | - |
   | N58 | no withdrawn profiling design | profiling.py static | Builder |
   | N59 | appears in every per-crate measure | I11/I12 join build, bench, workload and zero-file receipts for ryo_table; reconcile raw evidence per §7 of REVIEW-CHECKLIST.md | Integrator |

The shape/columns benchmark resolves a name with column_number and borrows the resulting spelling. Word-map/new
seeds reserved identities. Column-index/build exercises keys, key_of and from_keys; get returns its index through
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

### Builder checks (in your worktree, against the stubs; these finish the bead)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B1 | the crate compiles with every warning as an error | see B1 below | exits 0 with no warning |
| B2 | the public interface equals api.txt | see B2 below | prints nothing (rustdoc JSON of the crate may stand in for the text) |
| B3 | every test that reaches no stub body passes | `cargo nextest run --manifest-path "$T" -p idiomatic-sh-ryo-table --no-fail-fast` | every test that reaches no generated stub body passes, none ignored; each test that fails panics at a stub's `todo!()` (a path under the stub workspace), and build-notes.md lists it by name as STUB-GAP. |
| B4 | the doc tests pass | `cargo test --manifest-path "$T" --doc -p idiomatic-sh-ryo-table --no-fail-fast` | every test that reaches no generated stub body passes, none ignored; each test that fails panics at a stub's `todo!()`, and build-notes.md lists it by name as STUB-GAP |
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
| I3 | the crate depends on exactly the listed crates | `cargo tree --manifest-path "$T" -p idiomatic-sh-ryo-table -e normal --depth 1` | lists rustc-hash 2.1.3 and no Ryo crate |
| I4 | Tastemaker passes on the crate | `(cd crates/ryo && tm check)` | with the tree-built tm: no finding under crates/domain/idiomatic-sh-ryo-table |
| I5 | no old name or forbidden word remains in the crate tree | see I5 below | prints nothing |
| I6 | the command's check holds | see I6 below | prints 0 four times (G4; OUTDIR is the image folder the gate's `price-line-run.py REV OUTDIR ..` built, gate-nocopy.md step 1) |
| I7 | instructions within +0.2% of build 139 (gate G1) | see I7 below | prints no BREACH line: TOTAL and every non-std CRATE line at least 1% of build 139's total, ryo_table included, within +0.2% (G1; PRICE_COMPARE_TAG is the gate's price-line run tag) |
| I8 | allocator calls within +0.5% of build 139 (gate G3) | see I8 below | prints no BREACH line (G3: allocator calls no more than +0.5%) |
| I9 | findings identical to build 139 | `bash "$P/short-check.sh" "$PWD" --images "$OUTDIR"` | prints findings identical to build 139 on all 12 workloads |
| I10 | the crate bench runs at N and 4N | see I10 below | exits 0; ns-per-element, ns-per-element-4n and growth-percent for every bench against both size references |
| I13 | adapter microbenchmarks | `cargo bench --manifest-path "$ST" -p idiomatic-sh-ryo-store --bench performance -- --sample-count 3` | exits 0; factory and table operations emit both size measurements and growth-percent |
| I11 | the crate appears in every per-crate measure | see I11 below | every capture exits 0 and writes nonempty by-crate.json and observer receipts |
| I12 | the PROFILE item holds and no per-crate measure is missing | see I12 below | verifier exits 0 with no diagnostic |
| I14 | integrator checks the priced release, metered controls and default install after landing_nocopy | see I14 below | six successful G1–G6 receipts for this revision and run; readable symbol tables, plain METER absent, all metered controls exercised, sole installed CLI ryo |
| I15 | upgrade §6 index attribution after §§1–2 | see I15 below | both same-findings traces have positive call totals and Ir; price fastapi against 109,162 calls and 548,984,111 Ir, target about 391 M Ir and Python one-worker CPU beyond NF; record and explain remaining calls per §6.6 |
| I16 | every `_cases!` macro passes for every implementer named in spec 5.5 | `cargo nextest run --manifest-path "$ST" -p idiomatic-sh-ryo-store` | exits 0 with the store's `tables_cases!` and `store_factory_cases!` tests passing, none ignored |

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
# I10: run the same operations and workers against the pinned benchmark reference and candidate manifests (§9.4).
for manifest in "$REFERENCE_MANIFEST" "$T"; do
  cargo bench --manifest-path "$manifest" -p idiomatic-sh-ryo-table --bench performance -- --sample-count 3 || exit 1
  # Exit 0; compare all nine named operations at each size against its performance/table lock reference.
done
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
# Exit 0 with original meter.txt and artifacts. Owned instrumentation points belong to store.
python3 "$C/benchmarks/verify.py" meter "$CAP/metered"
# Exit 0, no output. Reconcile entered points per library and tool against the original meter and raw receipts.
```

Each scalar occupies its own private value directory; types.rs re-exports its public name. In tables these are
half, name_text, offset, position, cell_word, column_name, column_number, count, row_count and row_number.
The index_key type belongs to column_index. Reciprocal From conversions preserve each representation and const
constructors serve static use on Count, Position, CellWord and NameText. Offset constructs NO_SPAN inside table.

For upgrades.md section 6, move ColumnIndex::from_keys from finish.rs:3854 with its existing dense/sparse builder.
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
values; cells saturates rows times max(width, 1). each_key returns an owned sorted-distinct iterator for one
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
| Dispatch CarryNumbers or StoreFactory through trait objects; their callers use generics. |
| Put a pool, a layout or `Vec<Vec<..>>` in the library (the test-only `CountingStore` keeps one `Vec<CellWord>` per column). |
| Keep an index's buffers in a thread-local or a static: the holder's `IndexSpare` holds them (`give_back`). |
| Give `InlineKey` a derived `Hash`: it hashes its cells as a `[u64]` slice, as build 139's. |
| Add a Cargo feature, import external test code, read the environment or add a mode argument. |
| Time, count or trace anything; import ryo_profile; build a kit or a tool inside the crate. |
| Remove a contract. |
| Touch any file outside this crate's folder, the checks crate's folder, the files moves.tsv names and build-notes.md; never edit a contracts page. |

Decisions this build follows (DECISIONS.md 1.1, 1.2; spec.md section 10): logical words only, no layout in the
   interface; table is its own crate in domain. Decision 10: `write_filled` answers a `Filler`. The store validates it
   and bind_words installs the map once at the first eligible Symbol bind, and the store reads a filled Symbol
   column through
   `WordMap::run_word`, as build 139's `fact_view` does. Decision 9: `pack` is handed the file, the retained ordinals
   and
   `CarryNumbers`. Decision 8: prepared shapes share one Arc; transfer and receipt intern schemas by content. Decision
   13: execute writes typed rows through `write_answers`.
   Decision 14: a population's pieces are read in hand (`pieces`, `reach`, `find`). Decision 15: a keyed read
   borrows (`rows_of`) or stops at the first hit (`find`); `matching` fills a population's whole-key list. Decision 16:
   write_prefix takes the copied width at open; column adopts each pooled constant or computed tail. Decision
   17: one `ColumnIndex` and one `InlineKey`, here, the index's buffers in the holder's `IndexSpare` (`keys`). Decision
   18: the reserved map shares through Rc; each slot owns compact ids. Decision 19: `population` checks provider
   agreement before prepared shape.
   `Tables::renumber` takes `FileRenumbering<'_>` and `WordRenumbering<'_>`.
