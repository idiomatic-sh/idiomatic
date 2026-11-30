# table: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.5 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.4 | the crate's build | open |

## 1. Purpose

`ryo_table` says what a table is (columns, their kinds, rows, cells) in logical words only, and nothing about how cells
are laid out. It holds no data and runs no code: it is the store's contract (`Tables` and its handles), the contract of
the factory that opens one store per worker (`StoreFactory`), and the plain words every crate names (`CellWord`,
`CellKind`, `Shape`, `Position`, `Offset`). The store implements it and every other crate reads through it, so the
kernels in the domain layer never import the store, and a second store can swap in at the edge with no contract change.

## 2. Scope

| In | Out |
|---|---|
| the store's contract: `Tables`, `TableRead`, `ColumnRead`, `TableWrite`, `TableFill` | how cells are stored, the pool, packing: outbound/store |
| opening one store per worker: `StoreFactory`, `WorkerShare` | when a step is a set, the kernels: domain/operators |
| a step's column list: `Shape` (the one call that can refuse a name) | typed cells (`Value`, `to_bits`, `from_bits`, `NodeId`, `FileId`): domain/relations |
| the word map a lent Symbol column is written through (`WordMap`) | building the word map from the dictionaries: application/execute |
| the cell words both table and tree name: `Position`, `Offset`, `ByteSpan`, `Count`, `NameText`, `Half` | a file's syntax tree: domain/tree |
| the case files every store and store factory runs (`fixtures` feature) | measuring the contract's calls: the store's points |

## 3. Definitions

| Term | Meaning |
|---|---|
| cell word | one cell's 64-bit value (`CellWord`); its meaning comes from the column's `CellKind` |
| set | one whole table handled by one call (a write, a dedup, a column read) |
| reader | a `Copy` handle that reads one table (`Tables::Reader`); it holds no state |
| cursor | a `Copy` handle on one column (`ColumnRead`); `at` reads one row |
| prepared shape | the store's form of a step's column list, made once per step at prep |
| packed table | a file's table in the form that leaves its worker (`Tables::Packed`, build 139's `population::Block`) |
| answers | a rule's kept rows in one file, packed (`Tables::Answers`, build 139's packed answer rows) |
| population | the cross-file run's input: packed pieces read in place in file order |
| renumber | the coordinator's one re-numbering of a carried block's File and Symbol cells |
| room | the row count a caller expects when it opens a writer (0: unknown) |
| build 139 | the perf branch tip, commit 2a207464c, the baseline every gate compares against |
| NF | a gate cell's measured noise floor (nf139) |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| none | none (std only); dev: measure (`CountingAllocator`), divan =0.1.21 | the store (implements), operators, plan, programs, the screen, execute, project, lint, relations, tree, the language crates, the SDK, the command line | cell (`cell`, `at`); set for everything else |

## 5. Contract

### 5.1 Use cases (what the crate offers)

The use cases are the words other crates' signatures name; the contract proper is the port the store implements (5.2).

```rust
/// An element's id in a file's tree; a node cell holds one.
pub struct Position(pub u32);
/// A byte offset in a file.
pub struct Offset(pub u32);
/// A byte span in a file; a span cell holds one.
pub struct ByteSpan {
    /// Where the span starts.
    pub start: Offset,
    /// Where the span ends.
    pub end: Offset,
}
/// A borrowed text, the cell words' one text type.
pub struct NameText<'a>(pub &'a str);
/// One half of a cell word.
pub struct Half(pub u32);
/// The coordinator's map from a carried block's file numbers to the run's, for `renumber`.
pub struct FileRenumbering<'a>(pub &'a [CellWord]);
/// The map from a file's or a block's word numbers to the run's, for `renumber` and `WordMap`.
pub struct WordRenumbering<'a>(pub &'a [CellWord]);
```

### 5.2 Ports (what the crate needs or implements)

