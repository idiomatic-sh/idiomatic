//! The `worker_tables` contract.

use crate::answer_write::interface::AnswerWriteServicePort;
use crate::pack_tables::interface::PackTablesServicePort;
use crate::stored_read::interface::StoredReadServicePort;
use crate::table::errors::TableError;
use crate::table::schema::ColumnNumber;
use crate::table::schema::Shape;
use crate::table::types::CellWord;
use crate::table::types::Count;
use crate::table::types::FileRenumbering;
use crate::table::types::KeyReach;
use crate::table::types::PopulationEquality;
use crate::table::types::RowCount;
use crate::table::types::WordMap;
use crate::table::types::WordRenumbering;
use crate::table_columns::interface::TableColumnsServicePort;
use crate::table_fill::interface::TableFillServicePort;
use crate::table_read::interface::TableReadServicePort;
use crate::table_write::interface::TableWriteServicePort;
/// The table contract implemented by storage adapters. Callers use `S: WorkerTablesServicePort` so the compiler
/// can specialize per-cell reads for the selected store.
///
/// `the_layout_cannot_be_reached`
///
/// ```compile_fail,E0609
/// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// fn expose<S: WorkerTablesServicePort>(table: &S::Table) { let _ = &table.cols; }
/// ```
///
/// The public reader and cursor bounds guarantee copies through a generic store.
/// This example illustrates why a reader that owns a vector cannot satisfy those bounds.
///
/// ```compile_fail,E0204
/// use ryo_table::table::types::CellWord;
/// #[derive(Clone, Copy)]
/// struct OwningReader(Vec<CellWord>);
/// ```
pub trait WorkerTablesServicePort: PackTablesServicePort {
    /// A reader of one table; `Copy`, so copying it needs no destructor.
    type Reader<'t>: TableReadServicePort + Copy
    where
        Self: 't;
    /// Lends a cheap reader whose lifetime depends only on the table.
    fn read<'t>(&self, table: &'t Self::Table) -> Self::Reader<'t>
    where
        Self: 't;
    /// The store's form of a step's column list; it keeps a clone of the step's `Shape`.
    type Prepared;
    /// A table being written; also the sink a host or project fill writes.
    type Writer: TableWriteServicePort<Table = Self::Table> + TableFillServicePort;
    /// A language's fill being written: validated by `filled` before binding.
    type Filler: FillWriterServicePort<Validated = Self::Validated>;
    /// A rule's kept rows in one file, packed (build 139's packed answer rows).
    type Answers: StoredReadServicePort + Send + Sync + 'static;
    /// A writer of a rule's kept rows straight into their packed form.
    type AnswerWriter: AnswerWriteServicePort<Table = Self::Answers>;
    /// The pieces of a table a key can be in, each a reader of the shared shape.
    type Pieces<'t>: Iterator<Item = Self::Reader<'t>>
    where
        Self: 't;
    /// Prepares a step's shape, once per step per worker: keeps a clone of the shape, copies no column name or kind.
    fn prepare(&mut self, shape: &Shape) -> Self::Prepared;
    /// Reserves room on the ordinary writer open in one batch of full-width columns.
    fn write(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Writer;
    /// Reserves only the copied source width so computed tails supply their own storage.
    fn write_prefix(
        &mut self,
        shape: &Self::Prepared,
        width: Count,
        rows: RowCount,
    ) -> Self::Writer;
    /// Opens a writer for a table kept past its step: columns at exactly that room, not from the pool.
    fn write_retained(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Writer;
    /// Opens a language's fill of a step's shape; its columns come from the shape's spare.
    fn write_filled(&mut self, shape: &Self::Prepared) -> Self::Filler;
    /// Shares a structurally valid provider fill until the worker requests its bound view.
    type Validated: Clone;
    /// Lends the provider's original words for per-column extent validation. Keyed lookup uses the bound table's words.
    ///
    /// ```compile_fail,E0599
    /// use ryo_table::{table_read::interface::TableReadServicePort, worker_tables::interface::WorkerTablesServicePort};
    /// fn index_provider_words<S: WorkerTablesServicePort>(store: &S, slot: &S::Validated) {
    ///     let _rows = store.raw(slot).rows_of(0.into(), 0.into());
    /// }
    /// ```
    fn raw<'t>(
        &self,
        slot: &'t Self::Validated,
    ) -> impl TableColumnsServicePort + Copy + 't + use<'t, Self>
    where
        Self: 't;
    /// Whether the provider slot already holds a dictionary.
    fn words_bound(&self, slot: &Self::Validated) -> WordBinding;
    /// Moves one snapshot into the slot on its first nonempty answered whole Symbol bind.
    fn bind_words(&mut self, slot: &Self::Validated, map: WordMap);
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

use crate::fill_writer::interface::FillWriterServicePort;
use crate::table::types::WordBinding;
