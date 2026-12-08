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
| Copy readers and column cursors; one `ryo_table::ColumnIndex` per column, built on first use and kept | the index type, its spare and `InlineKey`: domain/table; a join's index over several columns: operators |
| the packed forms that carry a file's tables out (`pack`, `renumber`, `population`) and the packed answer rows (`write_answers`) | measuring process memory (`MemoryPort`): inbound/lint |
| the translation of a filled Symbol column through the word cache | building the file's word map: execute (`WordMap`, installed by `bind_words`) |
| retained tables (`write_retained`), not taken from the pool | a disk-spill store: not built |
| the injected column pool contract `ColumnPool` and its one implementation `ColumnPoolService` | row-number lists: operators' `FileBuffers` |
| the packed answer rows' cells (`AnswerRows`) | typing a kept row and the answer words: execute; decoding them: inbound/lint |
| the carried table's per-column packing (`pack`) | the hand-over's file and word numbers: cross_file’s private WorkerTransfer |

## 3. Definitions

| Term | Meaning |
|---|---|
| table | rows of cells in typed columns; a `WorkerTable` lives on the worker that made it |
| cell word | one cell's 64-bit value (`ryo_table::CellWord`) |
| column pool | build 139's thread-local, size-class pool of column vectors (32 MB, 20 classes, no single column above 1/16 of the pool is kept) |
| share | the limit on new returns on this thread: the total divided by the workers active in the job, zero counting as one (`WorkerShare`) |
| filled table | a table a language writes column by column through the `WorkerFiller` (`take`, `column`), ended by `filled`; read with no copy |
| lent column | a filled Symbol or Node column whose words are the file's own: a Symbol cell reads base or own word, else reserved word, else the absent word (`ryo_table::table::service::run_word`); a Node cell drops its file half |
| packed table | the compact, sendable form of a table that leaves its worker (`PackedTable`: Send + Sync) |
| renumber | the coordinator's one re-numbering of a packed block's File cells, Node cells' file half, Symbol cells and home file (`FileRenumbering`, `WordRenumbering`) |
| population | every file's packed pieces read in place as one table |
| answer rows | the packed rows a rule reports for a file (`AnswerRows`) |
| `Instruments` | the measuring adapter `Stores::new` takes (domain/measure); `InstrumentsOff` in the product and gate images |
| build 139 | the frozen perf baseline, commit 2a207464c |
| piece block | a packed table as one worker store reads it: its packed columns and the postings made on its first probe, kept for the store's life |
| M1, M2, M3, M4, M5, M6, M13, M20, M22, M25, M47 | mechanisms kept from build 139 (mechanisms.md), named in section 8 |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| table, measure | rustc-hash =2.1.3 | application/execute, application/project (cross-file), domain/operators (through `ryo_table`'s traits), inbound/lint (reads `AnswerRows`), application/screen (reads through execute); edges/sdk and edges/cli build it | table (reads per cell through Copy readers) |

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
    /// Opens a worker's store on its thread with its share of the pool (`P::share`, the workers active in the job,
    /// zero counting as one); the store keeps the share's guard. Never fails. Called once per job per worker.
    fn worker(&self, share: WorkerShare) -> Store<P, I>;
}

/// The representation adapter adopts prepared column data. Transfer numbering belongs to cross_file.
impl<P: ColumnPool, I: Instruments> PackTables for Store<P, I> {
    type Table = WorkerTable<P, I>;
    type Packed = PackedTable;
    fn columns<'t>(&self, table: &'t Self::Table) -> impl TableColumns + Copy + 't + use<'t, P, I> where Self: 't;
    fn pack(&mut self, table: &Self::Table, origin: CellWord, columns: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>)
        -> Result<Self::Packed, TableError>;
}