```rust
/// The store's contract: what a table is to every caller. Implemented by outbound/store; callers are generic over
/// `S: Tables`, never `dyn`, so the store is fixed at build time and per-cell reads cost no indirect call.
pub trait Tables {
    /// A table: a shared handle; a clone never copies cells.
    type Table: Clone;
    /// A reader of one table; `Copy`, so it can hold no state.
    type Reader<'t>: TableRead + Copy where Self: 't;
    /// The store's form of a step's column list.
    type Prepared;
    /// A table being written; also the sink a language fills.
    type Writer: TableWrite<Table = Self::Table> + TableFill;
    /// A file's carried table, the form that leaves its worker (build 139's `population::Block`).
    type Packed: TableRead + Send + Sync + 'static;
    /// A rule's kept rows in one file, packed (build 139's packed answer rows).
    type Answers: TableRead + Send + Sync + 'static;
    /// Prepares a step's shape, once per step at prep.
    fn prepare(&mut self, shape: &Shape) -> Self::Prepared;
    /// Reads a table, once per table per set; the reader borrows the table only.
    fn read<'t>(&self, table: &'t Self::Table) -> Self::Reader<'t> where Self: 't;
    /// Opens a writer with the room the caller expects (0: unknown), from the worker's pool.
    fn write(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Writer;
    /// Opens a writer for a table kept past its step: columns at exactly that room, not from the pool.
    fn write_retained(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Writer;
    /// Opens a writer for a language's fill whose Symbol columns are translated through the file's word map.
    fn write_filled(&mut self, shape: &Self::Prepared, room: RowCount, words: &WordMap) -> Self::Writer;
    /// Rows as a set: first of equal rows kept, in order; the same table back if none repeats. Once per set.
    fn distinct(&mut self, table: Self::Table) -> Self::Table;
    /// Hands a table back to the worker's pool when done.
    fn release(&mut self, table: Self::Table);
    /// Packs a file's table to leave its worker, once per file per crossing (build 139's `World::carry`).
    fn pack(&mut self, table: &Self::Table) -> Self::Packed;
    /// Re-numbers a carried block's File cells through `files` and Symbol cells through `words`, once per block.
    fn renumber(&mut self, packed: Self::Packed, files: FileRenumbering<'_>, words: WordRenumbering<'_>) -> Self::Packed;
    /// The cross-file run's input: the packed pieces in file order, read in place, none copied.
    fn population(&mut self, pieces: &[&Self::Packed]) -> Self::Table;
    /// Packs a rule's kept rows in one file, once per rule per file.
    fn answers(&mut self, table: &Self::Table) -> Self::Answers;
}

/// Reading one table: per set, except `cell` and a cursor's `at`, which are per cell and never fail.
pub trait TableRead {
    /// A cursor on one column.
    type Cursor<'c>: ColumnRead where Self: 'c;
    /// A column's cursor, once per column per set; the column is read in place, never copied.
    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_>;
    /// A column's kind.
    fn kind(&self, column: ColumnNumber) -> CellKind;
    /// How many rows the table holds.
    fn rows(&self) -> RowCount;
    /// One cell.
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord;
    /// Appends to `into` the rows whose cell in `column` is `key`, from the index set up once per file version.
    fn matching(&self, column: ColumnNumber, key: CellWord, into: &mut Vec<RowNumber>);
}

/// A cursor on one column; `Copy`, so a cursor built per cell is a register copy.
pub trait ColumnRead: Copy {
    /// The cell at a row.
    fn at(&self, row: RowNumber) -> CellWord;
}

/// Writing one table, per set: whole rows, columns and selections.
pub trait TableWrite {
    /// The table the writer finishes into.
    type Table;
    /// Appends one row.
    fn row(&mut self, cells: &[CellWord]);
    /// Writes one whole column.
    fn column(&mut self, cells: &[CellWord]);
    /// Appends the chosen rows and columns of another table, in one call.
    fn gather(&mut self, from: &impl TableRead, rows: &[RowNumber], columns: &[ColumnNumber]);
    /// Appends every row of another table.
    fn append(&mut self, from: &impl TableRead);
    /// Ends the write and answers the table.
    fn finish(self) -> Self::Table;
}

/// A language's fill: the one `dyn` sink, crossed once per column, because the language boundary cannot be generic.
pub trait TableFill {
    /// Borrows the store's spare column to fill.
    fn take(&mut self) -> Vec<CellWord>;
    /// Hands the filled column back; the store keeps the allocation.
    fn column(&mut self, cells: Vec<CellWord>);
}

/// Opens one store per worker. A service is handed it at `new` and opens each worker's store in that worker's
/// scratch; implemented by outbound/store (`Stores`), a test hands a fixture factory.
pub trait StoreFactory: Sync {
    /// The store a worker opens; no `Send`: a store never leaves its worker.
    type Store: Tables;
    /// Opens a worker's store, once per job per worker, on that worker's thread.
    fn worker(&self, share: WorkerShare) -> Self::Store;
}
```

