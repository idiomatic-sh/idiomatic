//! `StoredReadServicePort`, `TableColumnsServicePort`, `TableReadServicePort` and `Iterator` implementations for `WorkerReader` and `WorkerPieces`.

use super::types::{PiecesCursor, RawFillReader, ReaderSource, WorkerPieces, WorkerReader};
use crate::tables::concepts::population::interface::PopulationServicePort as _;
use crate::tables::concepts::worker_room::interface::WorkerRoomServicePort as _;
use crate::tables::concepts::worker_table::interface::WorkerTableServicePort;

use crate::tables::concepts::packed_words as words_service;
use crate::tables::concepts::population::types::PieceSelection;
use crate::tables::concepts::population::{matching_piece_indices, reach};
use crate::tables::concepts::worker_column as column_service;
use crate::tables::concepts::worker_column::types::{ColumnCursor, WorkerColumn};
use crate::tables::concepts::worker_table::types::{TableStorage, WorkerTable};
use crate::tables::constants::NULL_WORD;
use instrumentation::Instruments;

use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::ColumnNumber;
use ryo_table::table::types::Count;
use ryo_table::table::types::KeyReach;
use ryo_table::table::types::MatchedRows;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::RowNumber;
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_read::interface::TableReadServicePort;
use std::marker::PhantomData;

impl<'t, C: WorkerTableServicePort> WorkerReader<'t, C> {
    /// Wraps a borrowed `ReaderSource` in a `WorkerReader`.
    #[inline]
    #[must_use = "discarding the reader drops the table view"]
    const fn from_source(source: ReaderSource<'t, C>) -> Self {
        Self(source)
    }

    /// Opens a `Copy` `WorkerReader` borrowing `table`.
    #[inline]
    #[must_use = "discarding the reader drops the borrowed table view"]
    fn of_table(table: &'t WorkerTable<C>) -> Self {
        match table.inner() {
            Some(inner) => Self::from_source(ReaderSource::Table(inner)),
            None => Self::from_source(ReaderSource::Empty),
        }
    }

    /// Returns the underlying `ReaderSource`.
    #[inline]
    #[must_use = "discarding the source drops the reader backing"]
    const fn source(&self) -> ReaderSource<'t, C> {
        self.0
    }
}

impl<'t, C: WorkerTableServicePort> WorkerPieces<'t, C> {
    /// Wraps a `PiecesCursor` in a `WorkerPieces` iterator.
    #[must_use = "discarding the piece iterator skips all matching pieces"]
    const fn from_cursor(cursor: PiecesCursor<'t, C>) -> Self {
        Self(cursor)
    }

    /// Opens a `WorkerPieces` iterator for `table` on `(column, key)`.
    #[must_use = "discarding the piece iterator skips matching pieces"]
    fn for_table(table: &'t WorkerTable<C>, column: ColumnNumber, key: CellWord) -> Self {
        let Some(inner) = table.inner() else {
            return Self::from_cursor(PiecesCursor::Single(None));
        };
        match &inner.storage {
            TableStorage::Population(pop) => {
                let selection = matching_piece_indices(pop, column, key);
                Self::from_cursor(PiecesCursor::Population {
                    population: pop,
                    selection,
                    index: Count::from(0),
                    rooms: inner.context.rooms(),
                    _pool: PhantomData,
                })
            }
            TableStorage::Owned(_) | TableStorage::Filled(_) => Self::from_cursor(
                PiecesCursor::Single(Some(WorkerReader::from_source(ReaderSource::Table(inner)))),
            ),
        }
    }

    /// Borrows the underlying iterator cursor mutably.
    const fn cursor_mut(&mut self) -> &mut PiecesCursor<'t, C> {
        &mut self.0
    }
}

impl<'t, C: WorkerTableServicePort> Iterator for WorkerPieces<'t, C> {
    type Item = WorkerReader<'t, C>;