/// A worker's tables: its share of the pool, restored when the store drops. Not Send: tables live on their worker.
impl<P: ColumnPool, I: Instruments> Tables for Store<P, I> {
    type Reader<'t> = WorkerReader<'t, P, I> where Self: 't;
    fn read<'t>(&self, table: &'t Self::Table) -> Self::Reader<'t> where Self: 't;
    /// A step's prepared shape: a clone of the shared `Shape` and the shape's spare columns.
    type Prepared = PreparedShape;
    /// A table being written.
    type Writer = WorkerWriter<P, I>;
    /// A language's fill being written.
    type Filler = WorkerFiller<P, I>;
    /// The packed rows a rule reports.
    type Answers = AnswerRows;
    /// A writer of the packed rows a rule reports.
    type AnswerWriter = AnswerRowsWriter;
    /// The pieces of a table a key can be in.
    type Pieces<'t> = WorkerPieces<'t, P, I> where Self: 't;
    /// Keeps a clone of the step's shape (a reference count) by every table of the step; once per step per worker.
    fn prepare(&mut self, shape: &Shape) -> PreparedShape;
    /// Opens the full shape in one batch.
    fn write(&mut self, shape: &PreparedShape, room: RowCount) -> WorkerWriter<P, I>;
    /// Opens only the source width so the writer can adopt external tails.
    fn write_prefix(&mut self, shape: &PreparedShape, source: &impl StoredRead) -> WorkerWriter<P, I>;
    /// Starts a table kept past its step: exact room, not pooled (build 139's `Table::retained`, seven sites).
    fn write_retained(&mut self, shape: &PreparedShape, room: RowCount) -> WorkerWriter<P, I>;
    /// Starts a language's fill over the shape's spare columns (build 139's `fill_into`, packet.rs:231-232).
    fn write_filled(&mut self, shape: &PreparedShape) -> WorkerFiller<P, I>;
    /// Owns a slot whose raw dimensions and words can be checked on each bind.
    type Validated = ValidatedFill<P, I>;
    /// Adopts after checking nonempty first-column width and every length, including empty-first fills.
    fn filled(&mut self, fill: WorkerFiller<P, I>) -> Result<Self::Validated, TableError>;
    /// Borrows original full-width words for ordered extent checks.
    fn raw<'t>(&self, slot: &'t Self::Validated) -> impl TableColumns + Copy + 't + use<'t, P, I> where Self: 't;
    /// Runs the maker only at the first eligible bind and moves its result into the shared slot.
    fn bind_words(&mut self, slot: &Self::Validated, make: impl FnOnce() -> WordMap);
    /// Publishes a shared translated view after all ordered bind checks succeed.
    fn bound(&self, slot: &Self::Validated) -> WorkerTable<P, I>;
    /// Reuses seen or sorted row indices and retains the first source row in input order.
    fn distinct(&mut self, table: WorkerTable<P, I>) -> WorkerTable<P, I>;
    /// Gives a table's columns back to this worker's pool in one `give` (a filled table's to its shape's spare); for a
    /// handle that is not the last, only drops the count (recycle.rs:123-132).
    fn release(&mut self, table: WorkerTable<P, I>);
    /// Re-numbers a packed block (build 139's `CarriedBlock::receive`) once per block at the coordinator: File cells
    /// and the file half of Node cells through `files`, Symbol cells through `words`, the null word kept, Span, Number
    /// and Flag unchanged. Empty home is zero without indexing files; otherwise remap home through files.
    fn renumber(&mut self, packed: PackedTable, files: FileRenumbering<'_>, words: WordRenumbering<'_>)
        -> PackedTable;
    /// Compare every provider shape to the first, including empty pieces. Retain both schemas on disagreement.
    /// Sum nonempty sizes with checked usize addition, then compare the established shape with the prepared step.
    /// No providers yield an empty table of the prepared shape with original schema absent.
    fn population(&mut self, shape: &PreparedShape, pieces: &[&PackedTable])
        -> Result<WorkerTable<P, I>, TableError>;
    /// Compares original schemas and ordered nonempty pieces by length, home, then shared storage or values.
    fn same_rows(&self, a: &Self::Table, b: &Self::Table) -> PopulationEquality;
    /// Keeps scratch alive through the final handle.
    type DistinctKeys = DistinctKeys;
    /// Visits unique keys in sorted order, using the column representation or reusable distinct scratch.
    fn each_key(&self, table: &Self::Table, column: ColumnNumber) -> DistinctKeys;
    /// Opens a rule's packed answer rows in one file; execute writes each kept row once, typed, as build 139's
    /// `typed` builds `Row.words` (answer.rs:293-340); `finish` answers the `AnswerRows` lint decodes.
    fn write_answers(&mut self, shape: &PreparedShape, room: RowCount) -> AnswerRowsWriter;
    /// The pieces a key of `column` can be in, each a reader of the population's shape, read in place: the key's
    /// file's pieces when `reach` answers `FilePieces` and the key is not the absent word, else every piece
    /// (population.rs:499, :519-525); a table that is not a population is its one piece.
    fn pieces<'t>(&self, table: &'t WorkerTable<P, I>, column: ColumnNumber, key: CellWord) -> WorkerPieces<'t, P, I>
        where Self: 't;
    /// `FilePieces` when a key of `column` names its file (build 139's `can_probe`, population.rs:468-488: a Node
    /// column, or a File column that every piece holds constant at that piece's own file or the null word, :483),
    /// else `EveryPiece`.
    fn reach(&self, table: &WorkerTable<P, I>, column: ColumnNumber) -> KeyReach;
}

