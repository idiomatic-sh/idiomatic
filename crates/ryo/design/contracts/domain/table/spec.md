# table: Technical Requirements

## Table crate directory structure

```text
idiomatic-sh-ryo-table/
├── Cargo.toml
├── LICENSE
├── README.md
├── benches/
│   ├── performance.rs
│   ├── suites.rs
│   └── suites/
│       ├── row_key.rs
│       ├── row_lookup.rs
│       └── table.rs
├── src/
│   ├── lib.rs
│   ├── row_key.rs
│   ├── row_lookup.rs
│   ├── store_factory.rs
│   ├── table.rs
│   ├── row_key/
│   │   ├── constants.rs
│   │   ├── service.rs
│   │   ├── service_test.rs
│   │   ├── types.rs
│   │   └── types_test.rs
│   ├── row_lookup/
│   │   ├── constants.rs
│   │   ├── service.rs
│   │   ├── service_test.rs
│   │   ├── types.rs
│   │   └── types_test.rs
│   ├── store_factory/
│   │   ├── interface.rs
│   │   └── types.rs
│   └── table/
│       ├── constants.rs
│       ├── errors.rs
│       ├── errors_test.rs
│       ├── interface.rs
│       ├── interface_test.rs
│       ├── schema.rs
│       ├── schema_test.rs
│       ├── service.rs
│       ├── service_test.rs
│       ├── types.rs
│       └── types_test.rs
└── tests/
    ├── allocations.rs
    ├── contracts.rs
    ├── fixtures/
    │   └── row_lookup/
    │       ├── dagster/
    │       │   ├── case.toml
    │       │   └── index.bin
    │       ├── django/
    │       │   ├── case.toml
    │       │   └── django-index.bin
    │       ├── ruff/
    │       │   ├── case.toml
    │       │   └── index.bin
    │       └── vscode/
    │           ├── case.toml
    │           └── index.bin
    ├── suites/
    │   ├── allocations.rs
    │   ├── contracts.rs
    │   ├── row_key/
    │   │   ├── allocations.rs
    │   │   └── allocations_suite.rs
    │   ├── row_lookup/
    │   │   ├── allocations.rs
    │   │   ├── allocations_suite.rs
    │   │   ├── contract.rs
    │   │   └── contracts_suite.rs
    │   ├── store_factory/
    │   │   ├── contract.rs
    │   │   └── contracts_suite.rs
    │   ├── table/
    │   │   ├── allocations.rs
    │   │   ├── allocations_suite.rs
    │   │   ├── contract.rs
    │   │   └── contracts_suite.rs
    │   ├── table_crossing/
    │   │   ├── contract.rs
    │   │   └── contracts_suite.rs
    │   ├── table_fill/
    │   │   ├── allocations.rs
    │   │   └── allocations_suite.rs
    │   ├── table_handoff/
    │   │   ├── allocations.rs
    │   │   └── allocations_suite.rs
    │   ├── table_interface/
    │   │   ├── contract.rs
    │   │   └── contracts_suite.rs
    │   ├── table_population/
    │   │   ├── contract.rs
    │   │   └── contracts_suite.rs
    │   └── table_projection/
    │       ├── allocations.rs
    │       └── allocations_suite.rs
    ├── support.rs
    └── support/
        ├── store_factory.rs
        ├── stored_read.rs
        ├── table_read.rs
        ├── table_write.rs
        ├── tables.rs
        ├── row_lookup/
        │   └── builder.rs
        ├── store_factory/
        │   └── fake.rs
        ├── stored_read/
        │   └── fake.rs
        ├── table_read/
        │   └── fake.rs
        ├── table_write/
        │   └── fake.rs
        └── tables/
            ├── builder.rs
            ├── fake.rs
            └── recorder.rs
```

The native contract and allocation entry points retain every work-order test name. The five modules under their
matching suite own assertions about crossings, population, fills, handoff and projection. The allocations entry point
isolates each DHAT test in its own one-thread process. Its row_lookup suite checks zero new allocations when rebuilding a warm dense or sparse index. The support wiring is shared with source-local port tests.
Builders construct fixture rows and decode the recorded Django index. The reader, writer and stored-reader fakes
implement their named port; the tables recorder counts observed calls.

### Source role ownership

| Concept | Data or contract | Operations and their owner |
|---|---|---|
| `table` | Row and column contracts and their schemas. | Validate and use table structure and translate words. |
| `row_key` | Inline keys and their representations. | Choose storage, borrow and hash keys. |
| `row_lookup` | ColumnIndex and its reusable workspace. | Build postings and probe rows. |
| `store_factory` | Worker-share data and the store factory interface. | The factory implementation belongs to the concrete storage adapter. |