### 5.3 Factories (how an edge builds it)

None. `tables/` and `store_factory/` are contract concepts with no service; an edge builds the store (outbound/store),
which implements `Tables` and `StoreFactory`, and hands it in. Callers are generic over `S: Tables`, never `dyn`, except
`TableFill`.

### 5.4 Key types

```rust
/// A step's column list. A value: the lookup by name is its own (private `column_number`, the one refusal, at prep).
pub struct Shape { /* private: a shared list of ShapeColumn; Clone is a reference count */ }
impl From<Vec<ShapeColumn>> for Shape {}
impl Shape {
    /// The columns, in order.
    pub fn columns(&self) -> &[ShapeColumn];
}

/// One column of a shape.
pub struct ShapeColumn {
    /// The column's name, checked once at prep.
    pub name: ColumnName,
    /// What its cells mean.
    pub kind: CellKind,
}

/// What a column's cell words mean.
pub enum CellKind {
    /// A tree element (`Position`).
    Node,
    /// A run text number.
    Symbol,
    /// A file number.
    File,
    /// A byte span.
    Span,
    /// A number.
    Number,
    /// A flag.
    Flag,
}

/// One cell's 64-bit value; its meaning comes from the column's kind.
pub struct CellWord(pub u64);
/// A column's name.
pub struct ColumnName(pub Box<str>);
/// A column's place in a shape.
pub struct ColumnNumber(pub u32);
/// A row's place in a table.
pub struct RowNumber(pub u32);
/// A number of rows (also a writer's room).
pub struct RowCount(pub usize);
/// A count of things.
pub struct Count(pub usize);
/// The job's active workers, which share the run's table memory.
pub struct WorkerShare(pub Count);

/// A file's word map: how a lent Symbol column's numbers become the run's. Built by execute once per file.
pub struct WordMap { /* private */ }
impl WordMap {
    /// A map from the base renumbering and the count of the file's own words.
    pub fn new(base: WordRenumbering<'_>, own: Count) -> Self;
    /// Records one own word's run number.
    pub fn own(&mut self, file_word: CellWord, run_word: CellWord);
}
```

`Shape::column_number` and `TableError::NoSuchColumn` are private. The full listing is `api.txt`.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-TABLE-01 | No signature MUST say how cells are stored (no `cols`, `cells`, `Vec<Vec<..>>`, `Vec<Value>`); the store's layout MUST NOT be reachable. | doctest `the_layout_cannot_be_reached`; the listing check |
| REQ-TABLE-02 | Writes, dedup and column reads MUST be one call per table; only `cell` and `at` are per cell. | tests `set_calls_allocate_per_set_not_per_cell`, `crossings_count_each_call_once`, `a_population_reads_its_pieces_in_file_order` |
| REQ-TABLE-03 | Readers and cursors MUST be `Copy`, so one with hidden state does not compile. | test `a_reader_and_a_cursor_are_copy` |
| REQ-TABLE-04 | A column name MUST be checked once, at prep, by `Shape::column_number`; reads MUST NOT fail. | tests `the_cell_at_a_column_is_the_value_there`, `a_column_past_the_row_is_refused` |
| REQ-TABLE-05 | Only a `Packed` table or a rule's `Answers` MUST cross threads; a worker's tables MUST go back to its own pool. | tests `a_fill_reuses_its_spare`, `a_packed_table_reads_as_its_table`, `answers_read_as_the_located_table` |
| REQ-TABLE-06 | The store MUST be injected, never passed: a service is handed a `StoreFactory` at `new` and opens each worker's store in that worker's scratch; no call of another crate takes a store or is generic over one. | test `each_worker_store_runs_the_table_cases`; Tastemaker `store-injected-at-new`; `checks/check-di.py` |

## 7. Behaviour