/// Reads one table cell by cell; the store's one reader for computed, filled and population tables.
impl<P: ColumnPool, I: Instruments> StoredRead for WorkerReader<'_, P, I> {
    /// Reports actual source width, including when there are no rows.
    fn width(&self) -> Count;
    /// Answers the table's row count.
    fn rows(&self) -> RowCount;
    /// Answers a column's cell kind.
    fn kind(&self, column: ColumnNumber) -> CellKind;
    /// Answers one cell; on a population, from its whole form (`full()`, made once, as build 139's `make_` reads it).
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord;
}
/// Lends a cursor for a single column scan.
impl<P: ColumnPool, I: Instruments> TableColumns for WorkerReader<'_, P, I> {
    /// Borrows one column for repeated access.
    type Cursor<'c> = WorkerColumn<'c> where Self: 'c;
    /// Answers a Copy cursor over one column, matched once per column; on a population, over its whole form.
    fn column(&self, column: ColumnNumber) -> WorkerColumn<'_>;
}
/// Provides keyed lookups on bound tables.
impl<P: ColumnPool, I: Instruments> TableRead for WorkerReader<'_, P, I> {
    /// Replaces what `rows` holds with the rows whose cell equals `word`, through the column's index (built on first
    /// use, kept); on a population, build 139's `matching_rows` (global rows through the offsets,
    /// population.rs:449-459) when `reach` answers `FilePieces`, else the index over the whole form
    /// (select_kernel.rs:918-944).
    fn matching(&self, column: ColumnNumber, word: CellWord, rows: &mut Vec<RowNumber>);
    /// Borrows the rows whose cell equals `word` from the column's kept index (build 139's `Index::get`,
    /// finish.rs:3901-3911); on a population, the whole form's index.
    fn rows_of(&self, column: ColumnNumber, word: CellWord) -> MatchedRows<'_>;
    /// Walks the rows whose cell equals `word` and stops at the first the closure answers `Hit` for; on a piece,
    /// build 139's `ColumnBlock::find` over the piece block's postings (population.rs:288-338); on a population,
    /// `Population::find`.
    fn find(&self, column: ColumnNumber, word: CellWord, hit: impl FnMut(RowNumber) -> RowHit) -> RowHit;
}
/// Reads packed cells in place on the receiver.
impl StoredRead for PackedTable {
    /// Reports actual source width, including when there are no rows.
    fn width(&self) -> Count;
}
/// Reads answer payload and coordinates in place.
impl StoredRead for AnswerRows {
    /// Reports actual source width, including when there are no rows.
    fn width(&self) -> Count;
}
/// Reads one column's cells.
impl ColumnRead for WorkerColumn<'_> {
    /// Answers the cell at a row.
    fn at(&self, row: RowNumber) -> CellWord;
}
/// Copies a source prefix and adopts owned tails in order.
impl<P: ColumnPool, I: Instruments> TableWrite for WorkerWriter<P, I> {
    /// The table it finishes into.
    type Table = WorkerTable<P, I>;
    /// Appends one row.
    fn row(&mut self, cells: &[CellWord]);
    /// Adopts the supplied buffer directly into the next slot.
    fn column(&mut self, cells: Vec<CellWord>);
    /// Appends the chosen rows of the named columns of another table into the first columns, by one cursor per column.
    fn gather(&mut self, from: &impl TableColumns, rows: &[RowNumber], columns: &[ColumnNumber]);
    /// Copies precisely from.width() columns, retaining destination slots for computed tails.
    fn append(&mut self, from: &impl TableColumns);
    /// Answers the finished table.
    fn finish(self) -> WorkerTable<P, I>;
}
/// Lets a host or project fill write a computed table column by column with no copy.
impl<P: ColumnPool, I: Instruments> TableFill for WorkerWriter<P, I> {
    /// Acquires one cleared column for a caller that fills the next slot.
    fn take(&mut self) -> Vec<CellWord>;
    /// Adopts a filled column by value as the shape's next column.
    fn column(&mut self, cells: Vec<CellWord>);
}
/// Finishes a rule's published rows for cross-thread reading.
impl AnswerWrite for AnswerRowsWriter {
    type Table = AnswerRows;
    /// Keeps the words and their separate source location.
    fn answer(&mut self, words: Box<[CellWord]>, place: AnswerLocation);
    fn finish(self) -> Self::Table;
}
/// Gives an unfinished writer's columns back through `P::give` (build 139's `Drop for Table`, finish.rs:209-215).
impl<P: ColumnPool, I> Drop for WorkerWriter<P, I> {}
/// Lets a language fill a relation column by column with no copy.
impl<P: ColumnPool, I: Instruments> TableFill for WorkerFiller<P, I> {
    /// Answers the next spare column of this shape, cleared, room kept.
    fn take(&mut self) -> Vec<CellWord>;
    /// Adopts a filled column by value as the shape's next column.
    fn column(&mut self, cells: Vec<CellWord>);
}