The first tree is the package inventory. Use the [domain role rules](../../PATTERN.md#62-domain-roles-and-operation-ownership)
for each role. The destination columns in [moves.tsv](moves.tsv) and [tests.tsv](tests.tsv) locate implementation and proof.


Implemented layout for `crates/ryo/crates/domain/idiomatic-sh-ryo-table/`. Keep existing `src/**/*_test.rs`
unit tests beside their role files. `tests/contracts.rs` loads the three public contract suites.
Each case is an ordinary, directly selectable Rust `#[test]` function. Test suites require no common
`TestCase` trait. `ReplayCase` belongs to the production-operation performance replays under `benches/suites/`.

`tests/allocations.rs` is the single DHAT binary. It loads the table and row-key allocation suites,
installs the allocator once and launches each selected proof in its own single-threaded libtest child process. The row-key suite checks both
allocated blocks and bytes on either side of inline capacity.

The private tables fake owns reader, writer, packed state and crossing counters. The factory fake
implements the worker-opening port. The fixture directory holds data and provenance. The contract
suite and replay both read the recorded Django keys and expected rows from the same files.
The shared dev runner owns report parsing and its paired/invalid-median regression test.

See the [domain test suite conventions](../../PATTERN.md#domain-test-suites).

Each concept with a `service.rs` has a matching bench file. `table/schema.rs` declares the shared
shape and has its own unit tests. A schema alone creates no replay obligation. Likewise,
`store_factory/` declares a port and types. The concrete store owns the replay for opening a worker.

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.5 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.4 | the crate's build | open |

## 1. Purpose

`ryo_table` says what a table is (columns, their kinds, rows, cells) in logical words only, and nothing about how cells
are laid out. It holds no data and runs no code beyond its values' own calls: it is the store's contract (`Tables` and
its handles), the contract of the factory that opens one store per worker (`StoreFactory`), the plain words every
crate names (`CellWord`, `CellKind`, `Shape`, `WordMap`, `Position`, `Offset`, `NO_SPAN`), and the two values every
keyed kernel shares, moved whole from build 139: one column's index (`ColumnIndex`) and a row's inline key
(`InlineKey`). The store implements the contract and every other crate reads through it, so the kernels in the domain
layer never import the store, and a second store can swap in at the edge with no contract change.

## 2. Scope

| In | Out |
|---|---|
| the store's contract: `Tables`, `TableRead`, `ColumnRead`, `TableWrite`, `TableFill` | how cells are stored, the pool, packing: outbound/store |
| opening one store per worker: `StoreFactory`, `WorkerShare` | when a step is a set, the kernels: domain/operators |
| a step's column list: `Shape`, shared, with the one name lookup (`column_number`) | typed cells (`Value`, `to_bits`, `from_bits`, `NodeId`, `FileId`): domain/relations |
| the word map a filled Symbol column is read through (`WordMap`, `ReservedWords`) | building the word map from the dictionaries: application/execute |
| the refusals of a fill, a carry and a population (`TableError`) | the hand-over's file and word numbers: cross_file’s private worker-transfer mapper |
| the cell words both table and tree name: `Position`, `Offset`, `ByteSpan` with `NO_SPAN`, `Count`, `NameText`, `Half` | a file's syntax tree: domain/tree |
| one column's index (`ColumnIndex` with `key_of`, `IndexSpare`, `IndexKey`) and a row's inline key (`InlineKey`) | when an index is built and kept, grouping lists: the store, operators |
| private table tests, replay cases and the index-build point | measurement of concrete store operations: outbound/store |

## 3. Definitions

| Term | Meaning |
|---|---|
| cell word | one cell's 64-bit value (`CellWord`); its meaning comes from the column's `CellKind` |
| set | one whole table handled by one call (a write, a dedup, a column read) |
| reader | a `Copy` handle that reads one table (`Tables::Reader`); it borrows its table |
| cursor | a `Copy` handle on one column (`ColumnRead`); `at` reads one row |
| prepared shape | the store's form of a step's column list, made once per step at prep |
| packed table | a file's table in the form that leaves its worker (`PackTables::Packed`, build 139's carried block, `CarriedBlock` and `SharedBlock`) |
| answers | a rule's kept rows in one file, packed (`Tables::Answers`, build 139's packed answer rows) |
| population | the cross-file run's input: packed pieces read in place in file order |
| renumber | the coordinator's one re-numbering of a carried block's File cells, Node cells' file half and Symbol cells |
| filler | a language's fill of one relation in one file (`Tables::Filler`), validated by `filled` before binding |
| word map | a file's map from its words to the run's: base words, own words, reserved words, the absent word (`WordMap`) |
| room | the row count a caller expects when it opens a writer (0: unknown) |
| column index | one or several columns' rows by key, built once and borrowed (`ColumnIndex`, build 139's `Index`) |
| index spare | the buffers of given-back indexes, held per worker by the index's holder (`IndexSpare`) |
| inline key | a row's cells as a set or map key, held inline up to four cells (`InlineKey`) |
| build 139 | the perf branch tip, commit 2a207464c, the baseline every gate compares against |
| NF | a gate cell's measured noise floor (nf139) |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| instrumentation (the shared Instruments trait) | rustc-hash =2.1.3 (build 139's `FxHashMap`), zerocopy =0.8.63 (allocation-free bulk slice hashing), strum =0.27.2 (the stable emitted point name), thiserror =2.0.20 (messages attached to refusal variants); dev: the shared replay runner, serde, serde_json, dhat =0.3.3 (the allocation binary's counter, build 139's), divan =0.1.21 | the store (implements), operators, plan, programs, ryoql, the screen, execute, project, lint, relations, tree, the language crates, the SDK, the command line | one table open per set, one cursor per column, take and submit per filled column, probe per key, predicate per candidate, row write per row, cell/at per accessed cell |

## 5. Contract

### 5.1 Use cases (what the crate offers)

The use cases are the words other crates' signatures name; the contract proper is the port the store implements (5.2).

```rust
/// An element's id in a file's tree; a node cell holds one.
pub struct Position(u32);
/// A byte offset in a file.
pub struct Offset(u32);
/// A byte span in a file; a span cell holds one.
pub struct ByteSpan {
    /// Where the span starts.
    pub start: Offset,
    /// Where the span ends.
    pub end: Offset,
}
/// A borrowed text, the cell words' one text type.
pub struct NameText<'a>(&'a str);
/// One half of a cell word.
pub struct Half(u32);
/// An absent location (`start` past `end`), so it never denotes source bytes (build 139's `NO_SPAN`).
pub const NO_SPAN: ByteSpan = ByteSpan { start: Offset::from_le_bytes([255; 4]), end: Offset::from_le_bytes([0; 4]) };
/// The coordinator's map from a carried block's file numbers to the run's, for `renumber`.
pub struct FileRenumbering<'a>(pub &'a [Half]);
/// The map from a file's or a block's word numbers to the run's, for `renumber` and `WordMap`.
pub struct WordRenumbering<'a>(pub &'a [Half]);
```

### 5.2 Ports (what the crate needs or implements)

