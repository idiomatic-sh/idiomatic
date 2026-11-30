# store: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.17 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.16 | the crate's build | open |

## 1. Purpose

The store owns the run's tables in memory. Where a table's cells sit and the pool its columns come from are one
concern, because the pool is a pool of columns. It is the one implementation of domain/table's contract
(`ryo_table::Tables`, `StoreFactory`, `TableRead`, `ColumnRead`, `TableWrite`, `TableFill`) and adds no contract of its
own beyond the column pool. It is its own crate so that a layout or pool change touches this crate only: execute,
cross-file and operators reach it through the table traits, generic over the store, and never see a column vector, a
pool or a word slice.

## 2. Scope

| In | Out |
|---|---|
| columnar tables, their size-class column pool and each worker's share of it | a file's tree: domain/tree (`FileTree`) |
| Copy readers and column cursors; one index per column, built on first use | a join's hash over several columns: operators' scratch |
| the packed forms that carry a file's tables out (`pack`, `renumber`, `population`) and the packed answer rows (`answers`) | measuring process memory (`MemoryPort`): inbound/lint |
| the lent-column translation of a filled Symbol column through the word cache | building the file's word map: execute (`WordMap`, handed in by `write_filled`) |
| retained tables (`write_retained`), not taken from the pool | a disk-spill store: not built |
| the injected column pool contract `ColumnPool` and its one implementation `ColumnPoolService` | row-number lists: operators' `FileBuffers` |

## 3. Definitions