/// The one port this crate declares: the column pool, injected through `Stores::new` so a pool policy can be swapped.
pub trait ColumnPool: Clone + Send + Sync {
    /// A worker's share while it is held; dropping it restores the share it replaced (build 139's `PoolBudget`).
    type Share;
    /// Sets this thread's share of the pool for one worker store (`PoolBudget::for_workers`); once per job per worker.
    fn share(&self, share: WorkerShare) -> Self::Share;
    /// A table's empty list of columns with room for `columns`, from the kept lists (`recycle::take_cols`).
    fn list(&self, columns: Count) -> PoolColumns;
    /// Appends `columns` columns, each cleared with room for the rows asked, from their size class, in one borrow of
    /// the pool (`with_rows`, finish.rs:231-235; one column for `push_const_col`, :253).
    fn take(&self, room: RowCount, columns: Count, into: &mut PoolColumns);
    /// A table's columns back in one borrow: each kept if within the 1/16 cap and the worker's share, else freed.
    fn give(&self, columns: PoolColumns);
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
impl<I: Instruments> ColumnPoolService<I> {
    /// Takes the kit that measures each pool operation once.
    pub fn new(kit: I) -> Self;
}
/// Thread-local share guard with private PhantomData<Rc<()>> to restore the creating thread's budget.
impl<I: Instruments> ColumnPool for ColumnPoolService<I> {
    /// Restores the thread's previous share when dropped.
    type Share = PoolShare;
}
```

### 5.4 Key types

```rust
/// The run's store factory: Send + Sync + Clone.
pub struct Stores<P, I>;
/// A worker's store: not Send; it holds its share's guard, so dropping it gives the share back.
pub struct Store<P: ColumnPool, I>;
/// A step's prepared shape: a clone of the shared `Shape` and the shape's spare columns; not Send.
pub struct PreparedShape;
/// A table on its worker: not Send; a clone shares, never copies cells; dropping the last handle gives its columns back
/// through `P::give` (a filled table's to its shape's spare).
pub struct WorkerTable<P: ColumnPool, I>;
/// A Copy reader: one pointer to the table.
pub struct WorkerReader<'t, P: ColumnPool, I>;
/// A Copy column cursor.
pub struct WorkerColumn<'c>;
/// A computed table being written; the bound lets its drop give the columns back (rustc E0367).
pub struct WorkerWriter<P: ColumnPool, I>;
/// A language's fill being written.
pub struct WorkerFiller<P, I>;
/// Shared validated columns, dimensions and once-installed map.
pub struct ValidatedFill<P: ColumnPool, I>;
/// Owned sorted traversal with independent position.
pub struct DistinctKeys;
/// A table's sendable form: Send + Sync; it holds the step's `Shape`, its rows, its home file and its packed columns.
pub struct PackedTable;
/// The packed rows a rule reports for a file: Send + Sync; each kept row as build 139's `Row` (answer.rs:101-105): its
/// words in one boxed slice and its place; read through `StoredRead`, the place is the last two Number columns of the
/// answer shape execute prepares.
pub struct AnswerRows;
/// A rule's packed answer rows being written.
pub struct AnswerRowsWriter;
/// The pieces of a table a key can be in, each a `WorkerReader`.
pub struct WorkerPieces<'t, P: ColumnPool, I>;
/// A table's list of columns, as the pool hands and takes it.
pub struct PoolColumns;
/// Moves batches between callers and donors without exposing their layout.
impl PoolColumns {
    /// Reserves only outer capacity.
    pub fn with_capacity(width: Count) -> Self;
    /// Takes cleared donor buffers from the end, reserving room and allocating missing buffers.
    pub fn take_from(&mut self, donor: &mut Self, room: RowCount, width: Count);
    /// Clears the batch and moves its buffers into donor order.
    pub(crate) fn recycle_into(self, donor: &mut Self);
}
/// `ColumnPoolService`'s share guard.
pub struct PoolShare;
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
    /// `store.pool.take`, once per batch of columns taken
    PoolTake,
    /// Measures store.pool.share once per call.
    PoolShare,
    /// Measures store.pool.list once per call.
    PoolList,
    /// Measures store.pool.give once per call.
    PoolGive,
    /// Measures store.tables.filled once per call.
    TablesFilled,
}
/// Turns a point into the name the measuring adapter records.
impl From<StorePoint> for PointName;
```

PoolColumns has private storage. The derives and the hand-written
`Clone`, `Copy` and `Drop` impls are api.txt's. No error type of its own: `filled`, `pack` and `population` refuse with
the table listing's `TableError` (section 7); nothing fails per cell or per row; running out of memory is the
allocator's abort. Crate-private: `KeptIndexes` (a table's `ryo_table::ColumnIndex` per column), `WorkerRoom` (the
store's `IndexSpare`, kept index allocations and piece blocks), `PieceBlock`, `Words`, `Population`, `CarriedBlock`, and
the null word `NULL` (`u64::MAX`, constants.rs).

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-STORE-1 | No public signature MUST name a column vector, a pool or a word slice of the store's own. Answer, column and spare handoffs MUST use the table contract’s owned words. | test `the_layout_cannot_be_reached`; listing check |
| REQ-STORE-2 | A reader or column cursor MUST be a pointer copy, and direct and materialized reads MUST build nothing. Open one reader per input table and one cursor per projected column. A cold translated read may install a column and a first full population read may materialize the population. | tests `a_reader_and_a_column_are_copy`, `a_lent_column_is_translated_once_inside_the_store` |
| REQ-STORE-3 | A released or dropped table's columns MUST go back to that worker's pool, and a steady loop over files MUST allocate nothing after the first file for columns within the 1/16 cap and the share. | tests `allocations_do_not_grow_with_rows_or_the_graph`, `keeps_tables`, `stores_take_and_give_columns_through_the_injected_pool` |
| REQ-STORE-4 | New returns MUST fit the share for the workers active in the job; existing stock survives a lower limit, and dropping a `Store` MUST give its share back. | tests `a_store_takes_its_share_of_the_pool` and `stores_take_and_give_columns_through_the_injected_pool` [promise 4] |
| REQ-STORE-5 | Computed and filled tables MUST be read by the same reader, a filled column MUST be adopted without a copy, and a filled Symbol cell MUST read as build 139 reads it (base or own word, else reserved, else absent). | tests `file_columns_match_owned_cells_in_the_executor_namespace`, `reserved_cells_are_not_file_dictionary_offsets` |
| REQ-STORE-6 | Constant tables MUST be made on first ask per worker (§4.3). A table MUST leave its worker only packed, and MUST read back exactly the words written. | tests `every_packed_form_reads_back_the_word_written`, `packed_words_come_back_as_the_words_kept`, `stores_is_send_and_sync_and_worker_values_are_not_send` |

## 7. Behaviour

```gherkin
Feature: tables through the table contract

  Scenario: rows read back
    Given a Store from Stores::new(ColumnPoolService::new(kit.clone()), kit) with kit = LocalInstruments::default()
    When rows are appended to a written table and it is finished
    Then reading it gives back every row appended

  Scenario: a new file sees nothing of the last
    Given a worker that wrote and released the tables of one file
    When it writes the next file's tables
    Then no row of the earlier file is visible

  Scenario: an index is built once per column
    Given one table
    When rows_of then matching are called on the same column
    Then the column's index is built once and kept with the table, and rows_of borrows its rows

  Scenario: an unfinished writer gives its columns back
    Given a writer that has acquired columns for copied values
    When it is dropped before finish
    Then its columns go back to the pool through give

  Scenario: a retained table takes no pooled column
    Given a step that keeps a table past its end
    When write_retained is called
    Then its columns come with exact room, not from the pool
    And when it is dropped its columns go to the pool within the cap and the share