```rust
/// Storage operations used when preparing a file's carried blocks.
pub trait PackTables {
    type Table: Clone;
    type Packed: StoredRead + Send + Sync + 'static;
    fn columns<'t>(&self, table: &'t Self::Table) -> impl TableColumns + Copy + 't + use<'t, Self> where Self: 't;
    fn pack(&mut self, table: &Self::Table, origin: CellWord, columns: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>)
        -> Result<Self::Packed, TableError>;
}

pub enum PackedColumn {
    Original,
    Constant(CellWord),
    Translated(Vec<CellWord>),
}

/// The store's contract: what a table is to every caller. Implemented by outbound/store; callers are generic over
/// `S: Tables`, never `dyn`, so the store is fixed at build time and per-cell reads cost no indirect call.
pub trait Tables: PackTables {
    /// Keyed worker reader, borrowing the table.
    type Reader<'t>: TableRead + Copy where Self: 't;
    fn read<'t>(&self, table: &'t Self::Table) -> Self::Reader<'t> where Self: 't;
    /// The store's form of a step's column list; it keeps a clone of the step's `Shape`.
    type Prepared;
    /// A table being written; also the sink a host or project fill writes.
    type Writer: TableWrite<Table = Self::Table> + TableFill;
    /// A language's fill being written: validated by `filled` before binding.
    type Filler: TableFill;
    /// A rule's kept rows in one file, packed (build 139's packed answer rows).
    type Answers: StoredRead + Send + Sync + 'static;
    /// A writer of a rule's kept rows straight into their packed form.
    type AnswerWriter: AnswerWrite<Table = Self::Answers>;
    /// The pieces of a table a key can be in, each a reader of the shared shape.
    type Pieces<'t>: Iterator<Item = Self::Reader<'t>> where Self: 't;
    /// Prepares a step's shape, once per step per worker: keeps a clone of the shape, copies no column name or kind.
    fn prepare(&mut self, shape: &Shape) -> Self::Prepared;
    /// Reserves room on the ordinary writer open in one batch of full-width columns.
    fn write(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Writer;
    /// Opens the writer using row capacity and prefix width from source metadata, including empty inputs.
    /// The caller can append the source or gather selected rows. Computed tails supply their own storage.
    fn write_prefix(&mut self, shape: &Self::Prepared, source: &impl StoredRead) -> Self::Writer;
    /// Opens a writer for a table kept past its step: columns at exactly that room, not from the pool.
    fn write_retained(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Writer;
    /// Opens a language's fill of a step's shape; its columns come from the shape's spare.
    fn write_filled(&mut self, shape: &Self::Prepared) -> Self::Filler;
    /// Shares a structurally valid provider fill until the worker requests its bound view.
    type Validated: Clone;
    /// Checks nonempty width and all lengths against the first column before publishing the slot.
    fn filled(&mut self, fill: Self::Filler) -> Result<Self::Validated, TableError>;
    /// Lends original provider words for sequential extent checks in catalog order. Postings belong to the bound table.
    fn raw<'t>(&self, slot: &'t Self::Validated) -> impl TableColumns + Copy + 't + use<'t, Self> where Self: 't;
    /// Moves one snapshot into the slot on its first nonempty answered whole Symbol bind.
    fn bind_words(&mut self, slot: &Self::Validated, make: impl FnOnce() -> WordMap);
    /// Shares the bound view after all extent checks succeed.
    fn bound(&self, slot: &Self::Validated) -> Self::Table;
    /// Rows as a set: first of equal rows kept, in order; the same table back if none repeats. Once per set.
    fn distinct(&mut self, table: Self::Table) -> Self::Table;
    /// Traverses sorted unique words independently of the table and worker borrow.
    type DistinctKeys: ExactSizeIterator<Item = CellWord> + Clone + 'static;
    /// Shares the backing until the final handle drops, allowing one recursive batched probe.
    fn each_key(&self, table: &Self::Table, column: ColumnNumber) -> Self::DistinctKeys;
    /// Compares schema presence, row count and ordered pieces by length, home, shared identity or equal values.
    fn same_rows(&self, left: &Self::Table, right: &Self::Table) -> PopulationEquality;
    /// Hands a table back to the worker's pool when done (a filled table's columns to its shape's spare).
    fn release(&mut self, table: Self::Table);
    /// Re-numbers a carried block once (build 139's `CarriedBlock::receive`): File cells and the file half of Node
    /// cells through `files`, Symbol cells through `words`, the block's file through `files` (an empty block's is 0,
    /// population.rs:663-667); the absent word and Span, Number and Flag cells unchanged.
    fn renumber(&mut self, packed: Self::Packed, files: FileRenumbering<'_>, words: WordRenumbering<'_>)
        -> Self::Packed;
    /// The cross-file run's input: the packed pieces in file order, read in place, none copied, of the step's
    /// prepared shape. Compare every provider (even empty) to the first; refuse ProviderShapesDiffer before checking
    /// the accumulated schema against the step (ShapesDiffer). Only checked usize row addition yields TooManyRows;
    /// convert to u32 only for an indexed ordinal. Empty pieces establish schema but add no rows;
    /// zero pieces answer an empty table of the step's shape (`Population::default()`, frontier.rs:248).
    fn population(&mut self, shape: &Self::Prepared, pieces: &[&Self::Packed]) -> Result<Self::Table, TableError>;
    /// Opens the packed answer rows of one rule in one file; execute writes each kept row once, typed (build 139's
    /// `typed` building `Row.words`, answer.rs:293-340).
    fn write_answers(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::AnswerWriter;
    /// The pieces a key of `column` can be in, each read in place (build 139's `Population::find`): on a population,
    /// the key's file's pieces when `reach` answers `FilePieces` and the key is not the absent word, else every piece
    /// (population.rs:499, :519-525); any other table is its one piece.
    fn pieces<'t>(&self, table: &'t Self::Table, column: ColumnNumber, key: CellWord) -> Self::Pieces<'t>
        where Self: 't;
    /// Whether a key of `column` names its file (build 139's `Population::can_probe`); a table that is not a
    /// population answers `EveryPiece`.
    fn reach(&self, table: &Self::Table, column: ColumnNumber) -> KeyReach;
}

/// Provides sequential reads on workers and on sendable packed and answer handles.
pub trait StoredRead {
    /// Logical width includes the two location columns on an answer.
    fn width(&self) -> Count;
    /// Identifies the encoding at this position.
    fn kind(&self, column: ColumnNumber) -> CellKind;
    /// Counts rows without narrowing their exclusive bound.
    fn rows(&self) -> RowCount;
    /// Reads the named cell in place.
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord;
}
/// Opens one cursor per scanned column, including on an unbound provider fill.
pub trait TableColumns: StoredRead {
    /// Borrows one column for repeated reads.
    type Cursor<'c>: ColumnRead where Self: 'c;
    /// Opens a cursor once for this column.
    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_>;
}
/// Adds keyed operations on a bound worker table.
pub trait TableRead: TableColumns {
    /// Replaces what `into` holds with the rows whose cell in `column` is `key`, in row order: a population's
    /// whole-key read over its pieces (build 139's `matching_rows`, which clears first, population.rs:449-460).
    fn matching(&self, column: ColumnNumber, key: CellWord, into: &mut Vec<RowNumber>);
    /// The rows the table's own index holds for the key, borrowed (build 139's `Index::get`, finish.rs:3901-3911); a
    /// table with no index of its column builds it on the first ask, as `table_index` does. Per key; copies nothing.
    fn rows_of(&self, column: ColumnNumber, key: CellWord) -> MatchedRows<'_>;
    /// Calls `hit` on each row holding the key, in row order, and stops at the first `Hit` (build 139's
    /// `ColumnBlock::find`, population.rs:288-338). Constant mismatch visits no rows; equality calls the
    /// predicate in order to first Hit or exhaustion without an index or repeated primary-key comparison.
    fn find(&self, column: ColumnNumber, key: CellWord, hit: impl FnMut(RowNumber) -> RowHit) -> RowHit;
}

/// A cursor on one column; `Copy`, so a cursor built per cell is a register copy.
pub trait ColumnRead: Copy {
    /// The cell at a row.
    fn at(&self, row: RowNumber) -> CellWord;
}

/// Writing one table, per set: a writer is filled by whole rows (`row`) or by columns: `gather`/`append` fill its
/// first columns from a source and `column` adds each further whole column, moved in (build 139's extend,
/// span-between, span-bounds, replace: finish.rs:2072-2089, :2253-2303).
pub trait TableWrite {
    /// The table the writer finishes into.
    type Table;
    /// Appends one row.
    fn row(&mut self, cells: &[CellWord]);
    /// Moves the completed vector into the next column, as out.cols.push(col) does in finish.rs:2257–2263.
    /// M16 places those cells in the store (mechanisms.md:455–457). Taking the Vec avoids a second payload copy.
    fn column(&mut self, cells: Vec<CellWord>);
    /// Appends the chosen rows of the named source columns, which fill the writer's first columns, in one call.
    fn gather(&mut self, from: &impl TableColumns, rows: &[RowNumber], columns: &[ColumnNumber]);
    /// Appends every row of another table into the writer's first columns.
    fn append(&mut self, from: &impl TableColumns);
    /// Ends the write and answers the table.
    fn finish(self) -> Self::Table;
}

/// A packed answer writer takes ownership of each published row and its location.
pub trait AnswerWrite {
    /// The packed rows this writer publishes.
    type Table;
    /// Moves the box into Row.words and stores the location beside it. M1 specifies the boxed layout
    /// (mechanisms.md:229–232) and one write per kept row (mechanisms.md:238–241).
    fn answer(&mut self, words: Box<[CellWord]>, location: AnswerLocation);
    /// Publishes the accumulated rows with their recorded locations.
    fn finish(self) -> Self::Table;
}
/// The location retained with an answer row.
pub struct AnswerLocation {
    /// The located line.
    pub line: Half,
    /// The located column.
    pub column: Half,
}
/// Repeat comparison of two populations.
pub enum PopulationEquality {
    /// Both populations agree for repeat admission.
    Same,
    /// Their schema, size, home or contents differ.
    Different,
}
/// A fill: the one `dyn` sink, crossed twice per column, because the language boundary cannot be generic.
pub trait TableFill {
    /// Takes ownership of a cleared spare vector so the filler can reuse its capacity.
    fn take(&mut self) -> Vec<CellWord>;
    /// Hands the filled column back as the shape's next column; it becomes the table's with no copy.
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

None. `table/interface.rs` and `store_factory/interface.rs` declare the store and factory contracts; an edge builds the store (outbound/store),
which implements `Tables` and `StoreFactory`, and hands it in. Callers are generic over `S: Tables`, never `dyn`, except
`TableFill`.

The contract and allocation targets share private fakes from `tests/support/`. The public library exports
production code only.

### 5.4 Key types

```rust
/// A step's column list, a value. `Send + Sync`; a clone is a reference count and copies no column.
pub struct Shape { /* private: a single Arc shares the adopted, capacity-trimmed declarations and any derived lookup index */ }
impl From<Vec<ShapeColumn>> for Shape {}
// Implemented by table::service.
/// The columns in source order.
pub fn columns(shape: &Shape) -> &[ShapeColumn];
/// Resolve a name at preparation time. An unknown name returns `NoSuchColumn`.
pub fn column_number(shape: &Shape, name: NameText<'_>) -> Result<ColumnNumber, TableError>;

/// One column of a shape.
pub struct ShapeColumn {
    /// The column's name, checked once at prep.
    pub name: ColumnName,
    /// What its cells mean.
    pub kind: CellKind,
}

/// The rows of one key, borrowed from a table's or an index's own row list.
pub struct MatchedRows<'a>(pub &'a [RowNumber]);