```gherkin
Feature: Reading a table

  Scenario: The cell at a column is the value there
    Given a table written with two rows of three columns
    When cell reads row 1, column 2
    Then it answers the cell word written there

  Scenario: A column name the shape does not have
    Given a shape with columns a and b
    When the shape is asked for column c at prep
    Then it refuses with NoSuchColumn naming c
    And no read after prep can fail

  Scenario: A cursor reads in place
    Given a table and a reader over it
    When column returns a cursor and at reads every row
    Then every answer equals cell for the same row
    And no cell list is copied out of the store

  Scenario: Matching rows by key
    Given a column holding the key in rows 2 and 5
    When matching is called with that key
    Then rows 2 and 5 are appended to the caller's list

Feature: Writing and sets

  Scenario: Rows as a set
    Given a table with a repeated row
    When distinct is called
    Then the first of equal rows is kept, in order
    And a table with no repeat comes back as the same table

  Scenario: Allocations per set, not per cell
    Given a store
    When a table of N and of 4N rows is written by gather and append
    Then the number of allocations does not grow with the rows

  Scenario: A fill reuses the store's spare
    Given a writer opened for a language's fill
    When take lends a spare column and column hands it back filled
    Then the store keeps the allocation for the next column

  Scenario: A table kept past its step
    Given a prepared shape
    When write_retained opens a writer with room for 100 rows
    Then its columns are sized to exactly that room, not taken from the worker's pool

Feature: Crossing workers

  Scenario: A packed table reads as its table
    Given a worker's table
    When pack is called
    Then the packed form reads the same cells and can be sent to another thread

  Scenario: Renumbering a carried block
    Given a packed block with File and Symbol cells
    When renumber is called with the file and word maps
    Then each File cell is read through the file map and each Symbol cell through the word map

  Scenario: A population reads its pieces in file order
    Given three packed pieces from three files
    When population is called with them in file order
    Then the table reads the pieces in place, in that order, none copied

  Scenario: Answers
    Given a rule's kept rows in one file
    When answers is called
    Then the packed answers read as the located table

Feature: One store per worker

  Scenario: Each worker opens its own store
    Given a StoreFactory handed to a service at new
    When two workers each call worker with the job's share
    Then each gets its own store on its own thread and both pass the table cases
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| row 18: answers leave a file packed per rule (peak 1,845.1 -> 1,510.0 MiB; retained answer rows 329,091,157 -> 58,324,039 bytes) | the store | `Tables::Answers`, `answers`; tables written per set, nothing per row |
| row 23: shared project populations (132.153 -> 120.127 CPU-s, peak 9,487.7 -> 1,874.2 MiB; then project 29.306 -> 3.565) | the store | `Tables::population(&[&Packed])`, pieces read in place |
| row 22: a file's columns and indexes set up once (set-ups 557,238 -> 24,973) | the store | `matching` |
| row 25: provider columns lent without a copy (start-up django 166.1 -> 77.6 ms) | the store | `TableFill::column` |
| row 30: a join reads the base view in place (fixed cost a call -8.0 to -17.7%) | operators | `TableRead` cursors and `matching` |
| row 32: a row-id list borrows the language's index (rows entered 369.5 M -> 0.25 M) | operators | `matching(column, key, into)` |
| row 37: tables released on the worker that made them (jemalloc -14 to -17%) | the store | `Tables::release` |
| row 39: a language's reads cross as whole columns (django 16.29 -> 13.93 CPU-s) | the store | `TableRead::column`, `TableFill`, `write_filled` with `WordMap` |
| row 54: the pool budget divided among active workers (ten workers, peak down 7 to 10%) | the store, the scheduler | `StoreFactory::worker(WorkerShare)` |
| rows 42, 43: kernels prepared once per step (django 32.68 -> 24.82 CPU-s; select 17.30 -> 16.73 s) | operators | readers generic over `R: TableRead`, cursors |

| Mechanism it must not change | Why |
|---|---|
| M1: answers packed per rule per file | row 18 |
| M3: `pack` as build 139's `World::carry`, once per file per crossing | the sendable form |
| M4: `renumber` as `CarriedBlock::receive`; a packed table is never re-owned as a worker's table | the coordinator's one re-numbering per block |
| M5: `Population` over packed pieces | row 23 |
| M6: the keyed antijoin reads its keys by cursor inside the kernel; no column is copied out of the store | no-cell-copies holds |
| M47: `write_retained` at exactly the room, as build 139's `Table::retained` (seven sites) | memory of kept tables |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| instructions in `ryo_table` and the program total (G1) | measured beside the new tree on fastapi, dagster, hono, ripgrep, root | +0.2% or less (`ryo_table` on its own if it reaches 1% of the total) |
| allocator calls (G3) | build 139's count per workload | +0.5% or less |
| no test-only code in a release image (G4) | 0 symbols `Crossings`, `CountingStore`, `CountingAllocator` | 0 |
| total CPU, one worker | dagster 18.167 CPU-s (NF 0.75%), fastapi 1.990 (1.67%), Django 8.195 (1.30%), pandas 10.260 (1.85%) | `median(new) <= median(b139) x (1 + NF)` |
| peak, one worker (G2) | fastapi 240.0 MiB, dagster 419.3, Django 386.1, pandas 361.3 (NF 0.00%) | at build 139 or better beyond noise |
| row 18 | peak 1,510.0 MiB; retained answer rows 58,324,039 bytes | no more |
| expected: variant C contract | -0.068% fastapi, -0.294% dagster instructions | shows in G1 |
| expected: no column copies | 119,471 `owned_column_into` calls and 2,007,200 copied cells on dagster go | dagster CPU cell and G3 |
| findings | the 12 workloads of `short-check.sh` | identical |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| none in this crate | the store is built by outbound/store (`Stores`, implementing `StoreFactory` as `Stores::worker(WorkerShare)`; `impl ryo_table::Tables for Store`) | the edges hand the factory to execute (`ScanEnv::Stores`), project (`CrossFileUseCaseImpl<F>`) and operators (`FileBuffers::open`) |
| `Shape::from(Vec<ShapeColumn>)` (value) | the step's columns | plan, at prep |
| `WordMap::new` (value) | the base renumbering, the count of own words | execute, once per file |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a store, a pool, a clock, a measuring tool, a global | the store through `StoreFactory::worker`, opened in the worker's scratch |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| none in this code (flags-audit.md names no table code) | `fixtures` stays a test-only feature: the case files every store runs |
| `Table::retained` against `with`/`with_rows` chosen at the call site | the two calls `write_retained` and `write` |

| Measuring point | Where | Rows in / out |
|---|---|---|
| none | the crate holds no code that runs; every point of the contract is placed by its implementer in `ryo_store` (`StorePoint`: `store.tables.*`, `store.writer.*`, `store.fill.*`) | no |

Places with deliberately no point: `cell`, `ColumnRead::at` (per cell), `matching` and `TableWrite::row` (per row),
`WordMap::own` (per token). The crate's own bench, `benches/performance.rs`, times its two values (`shape/from`,
`shape/columns`, `word_map/new`, `word_map/own`) at N and 4N; the contract's calls are benched by the store's bench
through `Stores`.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Should the interface show how cells are stored? | no: logical words only (no `cols`, no `cells`); the store is handed in | Accepted | a second store swaps in at the edge with no contract change |
| 2 | Is `table` its own crate in the domain layer? | yes | Accepted | the kernels in domain never import the store |
| 3 | The whole listing against build 139 | variant C plus build 139's moved hand-over and answers (`pack`, `renumber`, `population`, `Answers`, `write_retained`, `write_filled`) at +0.2% instructions or less on fastapi and dagster, same findings | Measured | a check at the gate, not a choice; variant C was 0.07% and 0.29% faster |
| 4 | Where typed cells (`Value`) and their word encoding live | on relations, final | Made | every listing names `ryo_relations::FileId`/`NodeId`; this crate keeps `CellWord` and `CellKind` only |
| 5 | The packed form and opening a tree | `Tables::Packed` is build 139's `population::Block` made by `pack`; `renumber`, `Answers` and `answers` as build 139 (M3, M4, M1); opening a tree is `ryo_tree::FileTree::writer` | Made | move, don't redesign; row 18's peak 1,510.0 MiB and 58,324,039 retained bytes held |
| 6 | Removing duplicate rows | the table's `Tables::distinct`; operators decide when a step is a set | Accepted | confirmed by variant C |
| 7 | Tables and the tree in one crate? | split: the tree is `domain/tree` | Made | a tree change never reopens the measured table contract |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| the narrowed spike's price of the keyed antijoin's cursor read against build 139's copy (finish/antijoin_kernel.rs:130-133) | bead .121 | measured at the gate with the whole listing |
| `ryo_table::Shape` shares its name with main's expression-shape index | none | kept: no drafted listing names the other |
| row 13's shared prepared set | later perf iteration | not carried in this build |