    fn next(&mut self) -> Option<Self::Item> {
        match self.cursor_mut() {
            PiecesCursor::Single(slot) => slot.take(),
            PiecesCursor::Population {
                population,
                selection,
                index,
                rooms,
                ..
            } => {
                let current = usize::from(*index);
                let piece_pos = match *selection {
                    PieceSelection::All => current,
                    PieceSelection::One(idx) if current == 0 => idx.0,
                    PieceSelection::One(_) => return None,
                    PieceSelection::Slice(indices) => indices.get(current)?.0,
                };
                let piece = population.pieces.get(piece_pos)?;
                *index = Count::from(current.saturating_add(1));
                Some(WorkerReader::from_source(ReaderSource::Piece {
                    block: piece,
                    rooms,
                    _pool: PhantomData,
                }))
            }
        }
    }
}

impl<C: WorkerTableServicePort> StoredReadServicePort for WorkerReader<'_, C> {
    fn width(&self) -> Count {
        match self.source() {
            ReaderSource::Empty => Count::from(0),
            ReaderSource::Piece { block, .. } => Count::from(block.shape.as_ref().len()),
            ReaderSource::Table(inner) => Count::from(inner.shape().as_ref().len()),
        }
    }

    fn kind(&self, column: ColumnNumber) -> CellKind {
        match self.source() {
            ReaderSource::Empty => CellKind::Number,
            ReaderSource::Piece { block, .. } => shape_kind(&block.shape, column),
            ReaderSource::Table(inner) => shape_kind(inner.shape(), column),
        }
    }

    fn rows(&self) -> RowCount {
        match self.source() {
            ReaderSource::Empty => RowCount::from(0),
            ReaderSource::Piece { block, .. } => block.rows,
            ReaderSource::Table(inner) => match &inner.storage {
                TableStorage::Owned(owned) => owned.rows,
                TableStorage::Filled(filled) => filled.rows,
                TableStorage::Population(pop) => pop.rows,
            },
        }
    }

    #[inline]
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        match self.source() {
            ReaderSource::Empty => NULL_WORD,
            ReaderSource::Piece { block, .. } => {
                if usize::try_from(u32::from(row)).is_ok_and(|idx| idx < usize::from(block.rows)) {
                    block
                        .columns
                        .get(col_idx)
                        .map_or(NULL_WORD, |stored| words_service::at(&stored.words, row))
                } else {
                    NULL_WORD
                }
            }
            ReaderSource::Table(inner) => inner.cell_at(row, column),
        }
    }
}

/// Returns the declared `CellKind` at `column` of `shape`, defaulting to `CellKind::Number`.
#[inline]
fn shape_kind(shape: &ryo_table::table::schema::Shape, column: ColumnNumber) -> CellKind {
    let index = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
    shape
        .as_ref()
        .get(index)
        .map_or(CellKind::Number, |decl| decl.kind)
}

impl<C: WorkerTableServicePort> TableColumnsServicePort for WorkerReader<'_, C> {
    type Cursor<'c>
        = WorkerColumn<'c>
    where
        Self: 'c;

    fn column(&self, column: ColumnNumber) -> WorkerColumn<'_> {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        match self.source() {
            ReaderSource::Empty => column_service::wrap(ColumnCursor::Empty),
            ReaderSource::Piece { block, .. } => block
                .columns
                .get(col_idx)
                .map_or(column_service::wrap(ColumnCursor::Empty), |stored| {
                    column_service::wrap(ColumnCursor::Packed(&stored.words, block.rows))
                }),
            ReaderSource::Table(inner) => inner.column_at(column),
        }
    }
}