Feature: memory recycled per worker

  Scenario: a steady loop allocates nothing after the first file
    Given a worker looping over files of the same shape with columns kept within the pool caps
    When it reads, writes and releases each file's tables
    Then the allocation count after the first file does not grow with rows or the graph

  Scenario: a fair share of the pool
    Given a pool prewarmed above half the budget on one worker
    When a nested share for two workers is opened
    Then existing capacity survives and new returns above the half-share are discarded
    And dropping a Store gives its share back

  Scenario: the injected pool is used
    Given Stores::new over a counting ColumnPool
    When a store is opened, and a table is written, released, and another written and dropped
    Then the pool counts one share, and two lists, two takes and two gives, one of each per table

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

  Scenario: pack carries what the cut reads
    Given a table, a resolved origin and one prepared descriptor per source column
    When the store packs Original, Constant and Translated columns
    Then the block retains source dimensions and schema and exposes their exact cell values
    And the store tries constant, sequence, and 1/2/4-byte delta representations for translated words
    And when their range requires full width, the worker’s exact-capacity input passes through without a second full-width copy
    And an Original column with compatible immutable backing shares that backing with the packed result
    And a flat borrowed Original can be encoded on first transfer
    And every_packed_form_reads_back_the_word_written checks backing identity and retained payload bytes in the concrete store
    And the store checks the number of descriptors it consumes, including when an iterator misstates its length
    And missing or excess descriptors and wrong translated lengths fail with the table’s shape errors

  Scenario: renumber maps file, node and symbol cells
    Given a packed block and the coordinator's file and word renumbering maps
    When renumber is called
    Then File cells and the file half of Node cells take their new file numbers, Symbol cells their new words
    And the nonempty block's home file is re-numbered, and the null word and every Span, Number and Flag cell are unchanged
    And Span, Number and Flag keep their existing packed backing
    And a remapped Constant stays constant and other translated columns use the encoding selected for their new values
    And the test checks decoded words and retained payload bytes after the join for ranges that narrow and widen
    And an empty block with empty maps has home zero

  Scenario: a population reads in place
    Given packed pieces from several files and the step's prepared shape
    When population is called
    Then they read as one table with no copy of their words
    And pieces for a key of a Node column hands out only that key's file's pieces, each read in place
    And a File column a one-row piece holds constant at another file answers EveryPiece
    And each piece's find stops at the first row its closure hits
    And a whole read of a column reads the whole form, made once
    And disagreeing providers return ProviderShapesDiffer before the prepared-step check can return ShapesDiffer
    And ProviderShapesDiffer displays both schemas in source order:
      "file frontier schema differs between providers: existing {names:?} {tys:?}, incoming {names:?} {tys:?}"
    And agreeing providers with a wrong step return "frontier schema differs from its prepared step"
    And only checked usize sum overflow returns "closed population exceeds address space"

  Scenario: a population of no pieces
    Given the step's prepared shape and no packed piece
    When population is called
    Then it answers an empty table of the step's shape

  Scenario: postings shared on one store
    Given two populations made on one store over the same packed table
    When each probes the same column
    Then the piece block's postings are made once and read by both

  Scenario: answer rows
    Given a rule's kept rows, typed by execute, for one file
    When each is written through write_answers and the writer is finished
    Then each kept row's cells, of every kind, and its place read back from the AnswerRows as written

Feature: filled tables and the word cache

  Scenario: a lent column is translated once
    Given a validated whole slot with its first eligible word map installed
    When column then at is called on every row, twice
    Then the translation into the run's numbers runs at most once

  Scenario: reserved words in a filled column
    Given a filled Symbol column holding a reserved word and NO_SYMBOL
    When it is read
    Then the reserved word reads its reserved run word and NO_SYMBOL the absent word

  Scenario: a fill of the wrong shape
    Given a filler of a shape with three columns
    When two columns with rows, or three columns of different lengths, are filled
    Then filled refuses with WrongColumnCount or UnequalColumnLengths and the refused fill's columns are freed, as
      build 139's fill_into drops them (packet.rs:231-239)

  Scenario: thread bounds
    Given the store's types
    Then Stores, PackedTable and AnswerRows are Send + Sync
    And Store, WorkerTable, WorkerReader, WorkerWriter, WorkerFiller and PreparedShape are not Send