| Term | Meaning |
|---|---|
| table | rows of cells in typed columns; a `WorkerTable` lives on the worker that made it |
| cell word | one cell's 64-bit value (`ryo_table::CellWord`) |
| column pool | build 139's thread-local, size-class pool of column vectors (32 MB, 20 classes, a list keeps at most 1/16) |
| share | the part of the pool budget one worker may hold: the total divided by the workers active in the job (`WorkerShare`) |
| filled table | a table a language writes column by column through `TableFill` (`take`, `column`); read with no copy |
| lent column | a filled Symbol column whose words are the file's own; translated once into the run's numbers through the word cache |
| packed table | the compact, sendable form of a table that leaves its worker (`PackedTable`: Send + Sync) |
| renumber | the coordinator's one re-numbering of a packed block's file and symbol cells (`FileRenumbering`, `WordRenumbering`) |
| population | every file's packed pieces read in place as one table |
| answer rows | the packed rows a rule reports for a file (`AnswerRows`) |
| `Instruments` | the measuring adapter `Stores::new` takes (domain/measure); `InstrumentsOff` in the product and gate images |
| build 139 | the frozen perf baseline, commit 2a207464c |
| M1, M3, M4, M5, M6, M13, M47 | mechanisms kept from build 139 (mechanisms.md), named in section 8 |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| table, measure | rustc-hash =2.1.3 | application/execute, application/project (cross-file), domain/operators (through `ryo_table`'s traits); edges/sdk and edges/cli build it | table (reads per cell through Copy readers) |

## 5. Contract

### 5.1 Use cases (what the crate offers)

None. The crate offers no use case of its own; it implements domain/table's contract. Its USE CASES section lists only
its point type (section 5.4).

### 5.2 Ports (what the crate needs or implements)

```rust
/// The store as domain/table's factory: the edge injects `Stores` at `new` into scan, cross-file and operators, which
/// open one worker store per job. `Stores` is Send + Sync + Clone; a clone shares the one run budget.
impl<P: ColumnPool, I: Instruments> StoreFactory for Stores<P, I> {
    /// The worker's store type.
    type Store = Store<P, I>;
    /// Opens a worker's store on its thread with its share of the pool (the workers active in the job). Never fails.
    /// Called once per job per worker.
    fn worker(&self, share: WorkerShare) -> Store<P, I>;
}

/// A worker's tables: its share of the pool, given back on drop. Not Send: tables live on the worker that made them.
impl<P: ColumnPool, I: Instruments> Tables for Store<P, I> {
    /// A table on this worker.
    type Table = WorkerTable<P, I>;
    /// A Copy reader over one table.
    type Reader<'t> = WorkerReader<'t, P, I>;
    /// A step's shared shape.
    type Prepared = PreparedShape;
    /// A table being written.
    type Writer = WorkerWriter<P, I>;
    /// The sendable form of a table.
    type Packed = PackedTable;
    /// The packed rows a rule reports.
    type Answers = AnswerRows;
    /// Shares a step's shape (names and kinds) by every table of the step; once per step.
    fn prepare(&mut self, shape: &Shape) -> PreparedShape;
    /// Starts a table whose columns come from the pool by size class, with the room the caller passes; once per table.
    fn write(&mut self, shape: &PreparedShape, room: RowCount) -> WorkerWriter<P, I>;
    /// Starts a table kept past its step: exact room, not pooled (build 139's `Table::retained`, seven sites).
    fn write_retained(&mut self, shape: &PreparedShape, room: RowCount) -> WorkerWriter<P, I>;
    /// Starts a filled table with the file's word map, so a lent Symbol column is translated once through the cache.
    fn write_filled(&mut self, shape: &PreparedShape, room: RowCount, words: &WordMap) -> WorkerWriter<P, I>;
    /// Lends a Copy reader over a table: a pointer copy that builds nothing.
    fn read<'t>(&self, table: &'t WorkerTable<P, I>) -> WorkerReader<'t, P, I>;
    /// Drops repeated rows; the same table back when no row repeats. Once per table.
    fn distinct(&mut self, table: WorkerTable<P, I>) -> WorkerTable<P, I>;
    /// Gives a table's columns back to this worker's pool. Once per table.
    fn release(&mut self, table: WorkerTable<P, I>);
    /// Packs a table into its sendable form (build 139's `World::carry`); once per file per crossing.
    fn pack(&mut self, table: &WorkerTable<P, I>) -> PackedTable;
    /// Re-numbers a packed block's file and symbol cells (build 139's `CarriedBlock::receive`); once per block at the
    /// coordinator.
    fn renumber(&mut self, packed: PackedTable, files: FileRenumbering<'_>, words: WordRenumbering<'_>)
        -> PackedTable;
    /// Reads every file's packed pieces as one table, in place; once per cross-file run.
    fn population(&mut self, pieces: &[&PackedTable]) -> WorkerTable<P, I>;
    /// Packs a located table into the answer rows lint decodes; once per rule per file.
    fn answers(&mut self, located: &WorkerTable<P, I>) -> AnswerRows;
}

/// Reads one table cell by cell; the store's one reader for computed and filled tables.
impl TableRead for WorkerReader<'_, P, I> {
    /// Answers the table's row count.
    fn rows(&self) -> RowCount;
    /// Answers a column's cell kind.
    fn kind(&self, column: ColumnNumber) -> CellKind;
    /// Answers one cell.
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord;
    /// Answers a Copy cursor over one column, matched once per column.
    fn column(&self, column: ColumnNumber) -> WorkerColumn<'_>;
    /// Fills `rows` with the rows whose cell equals `word`, through the column's index (built on first use, kept).
    fn matching(&self, column: ColumnNumber, word: CellWord, rows: &mut Vec<RowNumber>);
}
/// Reads a packed table in place, on any thread.
impl TableRead for PackedTable {}
/// Reads answer rows in place, on any thread.
impl TableRead for AnswerRows {}
/// Reads one column's cells.
impl ColumnRead for WorkerColumn<'_> {
    /// Answers the cell at a row.
    fn at(&self, row: RowNumber) -> CellWord;
}
/// Writes a computed table.
impl TableWrite for WorkerWriter<P, I> {
    /// Appends one row.
    fn row(&mut self, cells: &[CellWord]);
    /// Appends one column.
    fn column(&mut self, cells: &[CellWord]);
    /// Copies the chosen rows and columns of another table.
    fn gather(&mut self, from: &impl TableRead, rows: &[RowNumber], columns: &[ColumnNumber]);
    /// Appends every row of another table.
    fn append(&mut self, from: &impl TableRead);
    /// Answers the finished table.
    fn finish(self) -> WorkerTable<P, I>;
}
/// Lets a language fill a table column by column with no copy.
impl TableFill for WorkerWriter<P, I> {
    /// Answers the next spare column of this shape, cleared, room kept.
    fn take(&mut self) -> Vec<CellWord>;
    /// Adopts a filled column by value.
    fn column(&mut self, cells: Vec<CellWord>);
}

/// The one port this crate declares: the column pool, injected through `Stores::new` so a pool policy can be swapped.
pub trait ColumnPool: Clone + Send + Sync {
    /// Answers a cleared column with room for the rows asked, from its size class.
    fn take(&self, room: RowCount) -> Vec<CellWord>;
    /// Gives a column back to its size class, under the 1/16 cap and the worker's share.
    fn give(&self, column: Vec<CellWord>);
}
```

### 5.3 Factories (how an edge builds it)

```rust
/// Builds the run's store factory once; the pool and the measuring adapter are injected, never built here.
impl<P: ColumnPool, I: Instruments> Stores<P, I> {
    /// Takes the column pool and the measuring adapter; never fails. Called once per run by the SDK and the command line.
    pub fn new(pool: P, instruments: I) -> Stores<P, I>;
}
/// Build 139's thread-local size-class pool, the one `ColumnPool` the edges pass.
impl ColumnPoolService {
    /// Answers the zero-sized pool; its state is thread-local.
    pub fn new() -> Self;
}
```

### 5.4 Key types

```rust
/// The run's store factory: Send + Sync + Clone.
pub struct Stores<P, I>;
/// A worker's store: not Send; dropping it gives the share back.
pub struct Store<P, I>;
/// A step's shared shape: not Send.
pub struct PreparedShape;
/// A table on its worker: not Send; a clone shares, never copies cells; drop returns columns to the pool.
pub struct WorkerTable<P, I>;
/// A Copy reader: one pointer to the table.
pub struct WorkerReader<'t, P, I>;
/// A Copy column cursor.
pub struct WorkerColumn<'c>;
/// A table being written or filled.
pub struct WorkerWriter<P, I>;
/// A table's sendable form: Send + Sync, the one form that crosses the scheduler.
pub struct PackedTable;
/// The packed rows a rule reports for a file.
pub struct AnswerRows;
/// The crate's measuring points; each converts to its stable name (`store.<area>.<name>`).
pub enum StorePoint {
    /// `store.factory.worker`
    FactoryWorker,
    /// `store.tables.prepare`, per step
    TablesPrepare,
    /// `store.tables.write`
    TablesWrite,
    /// `store.tables.write_retained`
    TablesWriteRetained,
    /// `store.tables.write_filled`
    TablesWriteFilled,
    /// `store.tables.distinct`
    TablesDistinct,
    /// `store.tables.release`
    TablesRelease,
    /// `store.tables.pack`
    TablesPack,
    /// `store.tables.renumber`
    TablesRenumber,
    /// `store.tables.population`
    TablesPopulation,
    /// `store.tables.answers`
    TablesAnswers,
    /// `store.reader.translate`
    ReaderTranslate,
    /// `store.reader.index`
    ReaderIndex,
    /// `store.population.postings`
    PopulationPostings,
    /// `store.population.full`
    PopulationFull,
    /// `store.writer.column`
    WriterColumn,
    /// `store.writer.gather`
    WriterGather,
    /// `store.writer.append`
    WriterAppend,
    /// `store.writer.finish`
    WriterFinish,
    /// `store.fill.take`
    FillTake,
    /// `store.fill.column`
    FillColumn,
    /// `store.pool.take`; its rows out say pool hit or miss
    PoolTake,
}
/// Turns a point into the name the measuring adapter records.
impl From<StorePoint> for PointName;
```

Every field is private. No error type of its own: a shape the store cannot honour is refused at prep by the table
listing's `Shape::column_number`; nothing fails per cell or per row; running out of memory is the allocator's abort.
Crate-private: `ColumnIndex`, `Words`, `Population`, `CarriedBlock`, `KeptRoom`, `Poolable`.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-STORE-1 | No public signature MUST name a column vector, a pool or a word slice of the store's own; every type MUST be opaque. | test `the_layout_cannot_be_reached`; listing check |
| REQ-STORE-2 | A reader or column cursor MUST be a pointer copy, and reading a cell MUST build nothing. | tests `a_reader_and_a_column_are_copy`, `a_lent_column_is_translated_once_inside_the_store` |
| REQ-STORE-3 | A released or dropped table's columns MUST go back to that worker's pool, and a steady loop over files MUST allocate nothing after the first file. | tests `allocations_do_not_grow_with_rows_or_the_graph`, `keeps_tables` |
| REQ-STORE-4 | The pool MUST be split among the workers active in a job, and dropping a `Store` MUST give its share back. | test `a_store_takes_its_share_of_the_pool` |
| REQ-STORE-5 | Computed and filled tables MUST be read by the same reader, and a filled column MUST be adopted without a copy. | test `file_columns_match_owned_cells_in_the_executor_namespace` |
| REQ-STORE-6 | A table MUST leave its worker only packed, and MUST read back exactly the words written. | tests `every_packed_form_reads_back_the_word_written`, `packed_words_come_back_as_the_words_kept`, `stores_is_send_and_sync_and_worker_values_are_not_send` |

## 7. Behaviour

```gherkin
Feature: tables through the table contract

  Scenario: rows read back
    Given a Store from Stores::new(ColumnPoolService::new(), InstrumentsOff::new())
    When rows are appended to a written table and it is finished
    Then reading it gives back every row appended

  Scenario: a new file sees nothing of the last
    Given a worker that wrote and released the tables of one file
    When it writes the next file's tables
    Then no row of the earlier file is visible

  Scenario: an index is built once per column
    Given one table
    When matching is called twice on the same column
    Then the column's index is built once and kept with the table

  Scenario: a retained table takes no pooled column
    Given a step that keeps a table past its end
    When write_retained is called
    Then its columns come with exact room, not from the pool

Feature: memory recycled per worker

  Scenario: a steady loop allocates nothing after the first file
    Given a worker looping over files of the same shape
    When it reads, writes and releases each file's tables
    Then the allocation count after the first file does not grow with rows or the graph

  Scenario: a fair share of the pool
    Given stores opened with two active workers
    When each fills its tables
    Then each keeps at most half of the pool total
    And dropping a Store gives its share back

  Scenario: the injected pool is used
    Given Stores::new over a counting ColumnPool
    When a table is written and released
    Then the pool counts one take and one give per column

Feature: packed tables

  Scenario Outline: every packed form reads back
    Given a column whose words pack as <form>
    When the table is packed and read
    Then every word reads back exactly as written

    Examples:
      | form     |
      | Constant |
      | Sequence |
      | Byte     |
      | Short    |
      | Int      |
      | Full     |
      | Stored   |

  Scenario: renumber maps file and symbol cells
    Given a packed block and the coordinator's file and word renumbering maps
    When renumber is called
    Then file and symbol cells take their new numbers and every other cell is unchanged

  Scenario: a population reads in place
    Given packed pieces from several files
    When population is called
    Then they read as one table with no copy of their words

  Scenario: answer rows
    Given a located table for one rule and one file
    When answers is called
    Then each kept row's cells and places read back from the AnswerRows

Feature: filled tables and the word cache

  Scenario: a lent column is translated once
    Given a filled table written by write_filled with the file's WordMap
    When column then at is called on every row, twice
    Then the translation into the run's numbers runs at most once

  Scenario: thread bounds
    Given the store's types
    Then Stores and PackedTable are Send + Sync
    And Store, WorkerTable, WorkerReader and WorkerWriter are not Send

Feature: measuring points

  Scenario: every point entered and left
    Given Stores built with RecordingInstruments
    When the crate's fixture work runs
    Then every StorePoint is entered and every enter is left
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| row 9: keep switch and retention eviction removed (19.00 to 16.61 s; 1,747.6 to 1,478.5 MiB) | the memory budget enters only at the worker's store | `StoreFactory::worker(WorkerShare)` |
| row 18: packed answer rows (dagster peak 1,845.1 to 1,510.0 MiB; retained 329,091,157 to 58,324,039 bytes) | packed_words, packed_table (`pack`), carried_block (`renumber`), answer_rows (`answers`) | `Tables::{pack, renumber, answers}`, `PackedTable`, `AnswerRows` |
| row 22: one index per column per table (set-ups 557,238 to 24,973; -5.645 CPU-s) | column_index, built on the first `matching`, kept in the table's shared inner | `WorkerReader::matching` |
| row 23: shared project populations (132.153 to 120.127 CPU-s; 9,487.7 to 1,874.2 MiB) | population: packed pieces read as one table in place | `Tables::population(&[&PackedTable])` |
| row 25: filled columns read in place (django start-up 166.1 to 77.6 ms; fastapi 0.97 to 0.86 CPU-s) | the language fills the `WorkerWriter`; `finish()` gives a table read with no copy | `TableFill::{take, column}`, `WorkerWriter::finish` |
| row 32: row-id lists borrow the index (cold-list django 2.144 to 0.961 s) | column_index rows handed out by key | `TableRead::matching` |
| row 37: size-class pool, 32 MB, 1/16 cap (jemalloc -14 to -17%; second-half allocations -67 to -73%) | column_pool (`ColumnPoolService`); `release` and drop return columns to the worker's pools | `ColumnPool`, `Stores::new(P, I)`, `Tables::release` |
| row 39: text cells to symbol ids through a word cache (django 16.29 to 13.93 CPU-s; `native_get` 229.2 M to 12.5 M calls) | worker_reader: the lent column's one-pass translation, cached in the filled table | `Tables::write_filled(.., &WordMap)`, `WorkerColumn::at` |
| row 54: share per active worker (ten workers, peak down 7 to 10%) | store: the share set on the job's thread, restored on drop | `StoreFactory::worker(WorkerShare)` |

| Mechanism it must not change | Why |
|---|---|
| M1: `AnswerRows` with `answers` (build 139's `Reported.rows`) | row 18 |
| M3: `pack` is build 139's `World::carry` | row 18 |
| M4: no `lend`; `renumber` is build 139's `CarriedBlock::receive`, once per block at the coordinator | row 18 |
| M5: `Population` read in place | row 23 |
| M6: no `column_into`; the keyed antijoin reads its keys by cursor | no column copies |
| M13: the lent-column translation through the word cache stays in the store | row 39 |
| M47: `write_retained` is build 139's `Table::retained`, called at its seven sites | two table lifetimes, never a flag |
| the pool policy: POOL_CELLS, CLASSES, the 1/16 cap, thread-local pools | row 37 |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| instructions in `ryo_store` and the total (G1), with pack, renumber, population and answers in the same image | measured beside the new tree on fastapi, dagster, hono, ripgrep, root | +0.2% or less (or `ryo_store` below the 1% floor) |
| allocator calls (G3) | same five | +0.5% or less |
| peak memory, one worker (G2) | dagster 419.3 MiB, Django 386.1, pandas 361.3, fastapi 240.0, each NF 0.00% | `median(new) <= median(b139) x (1 + NF)` |
| peak memory, ten workers (G2) | dagster 1,492.5 MiB (NF 0.19%), Django 1,411.6 (1.18%), fastapi 704.8 (0.52%) | same rule |
| row 18 held on dagster | peak 1,510.0 MiB; retained answer bytes 58,324,039 | no more than these (execute's P25 line measures it) |
| test-only and real-tool symbols (G4, G5) | 0 | 0 `profile_tools`, `RecordingInstruments`, `Crossings`, `CountingStore`, `CountingAllocator` |
| landing-gate lines for every point (section 9) | fastapi, dagster | +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff |
| expected improvement: reads behind the store | -0.068% fastapi, -0.294% dagster instructions | inside the noise, so shown in G1 only |
| expected improvement: no column copies | 119,471 `owned_column_into` calls and 2,007,200 copied cells on dagster go | dagster CPU b139 18.167 CPU-s, NF 0.75% |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `Stores::new` | `P: ColumnPool` (`ColumnPoolService`), `I: Instruments` | edges/sdk, edges/cli, once per run |
| `ColumnPoolService::new` | nothing (its state is thread-local, as build 139) | edges/sdk, edges/cli |
| `StoreFactory::worker` | `WorkerShare` (the workers active in the job) | execute's `ScanWorkers::open`, cross-file's jobs |

`Stores` is the `StoreFactory` the edge hands to execute's, cross-file's and operators' `new`. Generic over `P` and
`I`; no `dyn` anywhere.

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a scheduler or worker count | `WorkerShare` through `worker` |
| a memory reading | none: `MemoryPort` is inbound/lint's |
| the symbols dictionary | the file's `WordMap` through `write_filled` |
| a clock, a measuring adapter, a real tool | `I: Instruments` through `Stores::new` |
| a spill adapter, a global beyond the thread-local pool inside `ColumnPoolService` | none |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| the `crossings` test feature | the crossing test counts through `RecordingInstruments` over the store's own points; the crate has no cargo feature |
| build 139's keep switch (perf row 9) | the memory budget enters only at `StoreFactory::worker(WorkerShare)` |
| M6 `column_into` (the copying antijoin read) | the keyed antijoin reads by cursor |
| a retain flag on one write method | two methods: `write` and `write_retained` |

| Measuring point | Where | Rows in / out |
|---|---|---|
| `store.factory.worker` (`FactoryWorker`) | `Stores::worker`, per job per worker | no |
| `store.tables.prepare` (`TablesPrepare`), per step | `Store::prepare` | no |
| `store.tables.write`, `write_retained`, `write_filled`, `release` | per table | yes |
| `store.tables.distinct` | per set | yes |
| `store.tables.pack` | per file per crossing | yes |
| `store.tables.renumber` | per carried block | yes |
| `store.tables.population` | per cross-file run | yes |
| `store.tables.answers` | per rule per file | yes |
| `store.reader.translate`, `store.reader.index` | once per column | no |
| `store.population.postings`, `store.population.full` | once per population | no |
| `store.writer.column`, `gather`, `append`, `finish` | per set, per table | yes |
| `store.fill.take`, `store.fill.column` | per filled column | no |
| `store.pool.take` | per column taken; its rows out say pool hit or miss | yes |

Places with deliberately no point: the answer words behind their lock (per row); `Tables::read` (a pointer copy);
`WorkerReader::cell`, `kind`, `rows`, `column`; `WorkerColumn::at` (per cell); `WorkerReader::matching` and
`WorkerWriter::row` (per row); `ColumnPoolService::take` and `give` (per column, enclosed by `store.tables.write` and
`store.tables.release`).

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | is a file's tree the store's | no: domain/tree holds it; the store has no tree section and does not import relations | Made | one thing per crate |
| 2 | who measures process memory (`MemoryPort`) | inbound/lint, not the store | Accepted | the store owns one thing, tables |
| 3 | where the pools live | thread-local inside the store, as build 139's measured code; no disk-spill store; main's `KeptRoom` and `Poolable` kept as crate-internal concepts; the contract test takes the adapter as a parameter | Made | the measured code |
| 4 | the per-worker maker and the tree lines the table contract lacked | the tree is domain/tree's (`FileTree::writer`); the maker is the table's `StoreFactory`, which `Stores` implements, injected at `new` | Made | owner: dependency injection "makes testing so much easier" |
| 5 | translation of a language's file words | the store keeps build 139's translation: a lent Symbol column is translated into the run's numbers once per column through the word cache (`fact_view.rs`, `packet.rs:376-392`); the language keeps its `FileWords`; the store imports table and measure only | Made | owner: "take what we already learned and just put it into a sensible architecture" (M13; perf row 39) |
| 6 | the store importing scheduler's `WorkerCount` | not needed: `worker` takes the table's `WorkerShare` | Settled | no outbound-to-outbound import |
| 7 | the speed bar for every table line | instructions in this crate +0.2% or less on fastapi and dagster against build 139, with `pack`, `renumber`, `population` and `answers` in the same image; no `lend`, no `column_into` (variant C: -0.068% / -0.294%) | Measured | a gate check, not a choice |
| 8 | how a file's word map reaches the translation | execute builds the file's `ryo_table::WordMap` from the file's `Dictionary` and the worker's (`Dictionary::base`, `FrozenDictionary::same`, as `packet.rs:104-120`) and hands it once per file through `Tables::write_filled` (via `FileBuffers::write_filled`); answers' Symbol cells are then the run's words, decoded through `ScanScratch::symbols` | Accepted | the cache and its one-pass translation stay behind the cursor; nothing is copied out |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| a join's hash over several columns stays operators' scratch | domain/operators | only one column's index is behind `TableRead::matching` |
| no Asymptote lock yet for the fill into the store's writer (the fillers provider bench) | languages work order | registered there |
