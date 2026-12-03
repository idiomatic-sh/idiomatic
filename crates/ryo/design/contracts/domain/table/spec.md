# table: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.5 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.4 | the crate's build | open |

## 1. Purpose

`ryo_table` says what a table is (columns, their kinds, rows, cells) in logical words only, and nothing about how cells
are laid out. It holds no data and runs no code beyond its values' own calls: it is the store's contract (`Tables` and
its handles), the contract of the factory that opens one store per worker (`StoreFactory`), and the plain words every
crate names (`CellWord`, `CellKind`, `Shape`, `WordMap`, `Position`, `Offset`). The store implements it and every other
crate reads through it, so the kernels in the domain layer never import the store, and a second store can swap in at
the edge with no contract change.

## 2. Scope

| In | Out |
|---|---|
| the store's contract: `Tables`, `TableRead`, `ColumnRead`, `TableWrite`, `TableFill` | how cells are stored, the pool, packing: outbound/store |
| opening one store per worker: `StoreFactory`, `WorkerShare` | when a step is a set, the kernels: domain/operators |
| a step's column list: `Shape`, shared, with the one name lookup (`column_number`) | typed cells (`Value`, `to_bits`, `from_bits`, `NodeId`, `FileId`): domain/relations |
| the word map a filled Symbol column is read through (`WordMap`, `ReservedWords`) | building the word map from the dictionaries: application/execute |
| the refusals of a fill, a carry and a population (`TableError`) | the hand-over's file and word numbers: application/project (`CarryNumbers`) |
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
| renumber | the coordinator's one re-numbering of a carried block's File cells, Node cells' file half and Symbol cells |
| filler | a language's fill of one relation in one file (`Tables::Filler`), ended by `filled` with the word map |
| word map | a file's map from its words to the run's: base words, own words, reserved words, the absent word (`WordMap`) |
| room | the row count a caller expects when it opens a writer (0: unknown) |
| build 139 | the perf branch tip, commit 2a207464c, the baseline every gate compares against |
| NF | a gate cell's measured noise floor (nf139) |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| none | rustc-hash =2.1.3 (`ReservedWords`' map, build 139's `FxHashMap`); dev: measure (`CountingAllocator`), divan =0.1.21 | the store (implements), operators, plan, programs, ryoql, the screen, execute, project, lint, relations, tree, the language crates, the SDK, the command line | cell (`cell`, `at`, `run_word`); set for everything else |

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
    /// The store's form of a step's column list; it keeps a clone of the step's `Shape`.
    type Prepared;
    /// A table being written; also the sink a host or project fill writes.
    type Writer: TableWrite<Table = Self::Table> + TableFill;
    /// A language's fill being written: ended only by `filled`, with the word map.
    type Filler: TableFill;
    /// A file's carried table, the form that leaves its worker (build 139's `population::Block`).
    type Packed: TableRead + Send + Sync + 'static;
    /// A rule's kept rows in one file, packed (build 139's packed answer rows).
    type Answers: TableRead + Send + Sync + 'static;
    /// A writer of a rule's kept rows straight into their packed form.
    type AnswerWriter: TableWrite<Table = Self::Answers>;
    /// The pieces of a table a key can be in, each a reader of the shared shape.
    type Pieces<'t>: Iterator<Item = Self::Reader<'t>> where Self: 't;
    /// Prepares a step's shape, once per step per worker: keeps a clone of the shape, copies no column name or kind.
    fn prepare(&mut self, shape: &Shape) -> Self::Prepared;
    /// Reads a table, once per table per set; the reader borrows the table only.
    fn read<'t>(&self, table: &'t Self::Table) -> Self::Reader<'t> where Self: 't;
    /// Opens a writer with the room the caller expects (0: unknown), from the worker's pool.
    fn write(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Writer;
    /// Opens a writer for a table kept past its step: columns at exactly that room, not from the pool.
    fn write_retained(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Writer;
    /// Opens a language's fill of a step's shape; its columns come from the shape's spare.
    fn write_filled(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Filler;
    /// Ends a fill with the word map as it stands after the fill; refuses a fill of the wrong shape.
    fn filled(&mut self, fill: Self::Filler, words: &WordMap) -> Result<Self::Table, TableError>;
    /// Rows as a set: first of equal rows kept, in order; the same table back if none repeats. Once per set.
    fn distinct(&mut self, table: Self::Table) -> Self::Table;
    /// Hands a table back to the worker's pool when done (a filled table's columns to its shape's spare).
    fn release(&mut self, table: Self::Table);
    /// Packs a file's table to leave its worker, once per file per crossing (build 139's `World::carry`): `home` is
    /// the file's number in the table's run, `read` the columns the cut reads (every other column packs as the absent
    /// word with no payload), and `numbers` gives the hand-over's file and word numbers.
    fn pack<N: CarryNumbers>(&mut self, table: &Self::Table, home: CellWord, read: &[ColumnNumber], numbers: &mut N)
        -> Result<Self::Packed, TableError>;
    /// Re-numbers a carried block once (build 139's `CarriedBlock::receive`): File cells and the file half of Node
    /// cells through `files`, Symbol cells through `words`, the block's file through `files`; the absent word and
    /// Span, Number and Flag cells unchanged.
    fn renumber(&mut self, packed: Self::Packed, files: FileRenumbering<'_>, words: WordRenumbering<'_>)
        -> Self::Packed;
    /// The cross-file run's input: the packed pieces in file order, read in place, none copied; refuses pieces of two
    /// shapes or more rows than a row number holds.
    fn population(&mut self, pieces: &[&Self::Packed]) -> Result<Self::Table, TableError>;
    /// Opens the packed answer rows of one rule in one file; execute writes each kept row once, typed (build 139's
    /// `typed` building `Row.words`, answer.rs:293-340).
    fn write_answers(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::AnswerWriter;
    /// The pieces a key of `column` can be in, each read in place (build 139's `Population::find`): on a population,
    /// the key's file's pieces when `reach` answers `FilePieces`, else every piece; any other table is its one piece.
    fn pieces<'t>(&self, table: &'t Self::Table, column: ColumnNumber, key: CellWord) -> Self::Pieces<'t>
        where Self: 't;
    /// Whether a key of `column` names its file (build 139's `Population::can_probe`); a table that is not a
    /// population answers `EveryPiece`.
    fn reach(&self, table: &Self::Table, column: ColumnNumber) -> KeyReach;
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
    /// Replaces what `into` holds with the rows whose cell in `column` is `key`, in row order, from the index set up
    /// once per table (build 139's `matching_rows` clears first).
    fn matching(&self, column: ColumnNumber, key: CellWord, into: &mut Vec<RowNumber>);
}

/// A cursor on one column; `Copy`, so a cursor built per cell is a register copy.
pub trait ColumnRead: Copy {
    /// The cell at a row.
    fn at(&self, row: RowNumber) -> CellWord;
}

/// Writing one table, per set: by whole rows (`row`, `gather`, `append`) or by whole columns, never both.
pub trait TableWrite {
    /// The table the writer finishes into.
    type Table;
    /// Appends one row.
    fn row(&mut self, cells: &[CellWord]);
    /// Writes the shape's next column, whole (build 139's `push_const_col` and column copies).
    fn column(&mut self, cells: &[CellWord]);
    /// Appends the chosen rows and columns of another table, in one call; answers nothing.
    fn gather(&mut self, from: &impl TableRead, rows: &[RowNumber], columns: &[ColumnNumber]);
    /// Appends every row of another table; answers nothing.
    fn append(&mut self, from: &impl TableRead);
    /// Ends the write and answers the table.
    fn finish(self) -> Self::Table;
}

/// A fill: the one `dyn` sink, crossed once per column, because the language boundary cannot be generic.
pub trait TableFill {
    /// Borrows the store's spare column to fill.
    fn take(&mut self) -> Vec<CellWord>;
    /// Hands the filled column back as the shape's next column; it becomes the table's with no copy.
    fn column(&mut self, cells: Vec<CellWord>);
}

/// The hand-over's numbers for a carried table's run numbers, asked per File and Symbol cell during `pack`.
/// Implemented by application/project (the hand-over owns its files and words, build 139's `World::file` and `syms`).
pub trait CarryNumbers {
    /// The hand-over's number of a run file, made on first sight; refuses a file the run does not have.
    fn file(&mut self, file: CellWord) -> Result<CellWord, TableError>;
    /// The hand-over's word for a run word, made on first sight; refuses a word the run does not have.
    fn word(&mut self, word: CellWord) -> Result<CellWord, TableError>;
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

Under the test-only `fixtures` feature (api.txt, FACTORIES): `CountingStore::new()` (implements `Tables` and
`StoreFactory`; `crossings()` answers its `Crossings`), and the two case entries every store runs,
`tables::fixtures::contract::table_cases(&mut S, A)` and `store_factory::fixtures::contract::factory_cases(&F, A)`,
where `A: Fn() -> Count` reads the test binary's allocation count.

### 5.4 Key types

```rust
/// A step's column list, a value. `Send + Sync`; a clone is a reference count and copies no column.
pub struct Shape { /* private: the columns behind one `Arc<[ShapeColumn]>` */ }
impl From<Vec<ShapeColumn>> for Shape {}
impl Shape {
    /// The columns, in order.
    pub fn columns(&self) -> &[ShapeColumn];
    /// The one name lookup: the column with that name, or `NoSuchColumn`; called at prep, never per row.
    pub fn column_number(&self, name: NameText<'_>) -> Result<ColumnNumber, TableError>;
}

/// One column of a shape.
pub struct ShapeColumn {
    /// The column's name, checked once at prep.
    pub name: ColumnName,
    /// What its cells mean.
    pub kind: CellKind,
}

/// Which pieces a key can be in (build 139's `can_probe`).
pub enum KeyReach {
    /// The key names its file: only that file's pieces are read.
    FilePieces,
    /// Every piece is read.
    EveryPiece,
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
/// The job's active workers, which share the run's table memory (zero counts as one).
pub struct WorkerShare(pub Count);

/// The run's reserved words: the run word of each reserved or declared word and the absent word (build 139's
/// `public_word_ids` and `absent_word`). Built once per run by execute; a clone is a reference count.
pub struct ReservedWords { /* private: an `Arc` of the map and the absent word */ }
impl ReservedWords {
    /// No reserved word yet, and the run's absent word.
    pub fn new(absent: CellWord) -> Self;
    /// Records one reserved word's run word.
    pub fn reserve(&mut self, file_word: CellWord, run_word: CellWord);
}

/// How a filled Symbol column's file words become the run's (build 139's word cache inputs, `fact_view.rs:38-41`).
/// Execute makes one per run, clones it per file and adds each own word as the fills add them.
pub struct WordMap { /* private: the base words (shared), the own words, the reserved words */ }
impl WordMap {
    /// The base words' run numbers (indexed by base word, copied once) and the run's reserved words.
    pub fn new(base: WordRenumbering<'_>, reserved: ReservedWords) -> Self;
    /// Records one own word's run number; own words follow the base words in number.
    pub fn own(&mut self, file_word: CellWord, run_word: CellWord);
    /// A file word's run word: base or own by number, else its reserved run word, else the absent word.
    pub fn run_word(&self, file_word: CellWord) -> CellWord;
}

/// Why a table call refuses; every other call never fails.
pub enum TableError {
    /// The shape has no column of that name (`Shape::column_number`).
    NoSuchColumn {
        /// The name asked.
        name: ColumnName,
    },
    /// A fill with rows wrote a different number of columns than its shape has (`filled`).
    WrongColumnCount {
        /// The columns filled.
        filled: Count,
        /// The shape's columns.
        shape: Count,
    },
    /// A fill's columns differ in length (`filled`).
    UnequalColumnLengths,
    /// Two pieces of one population have different shapes (`population`).
    ShapesDiffer,
    /// A population holds more rows than a row number can reach (`population`).
    TooManyRows,
    /// A carried File cell names no file of the run (`CarryNumbers::file`).
    UnboundFile {
        /// The cell.
        file: CellWord,
    },
    /// A carried Node cell does not fit a position (`pack`).
    UnboundNode {
        /// The cell.
        node: CellWord,
    },
    /// A carried Symbol cell names no word of the run (`pack`, `CarryNumbers::word`).
    UnboundWord {
        /// The cell.
        word: CellWord,
    },
}
```

The full listing is `api.txt`.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-TABLE-01 | No signature MUST say how cells are stored (no `cols`, `cells`, `Vec<Vec<..>>`, `Vec<Value>`); the store's layout MUST NOT be reachable. | doctest `the_layout_cannot_be_reached`; the listing check |
| REQ-TABLE-02 | Writes, dedup and column reads MUST be one call per table; only `cell` and `at` are per cell. | tests `set_calls_allocate_per_set_not_per_cell`, `crossings_count_each_call_once`, `a_population_reads_its_pieces_in_file_order` |
| REQ-TABLE-03 | Readers and cursors MUST be `Copy`, so one with hidden state does not compile. | test `a_reader_and_a_cursor_are_copy` |
| REQ-TABLE-04 | A column name MUST be checked once, at prep, by the public `Shape::column_number`; reads MUST NOT fail. | tests `the_cell_at_a_column_is_the_value_there`, `a_column_past_the_row_is_refused` |
| REQ-TABLE-05 | Only a `Packed` table, a rule's `Answers` or a `Shape` MUST cross threads; a worker's tables MUST go back to its own pool. | tests `a_packed_table_reads_as_its_table`, `answers_read_as_the_located_table`, `a_shape_is_send_and_sync`, `a_fill_reuses_its_spare`, `set_calls_allocate_per_set_not_per_cell` |
| REQ-TABLE-06 | The store MUST be injected, never passed: a service is handed a `StoreFactory` at `new` and opens each worker's store in that worker's scratch; no call of another crate takes a store or is generic over one. | test `each_worker_store_runs_the_table_cases`; `checks/check-di.py` |
| REQ-TABLE-07 | `Shape::clone` MUST allocate nothing; `Tables::prepare` MUST keep a clone of the `Shape` and copy no column name or kind. | tests `a_cloned_shape_shares_its_columns`, `prepare_allocates_the_same_for_two_and_two_hundred_columns` |
| REQ-TABLE-08 | A filled Symbol cell MUST read as its run word through the map handed at `filled`, and a fill of the wrong shape MUST be refused. | tests `a_filled_symbol_cell_reads_as_its_run_word`, `a_fill_of_the_wrong_shape_is_refused`, `a_word_map_answers_base_own_reserved_and_absent_words` |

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
    Given a column holding the key in rows 2 and 5 and a list already holding row 9
    When matching is called with that key
    Then the list holds rows 2 and 5

  Scenario: A cloned table shares its cells
    Given a table of 100,000 rows
    When it is cloned and one handle is released
    Then the clone made no allocation and the other handle still reads every cell

Feature: Shapes

  Scenario: A shape crosses threads and clones for free
    Given a shape of 200 columns
    When it is cloned and prepared
    Then the clone and the prepared shape hold the same columns, and no column name or kind is copied
    And the shape is Send and Sync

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

  Scenario: Gathering and appending
    Given a table of ten rows
    When gather is called with rows 1 and 4 and columns 0 and 2, then append with a table of three rows
    Then the writer holds five rows: the two gathered, read by one cursor per column, then the three appended

  Scenario: Writing whole columns
    Given a writer for a shape of two columns
    When column is called twice with three cells each
    Then the finished table has three rows, the first call's cells in column 0 and the second's in column 1

  Scenario: A table kept past its step
    Given a prepared shape
    When write_retained opens a writer with room for 100 rows
    Then its columns are sized to exactly that room, not taken from the worker's pool

  Scenario: Release
    Given a written table and a filled table
    When release is called on each
    Then the written table's columns go back to the worker's pool and the filled table's to its shape's spare

Feature: Filling from a language

  Scenario: A fill reuses the store's spare
    Given a filler opened by write_filled for a language's fill
    When take lends a spare column and column hands it back filled, and filled ends the fill
    Then the column becomes the table's with no copy, and after release the next fill of that shape allocates nothing

  Scenario: A filled Symbol cell reads as its run word
    Given a word map made from three base words and the run's reserved words
    And a Symbol column filled with a base word, a new own word, a reserved word and NO_SYMBOL
    When the own word is added to the map after the fill and filled ends the fill with that map
    Then the cells read as the base word's run word, the own word's run word, the reserved run word and the absent word
    And a Node cell reads as its position, without its file half

  Scenario: A fill of the wrong shape
    Given a filler for a shape of three columns
    When two columns of rows are filled, or three columns of different lengths
    Then filled refuses with WrongColumnCount or with UnequalColumnLengths

Feature: Crossing workers

  Scenario: A packed table reads as its table
    Given a worker's table, its file's number, the columns the cut reads and the hand-over's numbers
    When pack is called
    Then each read column reads the same cells, a column not read reads the absent word in every row
    And File cells read the hand-over's file numbers, Node cells the hand-over's file with their position
    And Symbol cells the hand-over's words, and the packed form can be sent to another thread

  Scenario: Renumbering a carried block
    Given a packed block with File, Node and Symbol cells
    When renumber is called with the file and word maps
    Then each File cell and each Node cell's file half is read through the file map, each Symbol cell through the
      word map, the block's file through the file map, and the absent word and every other cell are unchanged

  Scenario: A population reads its pieces in file order
    Given three packed pieces from three files
    When population is called with them in file order
    Then the table reads the pieces in place, in that order, none copied
    And pieces of two shapes are refused with ShapesDiffer

  Scenario: A key reads only its file's pieces
    Given a population of three files' pieces and a Node column
    When reach is asked for that column and pieces for a key of the second file
    Then reach answers FilePieces and pieces hands out the second file's pieces only, each read in place

  Scenario: Answers
    Given a rule's kept rows in one file, typed by execute
    When execute writes each row through write_answers and finishes it
    Then the packed answers read every cell of every kind as written

Feature: One store per worker

  Scenario: Each worker opens its own store
    Given a StoreFactory handed to a service at new
    When two workers each call worker with the job's share
    Then each gets its own store on its own thread and both pass the table cases
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| row 18: answers leave a file packed per rule (peak 1,845.1 -> 1,510.0 MiB; retained answer rows 329,091,157 -> 58,324,039 bytes) | the store | `Tables::Answers`, `write_answers` |
| row 23: shared project populations (132.153 -> 120.127 CPU-s, peak 9,487.7 -> 1,874.2 MiB; then project 29.306 -> 3.565) | the store | `Tables::population(&[&Packed])`, `pieces`, `reach`: pieces read in place |
| row 22: a file's columns and indexes set up once (set-ups 557,238 -> 24,973) | the store | `matching` |
| row 25: provider columns lent without a copy (start-up django 166.1 -> 77.6 ms) | the store | `TableFill::column` |
| row 30: a join reads the base view in place (fixed cost a call -8.0 to -17.7%) | operators | `TableRead` cursors and `matching` |
| row 32: a row-id list borrows the language's index (rows entered 369.5 M -> 0.25 M) | operators | `matching(column, key, into)` |
| row 37: tables released on the worker that made them (jemalloc -14 to -17%) | the store | `Tables::release` |
| row 39: a language's reads cross as whole columns (django 16.29 -> 13.93 CPU-s) | the store | `TableRead::column`, `TableFill`, `write_filled` with `WordMap` |
| row 54: the pool budget divided among active workers (ten workers, peak down 7 to 10%) | the store, the scheduler | `StoreFactory::worker(WorkerShare)` |
| rows 42, 43: kernels prepared once per step (django 32.68 -> 24.82 CPU-s; select 17.30 -> 16.73 s) | operators | readers generic over `R: TableRead`, cursors |
| table spike C2: a shared `Shape` (the copy per prepare cost fastapi `core` +0.20%, `alloc` +0.65%; dagster peak +0.64 to +1.18%) | this crate's `Shape`, the store's `PreparedShape` | `Shape: Clone` a reference count, `prepare` keeping a clone (REQ-TABLE-07) |

| Mechanism it must not change | Why |
|---|---|
| M1: answers packed per rule per file | row 18 |
| M3: `pack` as build 139's `World::carry`, once per file per crossing, handed the file, the read columns and the hand-over's numbers | the sendable form; row 7's columns with no payload |
| M4: `renumber` as `CarriedBlock::receive`; a packed table is never re-owned as a worker's table | the coordinator's one re-numbering per block |
| M5: `Population` over packed pieces | row 23 |
| M6: the keyed antijoin reads its keys by cursor inside the kernel; no column is copied out of the store | no-cell-copies holds |
| M13: a filled Symbol column is read through the word map as `fact_view` reads it (base or own word, else reserved, else absent) | row 39 |
| M25: variant C (`Reader<'t>: TableRead + Copy`, `ColumnRead: Copy`, `prepare` once per step, `write(&Prepared, RowCount)`, `distinct` in the store) | measured: -0.068% fastapi, -0.294% dagster |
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
| none in this crate | the store is built by outbound/store (`Stores`, implementing `StoreFactory` as `Stores::worker(WorkerShare)`; `impl ryo_table::Tables for Store`) | the edges hand the factory to execute (`ScanEnv::Stores`), project (`CrossFileUseCaseImpl<E: CrossFileEnv>`) and operators (`FileBuffers::open`) |
| `Shape::from(Vec<ShapeColumn>)` (value) | the step's columns | plan, at prep |
| `ReservedWords::new` (value) | the run's absent word, then `reserve` per reserved word | execute, once per run |
| `WordMap::new` (value) | the base words' run numbers and the run's `ReservedWords` | execute, when the base changes; cloned per file, `own` per own word |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a store, a pool, a clock, a measuring tool, a global | the store through `StoreFactory::worker`, opened in the worker's scratch |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| none in this code | `fixtures` stays a test-only feature: the case files every store runs |
| `Table::retained` against `with`/`with_rows` chosen at the call site | the two calls `write_retained` and `write` |

| Measuring point | Where | Rows in / out |
|---|---|---|
| none | the crate holds no code that runs; every point of the contract is placed by its implementer in `ryo_store` (`StorePoint`: `store.tables.*`, `store.writer.*`, `store.fill.*`) | no |

Places with deliberately no point: `cell`, `ColumnRead::at` (per cell), `matching` and `TableWrite::row` (per row),
`WordMap::own`, `WordMap::run_word` and `ReservedWords::reserve` (per token). The crate's own bench,
`benches/performance.rs`, times its values (`shape/from`, `shape/columns`, `shape/clone`, `word_map/new`,
`word_map/own`, `word_map/run_word`) at N and 4N; the contract's calls are benched by the store's bench through
`Stores`.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Should the interface show how cells are stored? | no: logical words only (no `cols`, no `cells`); the store is handed in | Accepted | a second store swaps in at the edge with no contract change |
| 2 | Is `table` its own crate in the domain layer? | yes | Accepted | the kernels in domain never import the store |
| 3 | The whole listing against build 139 | variant C plus build 139's moved hand-over and answers (`pack`, `renumber`, `population`, `Answers`, `write_retained`, `write_filled`) at +0.2% instructions or less on fastapi and dagster, same findings | Measured | a check at the gate, not a choice; variant C was 0.07% and 0.29% faster; variant C's count was INVALID by its own fastapi noise rule, and spike C2 failed the per-crate and peak bars; S1 (bead .121) re-measures |
| 4 | Where typed cells (`Value`) and their word encoding live | on relations, final | Made | every listing names `ryo_relations::FileId`/`NodeId`; this crate keeps `CellWord` and `CellKind` only |
| 5 | The packed form and opening a tree | `Tables::Packed` is build 139's `population::Block` made by `pack`; `renumber`, `Answers` and `write_answers` as build 139 (M3, M4, M1); opening a tree is `ryo_tree::FileTree::writer` | Made | move, don't redesign; row 18's peak 1,510.0 MiB and 58,324,039 retained bytes held |
| 6 | Removing duplicate rows | the table's `Tables::distinct`; operators decide when a step is a set | Accepted | confirmed by variant C |
| 7 | Tables and the tree in one crate? | split: the tree is `domain/tree` | Made | a tree change never reopens the measured table contract |
| 8 | How is a `Shape` shared? | behind one `Arc`: `Clone` a reference count, `Send + Sync`; `prepare` keeps a clone and copies no column (REQ-TABLE-07) | Made | the C2 spike's copy cost fastapi `core` +0.20% and dagster peak up to +1.18%; operators' `PreparedProgram` is `Send + Sync` and holds shapes |
| 9 | What is `pack` handed? | what build 139's `World::carry` reads: the file's number, the columns the cut reads, and the hand-over's numbers through `CarryNumbers` (implemented by project); `pack` refuses an unbound cell | Made | the moved loop (frontier.rs:304-405) reads them per cell in one pass; no second pass, no copy |
| 10 | When does the store get the word map? | when the fill ends: `write_filled` answers a `Filler`, `filled(Filler, &WordMap)` ends it; the map holds the base and own words, the reserved words and the absent word, read by `run_word` | Made | build 139 snapshots the map at bind, after the fill added the file's words (packet.rs:93, :104-120) and reads three things (fact_view.rs:38-41) |
| 11 | Is the name lookup public? | yes: `Shape::column_number` and `TableError`; operators' prep resolves every column name through it | Made | one lookup (finish.rs:276-278), not a second in operators; a private one is dead code |
| 12 | Does `matching` clear the caller's list? | yes: it replaces what the list holds | Made | build 139's `matching_rows` clears first (population.rs:458), and the select kernel reuses one list across keys on that (select_kernel.rs:966-968) |
| 13 | Who types a kept row's cells? | execute, writing each typed row once into the packed answer rows (`write_answers`) | Made | `typed` reads the run's paths and texts (answer.rs:293-340), which the store may not import; one write per kept row, as `typed` builds `Row.words` |
| 14 | How does a kernel read a population? | by its pieces in hand: `pieces(table, column, key)` and `reach`; a whole read reads the population's `full()` | Made | build 139's `find`, `contains_keys`, `neighbors`, `probe` loop over pieces (population.rs:490-567; keyed.rs:80-87; antijoin_kernel.rs:93-104; finish.rs:3430-3432) and `make_` reads `full()` (finish.rs:1724-1727) |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| the narrowed spike's price of the keyed antijoin's cursor read against build 139's copy (finish/antijoin_kernel.rs:130-133) | bead .121 | measured at the gate with the whole listing |
| `ryo_table::Shape` shares its name with main's expression-shape index | none | kept: no drafted listing names the other |
| row 13's shared prepared set | later perf iteration | not carried in this build |
| every listing line that names a `ryo_table` type is UNPROVEN until S1 passes (gate-outcome.md:699-703) | bead .121 | the narrowed spike re-measures the contract |
| the shared `Shape` fix of spike C2 was never rebuilt and measured | bead .121 | measured with S1 |
| the store's one-enum reader (sheet.md:940-942) | outbound/store build | not measured |