impl<C: WorkerTableServicePort> TableReadServicePort for WorkerReader<'_, C> {
    fn matching(&self, column: ColumnNumber, key: CellWord, into: &mut Vec<RowNumber>) {
        match self.source() {
            ReaderSource::Empty => into.clear(),
            ReaderSource::Piece { block, rooms, .. } => {
                let start = rooms.enter(crate::tables::types::StorePoint::ReaderMatching);
                into.clear();
                into.extend_from_slice(rooms.rows_of_piece(block, column, key).0);
                rooms.leave_matches(start, RowCount::from(into.len()));
            }
            ReaderSource::Table(inner) => {
                let start = inner
                    .context
                    .rooms()
                    .enter(crate::tables::types::StorePoint::ReaderMatching);
                match &inner.storage {
                    TableStorage::Population(pop) if reach(pop, column) == KeyReach::FilePieces => {
                        inner
                            .context
                            .population()
                            .matching_rows(pop, column, key, into);
                    }
                    TableStorage::Owned(_)
                    | TableStorage::Filled(_)
                    | TableStorage::Population(_) => {
                        into.clear();
                        into.extend_from_slice(self.rows_of(column, key).0);
                    }
                }
                inner
                    .context
                    .rooms()
                    .leave_matches(start, RowCount::from(into.len()));
            }
        }
    }

    fn rows_of(&self, column: ColumnNumber, key: CellWord) -> MatchedRows<'_> {
        match self.source() {
            ReaderSource::Empty => MatchedRows(&[]),
            ReaderSource::Piece { block, rooms, .. } => rooms.rows_of_piece(block, column, key),
            ReaderSource::Table(inner) => match &inner.storage {
                TableStorage::Owned(owned) => inner.owned_rows_of(owned, column, key),
                TableStorage::Filled(filled) => inner.filled_rows_of(filled, column, key),
                TableStorage::Population(pop) => inner.materialized_rows_of(pop, column, key),
            },
        }
    }

    fn find(&self, column: ColumnNumber, key: CellWord) -> impl Iterator<Item = RowNumber> + '_ {
        let selected = match self.source() {
            ReaderSource::Table(inner) => match &inner.storage {
                TableStorage::Population(pop) if reach(pop, column) == KeyReach::FilePieces => {
                    Some(
                        inner
                            .context
                            .population()
                            .find_in_population(pop, column, key),
                    )
                }
                TableStorage::Owned(_) | TableStorage::Filled(_) | TableStorage::Population(_) => {
                    None
                }
            },
            ReaderSource::Piece { .. } | ReaderSource::Empty => None,
        };
        let piece = match self.source() {
            ReaderSource::Piece { rooms, block, .. } => {
                Some(rooms.find_in_piece(block, column, key))
            }
            ReaderSource::Table(_) | ReaderSource::Empty => None,
        };
        let rows = if selected.is_some() || piece.is_some() {
            &[][..]
        } else {
            self.rows_of(column, key).0
        };
        rows.iter()
            .copied()
            .chain(selected.into_iter().flatten())
            .chain(piece.into_iter().flatten())
    }
}

impl StoredReadServicePort for RawFillReader<'_> {
    fn width(&self) -> Count {
        Count::from(self.filled.shape.as_ref().len())
    }
    fn kind(&self, column: ColumnNumber) -> CellKind {
        shape_kind(&self.filled.shape, column)
    }
    fn rows(&self) -> RowCount {
        self.filled.rows
    }
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        let row_idx = usize::try_from(u32::from(row)).unwrap_or(usize::MAX);
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        self.filled
            .columns
            .get(col_idx)
            .and_then(|col| col.get(row_idx))
            .copied()
            .unwrap_or(NULL_WORD)
    }
}

impl TableColumnsServicePort for RawFillReader<'_> {
    type Cursor<'c>
        = WorkerColumn<'c>
    where
        Self: 'c;
    fn column(&self, column: ColumnNumber) -> WorkerColumn<'_> {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        self.filled.columns.get(col_idx).map_or_else(
            || column_service::wrap(ColumnCursor::Empty),
            |col| column_service::wrap(ColumnCursor::Numbers(col.as_slice())),
        )
    }
}

use super::interface::WorkerReaderServicePort;

/// Open views over tables and file pieces.
pub(super) struct WorkerReaderService<I>
where
    I: Instruments,
{
    /// Injected instruments.
    instruments: I,
}
impl<I> WorkerReaderService<I>
where
    I: Instruments,
{
    /// Retain this worker's configured inputs.
    pub(super) fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I> WorkerReaderServicePort<I> for WorkerReaderService<I>
where
    I: Instruments,
{
    fn open<'t, C>(&self, table: &'t WorkerTable<C>) -> WorkerReader<'t, C>
    where
        C: WorkerTableServicePort<Kit = I> + 't,
    {
        self.instruments
            .measure_leaf(crate::tables::types::StorePoint::ReaderOpen.into(), || {
                WorkerReader::of_table(table)
            })
    }
    fn pieces<'t, C>(
        &self,
        table: &'t WorkerTable<C>,
        column: ColumnNumber,
        key: CellWord,
    ) -> WorkerPieces<'t, C>
    where
        C: WorkerTableServicePort<Kit = I> + 't,
    {
        WorkerPieces::for_table(table, column, key)
    }
}