/// Whether a probed row is the one sought; `Hit` stops `find`.
pub enum RowHit {
    /// The row is the one sought: stop.
    Hit,
    /// Go on to the next row.
    Miss,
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
pub struct CellWord(u64);
/// A column's name.
pub struct ColumnName(Box<str>);

/// A column's place in a shape.
pub struct ColumnNumber(u32);
/// A row's place in a table.
pub struct RowNumber(u32);
/// A number of rows (also a writer's room).
pub struct RowCount(usize);
/// A count of things.
pub struct Count(usize);
/// The job's active workers, which share the run's table memory (zero counts as one).
pub struct WorkerShare(pub Count);

/// The run's reserved words: the run word of each reserved or declared word and the absent word (build 139's
/// `public_word_ids` and `absent_word`). Built once per worker run by execute; a clone is a reference count.
pub struct ReservedWords { /* private: an `Rc` of the map, as build 139's, and the absent word */ }
// Implemented by table::service.
/// No reserved word yet, and the run's absent word.
pub fn reserved_words(absent: CellWord) -> ReservedWords;
/// Records one reserved word's run word.
pub fn reserve(reserved: &mut ReservedWords, file_word: CellWord, run_word: CellWord);

/// How a filled Symbol column's file words become the run's (build 139's word cache inputs, `fact_view.rs:38-41`).
/// At the first nonempty symbolic bind per slot, snapshot compact base and own run ids after provider return.
pub struct WordMap { /* private: base plus own as Vec<u32>, the shared reserved map and absent u32 */ }
// Implemented by table::service.
/// The base words' run numbers (indexed by base word, copied into the slot snapshot) and the run's reserved words.
pub fn word_map(base: WordRenumbering<'_>, reserved: ReservedWords) -> WordMap;
/// Records one own word's run number; own words follow the base words in number.
pub fn own(map: &mut WordMap, file_word: CellWord, run_word: CellWord);
/// A file word's run word: base or own by number, else its reserved run word, else the absent word.
pub fn run_word(map: &WordMap, file_word: CellWord) -> CellWord;

/// One or several columns' rows by key, built once per table and column set, borrowed by key (build 139's `Index`,
/// finish.rs:3787-3912): dense offsets when the keys are small, else a flat hash of each key's run of rows.
pub struct ColumnIndex { /* private: as build 139's `Index`, its rows as `RowNumber` */ }
/// The concrete row lookup service holds the kit selected when its owner is constructed.
#[derive(Clone, Copy, Debug)]
pub struct IndexBuilder<I> { instruments: I }
impl<I: Instruments> IndexBuilder<I> {
    pub const fn new(instruments: I) -> Self;
    /// One key per source row. The iterator length must fit the 32-bit posting offsets.
    pub fn build(&self, keys: impl ExactSizeIterator<Item = IndexKey>, spare: &mut IndexSpare) -> ColumnIndex;
}
// Pure row lookup operations remain module functions.
/// Borrows the key's matching rows in source order.
pub fn get(index: &ColumnIndex, key: IndexKey) -> MatchedRows<'_>;
/// Returns retained buffers within the existing caps.
pub fn give_back(index: ColumnIndex, spare: &mut IndexSpare);
/// Computes the key of a row's cells.
pub fn key_of(cells: impl Iterator<Item = CellWord>) -> IndexKey;
/// The buffers of given-back indexes and the build scratch, held per worker by the index's holder (build 139's
/// thread-locals `IX_SCRATCH` and `IX_KEPT`, finish.rs:3794-3798); defined in `row_lookup/types.rs`.
pub struct IndexSpare { /* private */ }
/// The key an index hashes: one column's cell word, or `ryo_table::row_lookup::service::key_of` several.
pub struct IndexKey(u64);

/// A row's cells as a set or map key, inline up to four cells (build 139's `inline_key::Key`); it compares and hashes
/// as its cells, so a set keyed by it holds and iterates its entries as build 139's.
pub struct InlineKey { /* private: inline cells or a `Vec` */ }
// Implemented by row_key::service.
/// The key of a row's cells.
pub fn from_cells(cells: &[CellWord]) -> InlineKey;

/// Why a table call refuses; every other call never fails. `Display` prints build 139's text, named per variant; the
/// execute attaches the relation to fill faults before discarding the fill (packet.rs:236,239).
pub enum TableError {
    /// The shape has no column of that name (`ryo_table::table::service::column_number`): `no column {name} in {names:?}`.
    NoSuchColumn {
        /// The name asked.
        name: ColumnName,
        /// The ordered names needed to display the refusal.
        shape: Shape,
    },
    /// A fill with rows wrote a different number of columns than its shape has (`filled`): `invalid column count`.
    WrongColumnCount {
        /// The columns filled.
        filled: Count,
        /// The shape's columns.
        shape: Count,
    },
    /// A fill's columns differ in length (`filled`): `unequal column lengths`.
    UnequalColumnLengths,
    /// Providers disagree before the prepared-step check; format both ordered name and kind lists.
    ProviderShapesDiffer {
        /// The first provider declaration, including an empty piece.
        existing: Shape,
        /// The conflicting declaration.
        incoming: Shape,
    },
    /// A source absent symbol requires the destination reserved absent id: `missing public null symbol`.
    MissingPublicNull,
    /// The accumulated shape differs from the step's (`population`): `frontier schema differs from its prepared step`.
    ShapesDiffer,
    /// A population overflows checked usize addition (`population`): `closed population exceeds address
    /// space`.
    TooManyRows,
    /// A carried File cell names no file of the run (cross_file transfer): `unbound file on handoff`.
    UnboundFile {
        /// The cell.
        file: CellWord,
    },
    /// A carried Node cell does not fit a position (`pack`): `unbound node origin on file handoff`.
    UnboundNode {
        /// The cell.
        node: CellWord,
    },
    /// A carried Symbol cell names no word of the run (cross_file transfer): `unbound symbol on handoff`.
    UnboundWord {
        /// The cell.
        word: CellWord,
    },
}
```

Each scalar has its own value directory. Its public types path re-exports it. The scalar fields are private. Use
reciprocal From conversions, the listed const byte constructors for scalar constants and checked UTF-8
ryo_table::table::service::name_literal for constants. ByteSpan uses Offset for both file-byte endpoints. Its NO_SPAN sentinel
uses a crate-private Offset constructor; callers read NO_SPAN.

InlineKey implements Borrow<[CellWord]> and hashes its used slice including length. Probe a grouping map
by scratch slice, own a key only on insertion, and emit group cells from the borrowed key. each_key uses the
store's sorted unique keys for one batched recursive probe. Tables::distinct uses the spike's retained seen set for
one column. For multiple columns sort retained row indices by all columns then ordinal, keep the first of each run,
then sort kept indices into input order. Return the input when all survive (table_store.rs:151–187).

ProviderShapesDiffer displays `file frontier schema differs between providers: existing {names:?} {tys:?},
incoming {names:?} {tys:?}` using ordered names and the original labels Node, Sym, File, Span, Num and Flag.
A lookup carries its shape;
operators preserve ordered names in `no column {name} in {names:?}`. On eager fills execute attaches the relation
and propagates `invalid column count in {relation}` or `unequal column lengths in {relation}` before dropping the fill.
A malformed lazy first-use fill records failure. At job completion execute overwrites every job slot with
`a relation filled on first use was not a complete answer`.
A source absent symbol without a destination absent id gives MissingPublicNull; raw NULL bypasses translation.

Population counts fit usize. An indexed operation returning RowNumber can represent ordinals through u32::MAX
inclusive. Keep that limit at the posting or indexed operation; full population construction has the usize bound.

Execute retains the validated slot. On an answered whole bind, walk catalog order. At the first nonempty Symbol
install one owned snapshot. At Node, Span or File validate the raw full-width words against the extent there.
A later fault preserves earlier interning. Fill alone, invalid dimensions, partial, empty and nonsymbol fills make
no snapshot. Publish bound only after successful validation. On each Node or Symbol column share one saturating
ask counter: increment once, install on cell when asked.saturating_mul(8) >= rows or on column when
asked.saturating_mul(4) >= rows. Until then translate individual words. Reuse the installed column across views.
Numeric columns remain lent. Prefix precedes representable reserved IDs, then absent. A transfer memo instead
seeds reserved identities before looking up ordinary source spellings and caches each miss per source world.

ColumnName owns a private boxed spelling. Its String conversions transfer ownership; AsRef<str> borrows it for lookup.

The full listing is `api.txt`.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-TABLE-01 | No signature MUST say how cells are stored (no `cols`, `cells`, `Vec<Vec<..>>`, `Vec<Value>`); the store's layout MUST NOT be reachable. | doctest `the_layout_cannot_be_reached`; the listing check |
| REQ-TABLE-02 | Open/dedup MUST cross per table, cursor opens per column, take and submit each per filled column, probes per key, predicate per candidate, writes per row and cell/at per accessed cell. | tests `set_calls_allocate_per_set_not_per_cell`, `crossings_count_each_call_once`, `a_population_reads_its_pieces_in_file_order`. Real store: [.16 crossing counts](../../outbound/store/tests.tsv#L29) and [pool batch calls](../../outbound/store/tests.tsv#L37). |
| REQ-TABLE-03 | Readers and cursors MUST be `Copy`, excluding owning Vecs and drop glue; test allocation and sharing separately. | test `a_reader_and_a_cursor_are_copy`. Real store: [.16 Copy readers/cursors](../../outbound/store/tests.tsv#L14) and [real backing and allocation checks](../../outbound/store/tests.tsv#L28). |
| REQ-TABLE-04 | A column name MUST be checked once, at prep, by the public `ryo_table::table::service::column_number`; reads MUST NOT fail. | tests `the_cell_at_a_column_is_the_value_there`, `a_column_past_the_row_is_refused` |
| REQ-TABLE-05 | Only a `Packed` table, a rule's `Answers` or a `Shape` MUST cross threads; a worker's tables MUST go back to its own pool. | tests `a_packed_table_reads_as_its_table`, `answers_read_as_the_located_table`, `a_shape_is_send_and_sync`, `a_fill_reuses_its_spare`, `set_calls_allocate_per_set_not_per_cell`. Real store: [.16 thread boundaries](../../outbound/store/tests.tsv#L12), [compact packed forms](../../outbound/store/tests.tsv#L10), [located answers](../../outbound/store/tests.tsv#L23) and [pool return](../../outbound/store/tests.tsv#L37). |
| REQ-TABLE-06 | The store MUST be injected, never passed: a service is handed a `StoreFactory` at `new` and opens each worker's store in that worker's scratch; no call of another crate takes a store or is generic over one. | test `worker_handles_keep_separate_tables`; `checks/check-di.py` |
| REQ-TABLE-07 | `Shape::clone` MUST allocate nothing; `Tables::prepare` MUST keep a clone of the `Shape` and copy no column name or kind. | tests `a_cloned_shape_shares_its_columns`, `prepare_allocates_the_same_for_two_and_two_hundred_columns`. Real store: [.16 prepared shape backing and allocation checks](../../outbound/store/tests.tsv#L28). |
| REQ-TABLE-08 | A filled Symbol cell MUST read as its run word through the map installed by `bind_words`, and a fill of the wrong shape MUST be refused. | tests `a_filled_symbol_cell_reads_as_its_run_word`, `a_fill_of_the_wrong_shape_is_refused`, `a_word_map_answers_base_own_reserved_and_absent_words`, `a_filled_node_or_symbol_column_is_translated_once` |
| REQ-TABLE-09 | A keyed read MUST copy no row list: `rows_of` borrows the table's index and `find` stops at the first hit; only `matching` fills the caller's list. | tests `rows_of_borrows_the_rows_of_one_key`, `find_stops_at_the_first_hit`, `matching_lists_the_rows_of_one_key`; tests/fit.rs `select_by_key`, `contains_keys`. Real store: [.16 shared postings](../../outbound/store/tests.tsv#L24) and [first-hit and matching traversal](../../outbound/store/tests.tsv#L38). |
| REQ-TABLE-10 | `population` MUST take the step's prepared shape and refuse a piece of another shape; `pieces` MUST read every piece for the absent key. | tests `a_population_reads_its_pieces_in_file_order`, `a_key_reads_only_its_files_pieces` |
| REQ-TABLE-11 | The builder MUST take one key per source row, derive its count from the iterator, preserve source order within each key and reuse fitting private scratch. Upgrade 6 MUST preserve build 139’s dense/sparse postings and reuse caps; price fastapi calls and instructions after upgrades 1 and 2. `ColumnIndex` and `InlineKey` MUST be the one index and the one row key the store and operators use, answering as build 139's; each `TableError` MUST print build 139's text. | tests `an_index_answers_each_keys_rows_in_row_order`, `a_given_back_index_lends_its_buffers_to_the_next`, `a_warm_index_build_allocates_nothing`, `an_inline_key_compares_and_hashes_as_its_cells`, `each_refusal_prints_its_text` |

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

  Scenario: The rows of a key, borrowed
    Given a column holding the key in rows 2 and 5
    When rows_of is asked for that key twice
    Then both answers are rows 2 and 5 from the table's one index, and the second ask allocates nothing

  Scenario: A probe stops at the first hit
    Given a column holding the key in rows 2, 5 and 7
    When find is called with a closure that answers Hit for row 5
    Then the closure saw rows 2 and 5 only, and find answers Hit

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
    Given write_prefix for a two-column shape with a zero-column prefix
    When column is called twice with three cells each
    Then the finished table has three rows, the first call's cells in column 0 and the second's in column 1

  Scenario: Carrying columns, then adding computed ones
    Given write_prefix for a three-column shape with a one-column prefix and a source of four rows
    When append carries the table and column moves in two computed columns of four cells
    Then the finished table reads the carried cells in column 0 and the moved columns in columns 1 and 2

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
    When take transfers a spare column and column hands it back filled, and filled ends the fill
    Then the column becomes the table's with no copy, and a fitting warm fill reuses payload capacity;
    And the test counts per-table cache metadata separately

  Scenario: A filled Symbol cell reads as its run word
    Given a word map made from three base words and the run's reserved words
    And a Symbol column filled with a base word, a new own word, a reserved word and NO_SYMBOL
    When the own word is added to the map after the fill and bind_words installs that map at the first eligible bind
    Then the cells read as the base word's run word, the own word's run word, the reserved run word and the absent word
    And a Node cell reads as its position, without its file half

  Scenario: A fill of the wrong shape
    Given a filler for a shape of three columns
    When two columns of rows are filled, or three columns of different lengths
    Then filled refuses with WrongColumnCount or with UnequalColumnLengths

Feature: Crossing workers

  Scenario: A packed table reads as its table
    Given a table, a resolved origin and one prepared descriptor per source column
    When the store packs Original, Constant and Translated columns
    Then the block retains source dimensions and schema and exposes their exact cell values
    And the store packs translated words as constants, sequences or 1/2/4-byte deltas where possible
    And a full-width translated column reuses its owned words without a second full-width copy
    And missing descriptors and wrong translated lengths fail with the table’s shape errors

  Scenario: Renumbering a carried block
    Given a packed block with File, Node and Symbol cells
    When renumber is called with the file and word maps
    Then each File cell and each Node cell's file half is read through the file map, each Symbol cell through the
      word map, the block's file through the file map, and the absent word and every other cell are unchanged

  Scenario: A population reads its pieces in file order
    Given the step's prepared shape and three packed pieces from three files
    When population is called with them in file order
    Then the table reads the pieces in place, in that order, none copied
    And conflicting providers give ProviderShapesDiffer even when the first differs from the step
    And agreeing providers of the wrong shape give ShapesDiffer
    And zero pieces answer an empty table of the step's shape

  Scenario: A key reads only its file's pieces
    Given three pieces with homes 2, 3 and 2, distinguishable rows and a Node column
    When reach answers FilePieces for that column
    Then a key for file 2 yields the first and third pieces in order; a missing home yields no piece
    And a key that is the absent word reads every piece

  Scenario: Answers
    Given a rule's kept rows in one file, typed by execute
    When execute opens write_answers and transfers each boxed row and location through answer before finish
    Then StoredRead returns every payload cell and two trailing Number columns, line then column
    And logical width is payload width plus two; placed (17,3), (8,29) and unplaced (0,0) round-trip

Feature: One store per worker

  Scenario: Each worker opens its own store
    Given a StoreFactory handed to a service at new
    When two workers each call worker with the job's share
    Then releasing the first worker’s table leaves the second worker’s row readable on its own thread
```

## 8. Performance

In package qualification, each named operation must take at most 2% more time per element at 4N than at N
in all fourteen candidate comparisons. Run the independent frozen-reference checks in the same session.
[Package qualification](build-notes.md#compare-package-growth-in-one-session)

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| row 18: answers leave a file packed per rule (peak 1,845.1 -> 1,510.0 MiB; retained answer rows 329,091,157 -> 58,324,039 bytes) | the store | `Tables::Answers`, `write_answers` |
| row 23: shared project populations (132.153 -> 120.127 CPU-s, peak 9,487.7 -> 1,874.2 MiB; then project 29.306 -> 3.565) | the store | `Tables::population(&Prepared, &[&Packed])`, `pieces`, `reach`, `find`: pieces read in place |
| row 22: a file's columns and indexes set up once (set-ups 557,238 -> 24,973) | the store, operators | `rows_of` (the table's index built once, borrowed), `ColumnIndex` |
| row 25: provider columns lent without a copy (start-up django 166.1 -> 77.6 ms) | the store | `TableFill::column` |
| row 30: a join reads the base view in place (fixed cost a call -8.0 to -17.7%) | operators | `TableRead` cursors and `rows_of` |
| row 32: a row-id list borrows the language's index (rows entered 369.5 M -> 0.25 M) | operators | `rows_of(column, key)` borrows; `find` stops at the first hit; `matching` fills only a population's whole-key list |
| row 37: tables released on the worker that made them (jemalloc -14 to -17%) | the store | `Tables::release` |
| row 39: a language's reads cross as whole columns (django 16.29 -> 13.93 CPU-s) | the store | `TableColumns::column`, `TableFill`, `write_filled` then `filled`, then `bind_words` |
| row 54: the pool budget divided among active workers (ten workers, peak down 7 to 10%) | the store, the scheduler | `StoreFactory::worker(WorkerShare)` |
| rows 42, 43: kernels prepared once per step (django 32.68 -> 24.82 CPU-s; select 17.30 -> 16.73 s) | operators | readers generic over `R: TableRead`, cursors |
| table spike C2: a shared `Shape` (the copy per prepare cost fastapi `core` +0.20%, `alloc` +0.65%; dagster peak +0.64 to +1.18%) | this crate's `Shape`, the store's `PreparedShape` | `Shape: Clone` a reference count, `prepare` keeping a clone (REQ-TABLE-07) |

| Mechanism it must not change | Why |
|---|---|
| Upgrade 6: retain build 139’s postings algorithm and reuse caps in `row_lookup::service::IndexBuilder::build` (finish.rs:3854) | fastapi one worker: 109,162 calls, 548,984,111 Ir against about 391 M Ir; price after sections 1 and 2, Python CPU improves beyond NF |
| M1: answers packed per rule per file | row 18 |
| M3: `pack` as build 139's `World::carry`, once per file per crossing, adopting the resolved origin and ordered descriptors from cross_file | the sendable form; row 7's columns with no payload |
| M4: `renumber` as `CarriedBlock::receive`; a packed table is never re-owned as a worker's table | the coordinator's one re-numbering per block |
| M5: `Population` over packed pieces | row 23 |
| M6: the keyed antijoin passes the owned Tables::each_key iterator to one recursive batched probe; no column is copied out of the store | no-cell-copies holds |
| M13: a filled Symbol column is read through the word map as `fact_view` reads it (base or own word, else reserved, else absent) | row 39 |
| M25: variant C (`Reader<'t>: TableRead + Copy`, `ColumnRead: Copy`, `prepare` once per step, `write(&Prepared, RowCount)`, `distinct` in the store) | measured: -0.294% dagster (fastapi's -0.068% is INVALID by its own noise rule until S1 re-measures) |
| M47: `write_retained` at exactly the room, as build 139's `Table::retained` (seven sites) | memory of kept tables |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| instructions in `ryo_table` and the program total (G1) | measured beside the new tree on fastapi, dagster, hono, ripgrep, root | +0.2% or less (`ryo_table` on its own if it reaches 1% of the total) |
| allocator calls (G3) | build 139's count per workload | +0.5% or less |
| no test-only code in a release image (G4) | 0 symbols `Crossings`, `CountingStore`, `dhat` | 0 |
| total CPU, one worker | dagster 18.167 CPU-s (NF 0.75%), fastapi 1.990 (1.67%), Django 8.195 (1.30%), pandas 10.260 (1.85%) | `median(new) <= median(b139) x (1 + NF)` |
| peak, one worker (G2) | fastapi 240.0 MiB, dagster 419.3, Django 386.1, pandas 361.3 (NF 0.00%) | at build 139 or better beyond noise |
| row 18 | peak 1,510.0 MiB; retained answer rows 58,324,039 bytes | no more |
| expected: variant C contract | -0.294% dagster instructions (fastapi not claimed until S1) | shows in G1 |
| expected: `Shape` behind one `Arc` (decision 8) | build 139's two `Rc` counts per table become one atomic count | no G1, G3 or CPU cell moves beyond its floor |
| expected: no column copies | 119,471 `owned_column_into` calls and 2,007,200 copied cells on dagster go | dagster CPU cell and G3 |
| findings | the 12 workloads of `short-check.sh` | identical |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `IndexBuilder::new(kit)` | the root-selected implementation of `Instruments` | a worker retains this service across builds; replay constructs it in `prepare` |
| `Stores::new(pool, kit)` (outbound/store) | column pool and measuring kit | the edge injects the store factory into scan and cross-file workers |
| `Shape::from(Vec<ShapeColumn>)` (value) | the step's columns | plan, at prep |
| `ryo_table::table::service::reserved_words` (value) | the run's absent word, then `reserve` per reserved word | execute, once per run |
| `ryo_table::table::service::word_map` (value) | the base words' run numbers and the run's `ReservedWords` | execute, first nonempty Symbol bind per slot: refresh base on identity change, intern only unseen own suffix; clear own prefix per file |
| `ryo_table::row_lookup::service::IndexBuilder::build` | an exact-size iterator over keys in source-row order and the holder’s `IndexSpare` | the store (a table's index, on the first `rows_of`) and operators (a file's index), once per table and column set |
| `ryo_table::row_key::service::from_cells` (value) | a row's cells | operators' grouping kernels on insertion, once per new key |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a store, a pool, a clock, a measuring tool, a global | the store through `StoreFactory::worker`, opened in the worker's scratch |
| a thread-local for an index's buffers (build 139's `IX_SCRATCH`, `IX_KEPT`) | the holder's `IndexSpare`, handed to `build` and `give_back` |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| none in this code | Cargo features: none |
| `Table::retained` against `with`/`with_rows` chosen at the call site | the two calls `write_retained` and `write` |

| Measuring point | Where | Rows in / out |
|---|---|---|
| `TablePoint::BuildIndex` (`table.row_lookup.build`) | `row_lookup::service::IndexBuilder::build`, once around postings construction after collecting the ordered keys. | input keys / indexed rows |

Each store or operator worker retains an index builder constructed with its injected kit. Its ordinary builds take keys and scratch only. A metered Django run records the table point under
the calling operation. For each completed build, require one balanced enter/leave pair and equal
the two named counters owned by row lookup. `rows_in` counts supplied keys and `rows_out` counts
postings in the constructed index. Pass both as a borrowed `&[MeasurementCount]` to `leave`,
including when both values are zero. The Django replay requires exactly one call and both
labels at 1,043, with the count names and values checked against the frozen capture.
The default product passes the Off implementation from its root.
Keep per-key probes, per-row key construction, cell reads and per-token translations inside their
enclosing points. Replays measure sequences of these calls in batches.

The downstream tree fit executes against the built table crate. From the Ryo workspace run
`python3 design/contracts/domain/table/check_tree_fit.py`. Two queries of the same lazy offset index return source ordinals 0 and 2. The inherited instrument observes one index-build call and both named counts equal three.

**Domain replay example**

The shared trait and execution order are defined in [ReplayCase and the shared runner](../../profiling.md#replaycase-and-the-shared-runner).

Each `src/<concept>/service.rs` requires `benches/suites/<concept>.rs`. The bench file contains at least
one implementation of the shared dev-tooling trait `ReplayCase`. Each implementing type ends in
`Replay`. Tastemaker checks those three properties. The crate chooses case names and operations.

See the [table crate directory structure](#table-crate-directory-structure) for the source and bench paths. The package has verified all four Django cases, the nine N/4N pairs and the allocation contracts. The pinned image reproduced the fixture digest in two independent runs. The full-engine proof belongs to the joined executable. [Capture and paired measurements](replay.md)

1. Capture an index build and its lookup sequence from a pinned Django run. Keep the corpus and
   Ryo revisions, workload settings, stable point, row count, ordered keys with duplicates, spare
   buffer capacities, expected rows per lookup and fixture digest with the crate-owned fixture.
2. In `row_lookup.rs`, `BuildReplay::prepare` restores the keys and spare. Its `run` calls
   same `indexes.build(keys, spare)` method; `prepare` constructs the index builder from the runner's kit. Its `verify` compares lookup results against the
   captured row IDs in order. `GetReplay` prepares the index first and measures just the captured
   probe sequence. Both preserve empty answers for missing keys.
3. From a clean checkout, run `cargo bench --manifest-path tmp/Cargo.toml -p idiomatic-sh-ryo-table --bench performance` from
   `crates/ryo`. The runner performs setup and verification outside measurement. Compare the
   reference and candidate for the same selected case, fixture digest and collector settings.
   Retain the N/4N growth checks and the four/five-cell DHAT allocation check as separate proofs.
4. At integration, verify findings on the metered Django workload and check the expected table
   point and row counts against the capture. Match the isolated build to that point. The collector
   checks applicable tool outputs under the profiling contract, including separate allocator runs.

The existing synthetic Divan suite runs `shape/from`, `shape/columns`, `shape/clone`, `word_map/new`,
`word_map/own`, `word_map/run_word`, `column_index/build`, `column_index/get` and `inline_key/of`
at N and 4N for growth. Run `cargo test --manifest-path tmp/Cargo.toml -p idiomatic-sh-ryo-table --test allocations -- --test-threads=1`
for the isolated table and four/five-cell row-key allocation proofs. The store continues to measure its concrete table,
writer, fill and factory operations through `Stores` in its own crate.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Should the interface show how cells are stored? | no: logical words only (no `cols`, no `cells`); the store is handed in | Accepted | a second store swaps in at the edge with no contract change |
| 2 | Is `table` its own crate in the domain layer? | yes | Accepted | the kernels in domain never import the store |
| 3 | The whole listing against build 139 | variant C plus build 139's moved hand-over and answers (`pack`, `renumber`, `population`, `Answers`, `write_retained`, `write_filled`) at +0.2% instructions or less on fastapi and dagster, same findings | Measured | a check at the gate, not a choice; dagster −0.294% is observed; fastapi −0.068% fails its noise check, and spike C2 failed the per-crate and peak bars; S1 (bead .121) re-measures |
| 4 | Where typed cells (`Value`) and their word encoding live | on relations, final | Made | every listing names `ryo_relations::FileId`/`NodeId`; table owns logical words, ByteSpan, Half, NameText, Offset and Position |
| 5 | The packed form and opening a tree | `PackTables::Packed` is build 139's carried block (`CarriedBlock`, read as a `SharedBlock`) made by `pack`, read in place on any thread through StoredRead; each receiving worker block retains postings from first probe until store drop; `renumber`, `Answers` and `write_answers` as build 139 (M3, M4, M1); opening a tree is `ryo_tree::FileTree::writer` | Made | move, don't redesign; row 18's peak 1,510.0 MiB and 58,324,039 retained bytes held |
| 6 | Removing duplicate rows | the table's `Tables::distinct`; operators decide when a step is a set | Accepted | confirmed by variant C |
| 7 | Tables and the tree in one crate? | split: the tree is `domain/tree` | Made | a tree change never reopens the measured table contract |
| 8 | How is a Shape shared? | Prepared clones share one Arc; transfer interns carried schemas by content and receipt interns local schemas. | Made | finish.rs:142-144 and population.rs:181-193,579-587; S1 measures the contract |
| 9 | What is `pack` handed? | cross_file’s WorkerTransfer resolves identifiers with its bound mapper. PackTables adopts the resolved origin and ordered Original, Constant or Translated descriptors | Made | frontier.rs:304-405; fixed and masked columns need no per-row translation, and the store independently compacts the translated results (finish/population.rs:104-124) |
| 10 | When does the store get the word map? | `filled` validates dimensions; `raw` lends full words; `bind_words` moves the owned snapshot into the slot; only the first nonempty symbolic bind snapshots the compact base plus own ids; the map holds these words, the reserved words and the absent word, read by `run_word` | Made | build 139 snapshots the map at bind, after the fill added the file's words (packet.rs:93, :104-120) and reads three things (fact_view.rs:38-41) |
| 11 | Is the name lookup public? | yes: `ryo_table::table::service::column_number` and `TableError`; operators' prep resolves every column name through it | Made | one lookup (finish.rs:276-278), not a second in operators; a private one is dead code |
| 12 | Does `matching` clear the caller's list? | yes: it replaces what the list holds; it is a population's whole-key read, and every other keyed read borrows (`rows_of`) or stops at the first hit (`find`), decision 15 | Made | build 139's `matching_rows` clears first (population.rs:458), and the select kernel reuses one list across keys on that (select_kernel.rs:966-968) |
| 13 | Who types a kept row's cells? | execute types each row once; AnswerWrite::answer adopts its boxed words and location | Made | `typed` reads the run's paths and texts (answer.rs:293-340), which the store may not import; one write per kept row, as `typed` builds `Row.words` |
| 14 | How does a kernel read a population? | by its pieces in hand: `pieces(table, column, key)` and `reach`, each piece probed by `find`; a key that is the absent word reads every piece; a whole read reads the population's `full()` | Made | build 139's `find`, `contains_keys`, `neighbors`, `probe` loop over pieces (population.rs:490-567; keyed.rs:80-87; antijoin_kernel.rs:93-104; finish.rs:3430-3432) and `make_` reads `full()` (finish.rs:1724-1727) |
| 15 | How does a kernel read the rows of a key? | `rows_of` borrows the table's own index (built on the first ask, kept with the table); `find` calls back per row and stops at the first hit; `matching` fills the caller's list for a population's whole key | Made | the code's way (ledger L5): build 139 borrows `Index::get`'s slice per driver row (select_kernel.rs:965-973, finish.rs:1091, view_entry.rs:72, view_probe.rs:191, cold_pred.rs:324-327) and probes pieces with `ColumnBlock::find` (population.rs:288-338, :536-549); a copy per key was an unrecorded change |
| 16 | How is a writer given computed columns? | `gather`/`append` fill its first columns from a source, then `TableWrite::column(Vec<CellWord>)` moves in each further whole column | Made | append copies source.width() columns, using write_prefix at source width; build 139's extend, span-between, span-bounds and replace copy the source's columns once, then `out.cols.push(col)` (finish.rs:2072-2089, :2253-2303) |
| 17 | Where do the column index and the row key live? | one `ColumnIndex` (with `ryo_table::row_lookup::service::key_of`, `IndexKey`) and one `InlineKey`, in this crate, moved whole; the kept buffers in an `IndexSpare` (its own value) the index's holder keeps per worker, lent to `build` and `give_back`, with private key scratch | Made | structure (ledger L34, L35, L71): one definition per concept, called by the store and operators; build 139's thread-locals cannot move (no static), so the holder keeps them; the same caps |
| 18 | What does the slot snapshot share? | Only ReservedWords shares its Rc<FxHashMap<u32, u32>>; each slot owns compact base-plus-own ids | Made | the code's way: built per worker at bind (check_session.rs:888-889, reader.rs:44-48); nothing crosses threads |
| 19 | What does population check? | Compare providers including empty pieces to the first, adding nonempty counts with checked usize addition. Then compare accumulated shape to prepared. With no providers return the step’s empty table. | Made | population.rs:398-405; session.rs:77-80 |
| 20 | Which index builder lands? | Move build 139’s dense/sparse algorithm and its reuse caps with upgrades 1 and 2 in the first build. | Accepted | Owner D7: “i thought we were aligning on moving the speed upgrades in right off the bat”; upgrades.md §6. |
| 21 | Where do tests live? | All table checks and mocks are local. The crate has no Cargo features and exports no test code. | Accepted | Owner D8: “we should just assume that contract is correct and we're just running that crate”. |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| the narrowed spike's price of the keyed antijoin's one batched sorted-key traversal against build 139's copy (finish/antijoin_kernel.rs:130-133) | bead .121 | measured at the gate with the whole listing |
| `ryo_table::Shape` shares its name with main's expression-shape index | none | kept: no drafted listing names the other |
| every listing line that names a `ryo_table` type is UNPROVEN until S1 passes (gate-outcome.md §8.9, S1) | bead .121 | the narrowed spike re-measures the contract |
| the shared `Shape` fix of spike C2 was never rebuilt and measured | bead .121 | measured with S1 |
| the store's one-enum reader (sheet.md:940-942) | outbound/store build | not measured |
| Excess index calls after upgrades 1 and 2 | integrator | Count index builds and their Ir; split any remaining excess before changing the builder (upgrades.md §6.6). |

## QA checklist

- [ ] Which caller needs each public operation? [Domain ownership](../../../../../../.agents/skills/ryo-domain-ownership/SKILL.md)
- [ ] Does the service get its dependencies when it’s built? [Dependency injection](../../PATTERN.md#67-injection)
- [ ] Can the caller tell a valid empty result from missing input? [Required inputs](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Do the files match the layout in the spec? [Domain roles](../../PATTERN.md#closed-domain-package-inventory) · [Tastemaker rules](../../tm-entries.md#58-domain-and-injection)
- [ ] Can I replay a real fixture with just this package? [Replay contract](../../profiling.md#replaycase-and-the-shared-runner)
- [ ] Did the performance checks meet their budgets? [Performance targets](../../BUILD.md#2-success-criteria)
- [ ] Did this package and its callers pass their checks? [Package checks](../../BUILD.md#22-landing-a-crate-pr) · [Asymptote](https://github.com/idiomatic-sh/idiomatic/blob/f865102d12333b5dae9835bf41ad51942f064624/.agents/skills/asymptote/SKILL.md)
- [ ] What test would catch the last accepted review finding? [Review evidence](qa.md)

[How to record this review](../../REVIEW-CHECKLIST.md#accepted-feedback-review).
