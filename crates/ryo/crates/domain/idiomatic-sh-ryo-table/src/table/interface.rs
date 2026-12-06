//! Operations on logical tables and their handles.

use super::errors::TableError;
use super::schema::Shape;
use super::types::WordMap;
use super::types::{
    AnswerLocation, CellKind, CellWord, ColumnNumber, Count, FileRenumbering, KeyReach,
    MatchedRows, PopulationEquality, RowCount, RowHit, RowNumber, WordRenumbering,
};

/// The store's contract: what a table is to every caller. Implemented by outbound/store; callers are generic over
/// `S: Tables`, never `dyn`, so the store is fixed at build time and per-cell reads cost no indirect call.
///
/// `the_layout_cannot_be_reached`
///
/// ```compile_fail,E0609
/// use ryo_table::Tables;
/// fn expose<S: Tables>(table: &S::Table) { let _ = &table.cols; }
/// ```
///
/// The public reader and cursor bounds guarantee copies through a generic store.
/// This example illustrates why a reader that owns a vector cannot satisfy those bounds.
///
/// ```compile_fail,E0204
/// use ryo_table::CellWord;
/// #[derive(Clone, Copy)]
/// struct OwningReader(Vec<CellWord>);
/// ```
pub trait Tables {
    /// A table: a shared handle; a clone never copies cells.
    type Table: Clone;
    /// A reader of one table; `Copy`, so copying it needs no destructor.
    type Reader<'t>: TableRead + Copy
    where
        Self: 't;
    /// The store's form of a step's column list; it keeps a clone of the step's `Shape`.
    type Prepared;
    /// A table being written; also the sink a host or project fill writes.
    type Writer: TableWrite<Table = Self::Table> + TableFill;
    /// A language's fill being written: validated by `filled` before binding.
    type Filler: TableFill;
    /// A file's carried table, the form that leaves its worker (build 139's `CarriedBlock`, read as a `SharedBlock`);
    /// read in place on any thread. Each receiving worker block retains its own first-probe postings.
    type Packed: StoredRead + Send + Sync + 'static;
    /// A rule's kept rows in one file, packed (build 139's packed answer rows).
    type Answers: StoredRead + Send + Sync + 'static;
    /// A writer of a rule's kept rows straight into their packed form.
    type AnswerWriter: AnswerWrite<Table = Self::Answers>;
    /// The pieces of a table a key can be in, each a reader of the shared shape.
    type Pieces<'t>: Iterator<Item = Self::Reader<'t>>
    where
        Self: 't;
    /// Prepares a step's shape, once per step per worker: keeps a clone of the shape, copies no column name or kind.
    fn prepare(&mut self, shape: &Shape) -> Self::Prepared;
    /// Reads a table, once per table per set; the reader borrows the table only.
    fn read<'t>(&self, table: &'t Self::Table) -> Self::Reader<'t>
    where
        Self: 't;
    /// Reserves room on the ordinary writer open in one batch of full-width columns.
    fn write(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Writer;
    /// Reserves only the copied source width so computed tails supply their own storage.
    fn write_prefix(
        &mut self,
        shape: &Self::Prepared,
        room: RowCount,
        prefix: Count,
    ) -> Self::Writer;
    /// Opens a writer for a table kept past its step: columns at exactly that room, not from the pool.
    fn write_retained(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Writer;
    /// Opens a language's fill of a step's shape; its columns come from the shape's spare.
    fn write_filled(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Filler;
    /// Shares a structurally valid provider fill until the worker requests its bound view.
    type Validated: Clone;
    /// Checks nonempty width and all lengths against the first column before publishing the slot.
    ///
    /// # Errors
    ///
    /// Returns a fill error for a width or column length mismatch.
    fn filled(&mut self, fill: Self::Filler) -> Result<Self::Validated, TableError>;
    /// Lends the provider's original words so execute can validate extents in catalog order.
    fn raw<'t>(&self, slot: &'t Self::Validated) -> Self::Reader<'t>
    where
        Self: 't;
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
    /// Charges rows times max(width, 1) with saturating multiplication for repeat retention.
    fn cells(&self, table: &Self::Table) -> Count;
    /// Hands a table back to the worker's pool when done (a filled table's columns to its shape's spare).
    fn release(&mut self, table: Self::Table);
    /// Packs a file's table to leave its worker, once per file per crossing (build 139's `World::carry`): `home` is
    /// the file's number in the table's run, `read` the columns the cut reads (every other column packs as the absent
    /// word in its original position). Only an explicit false masks a column; missing mask entries retain it. A
    /// table of no rows still asks `numbers.file(home)` and answers an empty packed table (frontier.rs:320-323).
    ///
    /// # Errors
    ///
    /// Returns a handoff error when a retained identifier cannot be translated.
    fn pack<N>(
        &mut self,
        table: &Self::Table,
        home: CellWord,
        read: &[ColumnNumber],
        numbers: &mut N,
    ) -> Result<Self::Packed, TableError>
    where
        N: CarryNumbers;
    /// Re-numbers a carried block once (build 139's `CarriedBlock::receive`): File cells and the file half of Node
    /// cells through `files`, Symbol cells through `words`, the block's file through `files` (an empty block's is 0,
    /// population.rs:663-667); the absent word and Span, Number and Flag cells unchanged.
    fn renumber(
        &mut self,
        packed: Self::Packed,
        files: FileRenumbering<'_>,
        words: WordRenumbering<'_>,
    ) -> Self::Packed;
    /// The cross-file run's input: the packed pieces in file order, read in place, none copied, of the step's
    /// prepared shape. Compare every provider (even empty) to the first; refuse `ProviderShapesDiffer` before checking
    /// the accumulated schema against the step (`ShapesDiffer`). Only checked usize row addition yields `TooManyRows`;
    /// convert to u32 only for an indexed ordinal. Empty pieces establish schema but add no rows;
    /// zero pieces answer an empty table of the step's shape (`Population::default()`, frontier.rs:248).
    ///
    /// # Errors
    ///
    /// Returns an error for conflicting shapes or a population exceeding address space.
    fn population(
        &mut self,
        shape: &Self::Prepared,
        pieces: &[&Self::Packed],
    ) -> Result<Self::Table, TableError>;
    /// Opens the packed answer rows of one rule in one file; execute writes each kept row once, typed (build 139's
    /// `typed` building `Row.words`, answer.rs:293-340).
    fn write_answers(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::AnswerWriter;
    /// The pieces a key of `column` can be in, each read in place (build 139's `Population::find`): on a population,
    /// the key's file's pieces when `reach` answers `FilePieces` and the key is not the absent word, else every piece
    /// (population.rs:499, :519-525); any other table is its one piece.
    fn pieces<'t>(
        &self,
        table: &'t Self::Table,
        column: ColumnNumber,
        key: CellWord,
    ) -> Self::Pieces<'t>
    where
        Self: 't;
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
/// Adds worker-local column access and postings.
pub trait TableRead: StoredRead {
    /// Borrows one column for repeated reads.
    type Cursor<'c>: ColumnRead
    where
        Self: 'c;
    /// Opens a cursor once for this column.
    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_>;
    /// Replaces what `into` holds with the rows whose cell in `column` is `key`, in row order: a population's
    /// whole-key read over its pieces (build 139's `matching_rows`, which clears first, population.rs:449-460).
    fn matching(&self, column: ColumnNumber, key: CellWord, into: &mut Vec<RowNumber>);
    /// The rows the table's own index holds for the key, borrowed (build 139's `Index::get`, finish.rs:3901-3911); a
    /// table with no index of its column builds it on the first ask, as `table_index` does. Per key; copies nothing.
    fn rows_of(&self, column: ColumnNumber, key: CellWord) -> MatchedRows<'_>;
    /// Calls `hit` on each row holding the key, in row order, and stops at the first `Hit` (build 139's
    /// `ColumnBlock::find`, population.rs:288-338). Constant mismatch visits no rows; equality calls the
    /// predicate in order to first Hit or exhaustion without an index or repeated primary-key comparison.
    fn find(
        &self,
        column: ColumnNumber,
        key: CellWord,
        hit: impl FnMut(RowNumber) -> RowHit,
    ) -> RowHit;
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
    fn gather(&mut self, from: &impl TableRead, rows: &[RowNumber], columns: &[ColumnNumber]);
    /// Appends every row of another table into the writer's first columns.
    fn append(&mut self, from: &impl TableRead);
    /// Ends the write and answers the table.
    fn finish(self) -> Self::Table;
}

/// A packed answer writer takes ownership of each published row and its location.
pub trait AnswerWrite: TableWrite {
    /// Moves the box into Row.words and stores the location beside it. M1 specifies the boxed layout
    /// (mechanisms.md:229–232) and one write per kept row (mechanisms.md:238–241).
    fn answer(&mut self, words: Box<[CellWord]>, location: AnswerLocation);
}
/// A fill: the one `dyn` sink, crossed twice per column, because the language boundary cannot be generic.
pub trait TableFill {
    /// Takes ownership of a cleared spare vector so the filler can reuse its capacity.
    fn take(&mut self) -> Vec<CellWord>;
    /// Hands the filled column back as the shape's next column; it becomes the table's with no copy.
    fn column(&mut self, cells: Vec<CellWord>);
}

/// The hand-over's numbers for a carried table's run numbers, asked per File and Symbol cell during `pack`.
/// `FileHandover::numbers` lends the mapper for pack. Drop it before calling rows on the same sink.
pub trait CarryNumbers {
    /// Resolve the source path in the transfer world, reusing its id or assigning one on first use.
    ///
    /// # Errors
    ///
    /// Returns a handoff error when the source file cannot be resolved.
    fn file(&mut self, file: CellWord) -> Result<CellWord, TableError>;
    /// Resolve the source spelling or reserved absent id in the destination; propagate either word refusal.
    ///
    /// # Errors
    ///
    /// Returns a handoff error when the source word cannot be resolved.
    fn word(&mut self, word: CellWord) -> Result<CellWord, TableError>;
}