Feature: measuring points

  Scenario: every point entered and left
    Given Stores built with LocalInstruments
    When the store test drives the measured operations
    Then every StorePoint is entered and every enter is left
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| row 9: keep switch and retention eviction removed (19.00 to 16.61 s; 1,747.6 to 1,478.5 MiB) | the memory budget enters only at the worker's store | `StoreFactory::worker(WorkerShare)` |
| row 18: packed answer rows (dagster peak 1,845.1 to 1,510.0 MiB; retained 329,091,157 to 58,324,039 bytes) | packed_words, packed_table (`pack`), carried_block (`renumber`), answer_rows (`write_answers`: the typed rows' words) | `Tables::{pack, renumber, write_answers}`, `PackedTable`, `AnswerRows` |
| row 22: one index per column per table (set-ups 557,238 to 24,973; -5.645 CPU-s) | kept_indexes: one `ryo_table::ColumnIndex` per column, built on the first keyed read, kept in the table's shared inner, its buffers in the store's `IndexSpare` | `WorkerReader::{rows_of, matching, find}` |
| row 23: shared project populations (132.153 to 120.127 CPU-s; 9,487.7 to 1,874.2 MiB) | population: packed pieces read as one table in place; piece_block: a block's postings made once per store | `Tables::population(&PreparedShape, &[&PackedTable])`, `Tables::pieces`, `TableRead::find` |
| row 25: filled columns read in place (django start-up 166.1 to 77.6 ms; fastapi 0.97 to 0.86 CPU-s) | Open write_filled, lend WorkerFiller and file dictionary, validate before ordered bind | filled, raw, bind_words, bound |
| row 32: row-id lists borrow the index (cold-list django 2.144 to 0.961 s) | kept_indexes: `rows_of` borrows the key's rows from the kept index, as build 139's `Index::get` (view_probe.rs:191-192, view_entry.rs:72-78, finish.rs:1085-1091; ledger L5) | `TableRead::rows_of` |
| row 37: size-class pool, 32 MB, 1/16 cap (jemalloc -14 to -17%; second-half allocations -67 to -73%) | column_pool (`ColumnPoolService`); `release` and drop return columns to the worker's pools, one borrow per table | `ColumnPool::{list, take, give}`, `Stores::new(P, I)`, `Tables::release` |
| row 39: text cells to symbol ids through a word cache (django 16.29 to 13.93 CPU-s; `native_get` 229.2 M to 12.5 M calls) | worker_reader: the lent column's threshold-triggered translation, cached in the filled table | `Tables::bind_words`, `ryo_table::table::service::run_word`, `WorkerColumn::at` |
| row 54: share per active worker (ten workers, peak down 7 to 10%) | store: the share set on the job's thread by `ColumnPool::share`, restored when the store drops | `StoreFactory::worker(WorkerShare)` |

| Mechanism it must not change | Why |
|---|---|
| M1: `AnswerRows` written by `write_answers` (build 139's `Reported.rows`), each row as execute typed it | row 18 |
| M2: the answer words travel with the rows: execute's `AnswerWords` in each `RuleAnswer::Rows` beside `S::Answers`, decoded by lint (execute decision 20) | row 18 |
| M3: `pack` is the per-column loop of build 139's `World::carry`, adopting the resolved origin and prepared column descriptors from cross_file | row 18; row 7's columns with no payload |
| M4: no `lend`; `renumber` is build 139's `CarriedBlock::receive`, once per block at the coordinator | row 18 |
| M5: `Population` read in place; a packed block's postings made on its first probe and kept per block for the worker store's life, shared by every population on that store (ledger L36) | row 23 |
| M6: no `column_into`; the keyed antijoin visits sorted distinct keys through each_key | no column copies |
| M13: the lent-column translation through the word cache stays in the store | row 39 |
| M20: an empty answer makes no table | nothing is made for nothing |
| M22: thread-local pools per worker, sized by the share | rows 37, 54 |
| M25: variant C readers, cursors, `prepare` once per step, `distinct` in the store | -0.068% / -0.294% instructions |
| M47: `write_retained` is build 139's `Table::retained`, called at its seven sites | two table lifetimes, never a flag |
| the pool policy: POOL_CELLS, CLASSES, the 1/16 cap, thread-local pools | row 37 |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| instructions in `ryo_store` and the total (G1), with pack, renumber, population and answers in the same image | measured beside the new tree on fastapi, dagster, hono, ripgrep, root | +0.2% or less (or `ryo_store` below the 1% floor) |
| allocator calls (G3) | same five | +0.5% or less |
| peak memory, one worker (G2) | dagster 419.3 MiB, Django 386.1, pandas 361.3, fastapi 240.0, each NF 0.00% | `median(new) <= median(b139) x (1 + NF)` |
| peak memory, ten workers (G2) | dagster 1,492.5 MiB (NF 0.19%), Django 1,411.6 (1.18%), fastapi 704.8 (0.52%) | same rule |
| row 18 held on dagster | peak 1,510.0 MiB; retained answer bytes 58,324,039 (perf-gains.tsv row 18; profiling.md P25) | no more than these (execute's P25 line measures it) |
| test-only and real-tool symbols (G4, G5) | 0 | 0 symbols matching gate-nocopy.md:90-91's patterns |
| landing-gate lines for every point (section 9) | fastapi, dagster | +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff |
| Shared prepared set (§4.4) | Fastapi six shards, 2,472 bindings | 412 bindings; ten-worker wall, CPU and heap gates |
| Index builds (§6.4) | Fastapi one worker, 109,162 calls and 548,984,111 Ir | Count after filtering and plan sharing; target about 391 M Ir and Python CPU better beyond NF |
| Lending reads (S1) | Fastapi −0.068% fails the noise check; dagster −0.294% observed | Paired G1 rerun |
| expected improvement: no column copies | 119,471 `owned_column_into` calls and 2,007,200 copied cells on dagster go | dagster CPU b139 18.167 CPU-s, NF 0.75% |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `Stores::new` | `P: ColumnPool` (`ColumnPoolService`), `I: Instruments` | edges/sdk, edges/cli, once per run |
| `ColumnPoolService::new` | the shared instruments kit | edges/sdk, edges/cli |
| `StoreFactory::worker` | `WorkerShare` (the workers active in a file-scan job; cross-file jobs and the coordinator pass `WorkerShare(Count::from(1))`, the whole pool, as build 139's only `for_workers` caller is the file scan, worker.rs:194) | execute's `ScanWorkers::open`, cross-file's jobs |

`Stores` is the `StoreFactory` the edge hands to the `new` of execute's scan and of cross-file's and project
population's use cases; operators reach it at `FileBuffers::open`. Generic over `P` and `I`; no `dyn` anywhere.

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a scheduler or worker count | `WorkerShare` through `worker` |
| a memory reading | none: `MemoryPort` is inbound/lint's |
| the symbols dictionary, the run's paths | the file's `WordMap` through `bind_words`; resolved origins and prepared column descriptors through PackTables::pack |
| a clock, a measuring adapter, a real tool | `I: Instruments` through `Stores::new` |
| a spill adapter, a global | none |

The thread-locals the crate keeps (build 139's, unchanged): behind `ColumnPool` in `ColumnPoolService`, `POOL` (the
size-class columns), `POOL_LIMIT` (the share) and `COLS` (the column lists); private beside it, `RCS` (the shared
tables' own allocations, recycle.rs:16). Only these three are swappable through the pool contract. Build 139's index
thread-locals are not kept as thread-locals: `IX_SCRATCH` and `IX_KEPT` are domain/table's `IndexSpare` and `IX_RCS`
the kept index allocations, both held in the store's `WorkerRoom` (ledger L34, L71; finish.rs:3796-3797, :3960).

| No flags: switches of earlier drafts and builds | Replaced by |
|---|---|
| the `crossings` test feature of an earlier draft | the crossing test counts through `LocalInstruments` over the store's own points; the crate has no cargo feature |
| the keep switch, removed before build 139 (perf row 9) | the memory budget enters only at `StoreFactory::worker(WorkerShare)` |
| `Table::retained` against `with`/`with_rows`, chosen at the call site | two methods: `write` and `write_retained` |

| Measuring point | Where | Rows in / out |
|---|---|---|
| `store.factory.worker` (`FactoryWorker`) | `Stores::worker`, per job per worker | no |
| `store.tables.prepare` (`TablesPrepare`), per step | `Store::prepare` | no |
| `store.tables.write`, `write_retained`, `write_filled`, `release` | per table | yes |
| `store.tables.distinct` | per set | yes |
| `store.tables.pack` | per file per crossing | yes |
| `store.tables.renumber` | per carried block | yes |
| `store.tables.population` | per cross-file run | yes |
| `store.tables.answers` | `write_answers`, per rule per file | yes |
| `store.reader.translate`, `store.reader.index` | once per column | no |
| `store.population.postings` | per piece per column, on first probe | no |
| `store.population.full` | once per population | no |
| `store.writer.column`, `gather`, `append`, `finish` | per set, per table | yes |
| `store.fill.take`, `store.fill.column` | per filled column | no |
| `store.pool.take` | one pool borrow per batch | yes |
| `store.pool.share`, `store.pool.list`, `store.pool.give` | one event per call inside the pool | yes |
| `store.tables.filled` | once per completed validation with its typed outcome | yes |

Places with deliberately no point: `Tables::read` (a pointer copy); `WorkerReader::cell`, `kind`, `rows`, `column`;
`WorkerColumn::at` (per cell); `WorkerReader::matching`, `rows_of`, `find` (per key, predicate per candidate);
`WorkerWriter::row` (per row);

`ryo_table::table::service::run_word` (per cell).

For each lent Node or Symbol column share one saturating ask counter across views. Increment per cell or column ask;
install once at asked × 8 >= rows for cell or asked × 4 >= rows for column. Before installation translate requested
cells individually. Numeric storage stays lent.

Use the measuring concept’s constants.rs for both names. Report one typed instrumentation::outcome_literal(b"ok") or
instrumentation::outcome_literal(b"refused") at store.tables.filled, store.tables.pack and store.tables.population per completed
operation.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | is a file's tree the store's | no: domain/tree holds it; the store has no tree section and does not import relations | Made | one thing per crate |
| 2 | who measures process memory (`MemoryPort`) | inbound/lint, not the store | Accepted | the store owns one thing, tables |
| 3 | where the pools live | thread-local inside the store, as build 139's measured code; no disk-spill store; main's `KeptRoom` and `Poolable` are not carried (build 139's size-class pool replaced them and calls neither: finish.rs:192-207, :258-275); the store tests exercise the concrete worker and pool | Made | the measured code |
| 4 | the per-worker maker and the tree lines the table contract lacked | the tree is domain/tree's (`FileTree::writer`); the maker is the table's `StoreFactory`, which `Stores` implements, injected at `new` | Made | owner: dependency injection "makes testing so much easier" |
| 5 | translation of a language's file words | the store keeps build 139's translation: a lent Symbol column is translated into the run's numbers once per column through the word cache (`fact_view.rs`; the maps made at `packet.rs:85-86`, `:104-120`, `:277`); the language keeps its `FileWords`; the store imports table and measure only | Made | owner: "take what we already learned and just put it into a sensible architecture" (M13; perf row 39) |
| 6 | the store importing scheduler's `WorkerCount` | not needed: `worker` takes the table's `WorkerShare` | Settled | no outbound-to-outbound import |
| 7 | the speed bar for every table line | Paired G1 S1 remains open. Fastapi −0.068% fails its noise check; dagster −0.294% is observed. | Measured | S1 paired G1 and mechanisms.md M25 |
| 8 | how a file's word map reaches the translation | filled checks width if the first column has rows, then all lengths against the first. raw lends original words. The caller checks raw Node, Span and File extents in catalog order; bind_words installs the snapshot once at the first nonempty Symbol. Only then does bound share the slot as a table. | Made | reader_run/packet.rs:103-120,231-240 |
| 9 | who types and decodes answer rows | AnswerWrite::answer adopts the finished boxed cell slice and stores AnswerLocation separately. Execute types directly into that boxed slice; lint decodes through execute's AnswerWords. | Made | finish/answer.rs:101-105,333-337 |
| 10 | what `pack` is handed | Cross-file transfer resolves the origin first, even for an empty table. Empty blocks share the schema’s zero-home, zero-payload representation. Omitted columns retain their ordinal as constant NULL. The private mapper interns paths and words in encounter order, preserves NULL and refuses UnboundFile, UnboundNode, UnboundWord or MissingPublicNull. The store accepts one Original, Constant or Translated descriptor per ordinal and applies the build 139 column encoding to owned translated words (finish/population.rs:104-124). The coordinator renumbers each distinct block once. | Made | check_session/frontier.rs:320-390 |
| 11 | the pool contract | The thread-bound guard restores the prior TLS limit. Lowering it limits new returns without evicting stock. Inject the same kit into the pool; count share, list, give and each take batch once. | Made | finish.rs:172-183,231-235,263-274 |
| 12 | where the pool bound sits | on `Store`, `WorkerTable` and `WorkerReader`: a `Drop` impl's bounds must be the struct's (rustc E0367), the dropped table gives back through `P::give` and the store holds `P::Share`; PATTERN.md 6.7's "no bound on the struct" is for services, and these are values | Made | build 139's `Drop for Table` releases into the pool (finish.rs:209-215) |
| 13 | how a packed table's shape crosses | Intern carried and receiving schemas by content; each prepared or packed Shape shares its canonical Arc. | Made | finish/population.rs:181-193,579-626 |
| 14 | a population's reads | kernels read the pieces in hand: `pieces(table, column, key)` hands the key's file's pieces (`reach` = `FilePieces`, the key not the absent word) or every piece, each read in place; `contains_keys` reads each piece with `find`, stopping at the first full-key hit; a packed block's postings are made on its first probe and kept in the store's piece block for the store's life, shared by every population on that store (ledger L36); `cell`, `column` and `at` read the whole form `full()`, made once; `matching` is `matching_rows` when `reach` is `FilePieces`, else the index over `full()`, built once and kept; `rows_of` borrows that index (ledger L5). same_rows compares original schema presence/content, row count and ordered nonempty pieces by length and home, then shared column identity before cell values. the repeat caller reads row count and width directly from this metadata. | Made | finish/population.rs:288-338,415-448,468-567 |
| 15 | who refuses | Check every provider, including empty pieces, against the first. ProviderShapesDiffer carries existing and incoming shapes. Accumulate nonempty rows by checked usize addition (TooManyRows on overflow). After assembly compare the established shape to the prepared step (ShapesDiffer); no providers yield the prepared empty shape. Fill checks nonempty width before lengths. | Made | finish/population.rs:395-409 and finish/session.rs:77-80 |
| 16 | which columns a writer fills | Open all columns at write, or exactly the source width at write_prefix, in one pool borrow. Append uses source.width() even for empty inputs. A computed tail vector is adopted directly; an explicit take acquires its own column. Drop returns acquired buffers. | Made | finish.rs:239-256,2256-2263,2291-2299 |
| 17 | build 139's stored block form (`Words::Stored`, `StoredWords`, `StoredValues`, `BlockBytes`, `FixedColumn`) | not carried: its only maker, check_session/stored_block.rs:199, stays behind (application/project/moves.tsv:82, nothing carried is stored); `Words` keeps Constant, Sequence, Byte, Short, Int, Full | Made | a reading of the code: no caller in the new tree makes a stored block |
| 18 | read access to packed tables and answers | PackedTable and AnswerRows implement StoredRead for sequential reads. Keyed postings belong only to worker tables. Worker postings stay with the receiving store's block across populations. | Made | finish/population.rs:570-576; M2.40 |
| 19 | Which upgrades ship? | Apply upgrades §4 and §6 from the first build. Constant tables stay local and use the shared index builder where needed. | Accepted | Owner D7: "because we had many forks of perf gians we want the best of all"; "i thought we were aligning on moving the speed upgrades in right off the bat". |
| 20 | Which kit do tests use? | Use private local Instruments mocks in tests, compile probes and the crate benchmark. Test Store and Stores directly with private test inputs. Export and import no test code. | Accepted | Owner D8: "crates should be self contained" and "you can just mock the fixutr". |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| Shared prepared set (§4.6) | Execute and integrator | Cross-file coverage and ten-worker typed-language cells need measurement. Constant tables stay worker-local. |
| a join's index over several columns (`index_of`, `table_index` over `ryo_table::ColumnIndex`) | domain/operators | the store keeps one index per column behind `rows_of`, `matching` and `find` |
| Lending-reader cost and excess index builds | Integrator | Paired G1 S1 and upgrades.md §6.6 fastapi one-worker Ir/calls after the filter and plan changes |
| no Asymptote lock yet for the fill into the store's writer (the fillers provider bench) | languages work order | registered there |

## QA checklist

- [ ] Which caller needs each public operation? [Interface ownership](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Does the service get its dependencies when it’s built? [Dependency injection](../../PATTERN.md#67-injection)
- [ ] Can the caller tell a valid empty result from missing input? [Required inputs](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Do the files match the layout in the spec? [Nu-hex layout](../../PATTERN.md#63-directories)
- [ ] Can I replay a real fixture with just this package? [Replay contract](../../profiling.md#replaycase-and-the-shared-runner)
- [ ] Did the performance checks meet their budgets? [Performance targets](../../BUILD.md#2-success-criteria)
- [ ] Did this package and its callers pass their checks? [Package checks](../../BUILD.md#22-landing-a-crate-pr) · [Asymptote](https://github.com/idiomatic-sh/idiomatic/blob/f865102d12333b5dae9835bf41ad51942f064624/.agents/skills/asymptote/SKILL.md)
- [ ] What test would catch the last accepted review finding? [Review evidence](qa.md)

[How to record this review](../../REVIEW-CHECKLIST.md#accepted-feedback-review).
