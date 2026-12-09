//! `StoredRead`, `TableColumns`, `TableRead` and `Iterator` implementations for `WorkerReader` and `WorkerPieces`.

use super::types::{
    PiecesCursor, RawFillReader, ReaderSource, WorkerPieces, WorkerReader, wrap_worker_pieces,
    wrap_worker_reader,
};
use crate::column_pool::interface::ColumnPool;
use crate::tables::concepts::packed_words::service as words_service;
use crate::tables::concepts::population::service::{matching_piece_indices, reach};
use crate::tables::concepts::population::types::PieceSelection;
use crate::tables::concepts::worker_column::service as column_service;
use crate::tables::concepts::worker_column::types::{ColumnCursor, WorkerColumn};
use crate::tables::concepts::worker_table::types::{TableStorage, WorkerTable, WorkerTableInner};
use crate::tables::constants::NULL_WORD;
use instrumentation::Instruments;
use ryo_table::table::service::columns;
use ryo_table::{
    CellKind, CellWord, ColumnNumber, Count, KeyReach, MatchedRows, RowCount, RowHit, RowNumber,
    StoredRead, TableColumns, TableRead,
};
use std::marker::PhantomData;

impl<'t, P: ColumnPool, I> WorkerReader<'t, P, I> {
    /// Wraps a borrowed `ReaderSource` in a `WorkerReader`.
    #[inline]
    #[must_use = "discarding the reader drops the table view"]
    pub(crate) const fn from_source(source: ReaderSource<'t, P, I>) -> Self {
        wrap_worker_reader(source)
    }

    /// Returns the underlying `ReaderSource`.
    #[inline]
    #[must_use = "discarding the source drops the reader backing"]
    pub(crate) fn source(&self) -> ReaderSource<'t, P, I> {
        *self.as_ref()
    }
}

impl<'t, P: ColumnPool, I> WorkerPieces<'t, P, I> {
    /// Wraps a `PiecesCursor` in a `WorkerPieces` iterator.
    #[must_use = "discarding the piece iterator skips all matching pieces"]
    pub(crate) const fn from_cursor(cursor: PiecesCursor<'t, P, I>) -> Self {
        wrap_worker_pieces(cursor)
    }

    /// Borrows the underlying iterator cursor mutably.
    pub(crate) fn cursor_mut(&mut self) -> &mut PiecesCursor<'t, P, I> {
        self.as_mut()
    }
}

/// Opens a `Copy` `WorkerReader` borrowing `table`.
#[inline]
#[must_use = "discarding the reader drops the borrowed table view"]
pub(crate) fn read_table<P, I>(table: &WorkerTable<P, I>) -> WorkerReader<'_, P, I>
where
    P: ColumnPool,
{
    match table.inner() {
        Some(inner) => WorkerReader::from_source(ReaderSource::Table(inner)),
        None => WorkerReader::from_source(ReaderSource::Empty),
    }
}

/// Opens a `WorkerPieces` iterator for `table` on `(column, key)`.
#[must_use = "discarding the piece iterator skips matching pieces"]
pub(crate) fn pieces_for<P, I>(
    table: &WorkerTable<P, I>,
    column: ColumnNumber,
    key: CellWord,
) -> WorkerPieces<'_, P, I>
where
    P: ColumnPool,
{
    let Some(inner) = table.inner() else {
        return WorkerPieces::from_cursor(PiecesCursor::Single(None));
    };
    match &inner.storage {
        TableStorage::Population(pop) => {
            let selection = matching_piece_indices(pop, column, key);
            WorkerPieces::from_cursor(PiecesCursor::Population {
                population: pop,
                selection,
                index: Count::from(0),
                rooms: inner.population.rooms(),
                _pool: PhantomData,
            })
        }
        TableStorage::Owned(_) | TableStorage::Filled(_) => WorkerPieces::from_cursor(
            PiecesCursor::Single(Some(WorkerReader::from_source(ReaderSource::Table(inner)))),
        ),
    }
}

impl<'t, P: ColumnPool, I: Instruments> Iterator for WorkerPieces<'t, P, I> {
    type Item = WorkerReader<'t, P, I>;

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

impl<P: ColumnPool, I: Instruments> StoredRead for WorkerReader<'_, P, I> {
    fn width(&self) -> Count {
        match self.source() {
            ReaderSource::Empty => Count::from(0),
            ReaderSource::Piece { block, .. } => Count::from(columns(&block.shape).len()),
            ReaderSource::Table(inner) => Count::from(columns(inner_shape(inner)).len()),
        }
    }

    fn kind(&self, column: ColumnNumber) -> CellKind {
        match self.source() {
            ReaderSource::Empty => CellKind::Number,
            ReaderSource::Piece { block, .. } => shape_kind(&block.shape, column),
            ReaderSource::Table(inner) => shape_kind(inner_shape(inner), column),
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
                        .map_or(NULL_WORD, |words| words_service::at(words, row))
                } else {
                    NULL_WORD
                }
            }
            ReaderSource::Table(inner) => cell_of_inner(inner, row, column),
        }
    }
}

/// Returns the declared `CellKind` at `column` of `shape`, defaulting to `CellKind::Number`.
#[inline]
fn shape_kind(shape: &ryo_table::Shape, column: ColumnNumber) -> CellKind {
    let index = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
    columns(shape)
        .get(index)
        .map_or(CellKind::Number, |decl| decl.kind)
}

/// Borrows the declared `Shape` of a `WorkerTableInner`.
#[inline]
fn inner_shape<P, I>(inner: &WorkerTableInner<P, I>) -> &ryo_table::Shape
where
    P: ColumnPool,
{
    match &inner.storage {
        TableStorage::Owned(owned) => &owned.shape,
        TableStorage::Filled(filled) => &filled.shape,
        TableStorage::Population(pop) => &pop.shape,
    }
}

/// Reads one cell from a `WorkerTableInner`.
#[inline]
fn cell_of_inner<P, I>(
    inner: &WorkerTableInner<P, I>,
    row: RowNumber,
    column: ColumnNumber,
) -> CellWord
where
    P: ColumnPool,
    I: Instruments,
{
    let row_idx = usize::try_from(u32::from(row)).unwrap_or(usize::MAX);
    let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
    match &inner.storage {
        TableStorage::Owned(owned) => owned
            .columns
            .get(col_idx)
            .and_then(|col| col.get(row_idx))
            .copied()
            .unwrap_or(NULL_WORD),
        TableStorage::Filled(filled) => {
            let Some(col) = filled.columns.get(col_idx) else {
                return NULL_WORD;
            };
            let kind = shape_kind(&filled.shape, column);
            inner
                .columns
                .lent_cell(&filled.cache, column, row, col, kind, filled.word_map.get())
        }
        TableStorage::Population(pop) => {
            let full = inner.population.materialize(pop);
            full.columns
                .get(col_idx)
                .and_then(|col| col.get(row_idx))
                .copied()
                .unwrap_or(NULL_WORD)
        }
    }
}

impl<P: ColumnPool, I: Instruments> TableColumns for WorkerReader<'_, P, I> {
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
                .map_or(column_service::wrap(ColumnCursor::Empty), |words| {
                    column_service::wrap(ColumnCursor::Packed(words))
                }),
            ReaderSource::Table(inner) => column_of_inner(inner, column),
        }
    }
}

/// Opens a `WorkerColumn` cursor for `column` on a `WorkerTableInner`.
fn column_of_inner<P, I>(inner: &WorkerTableInner<P, I>, column: ColumnNumber) -> WorkerColumn<'_>
where
    P: ColumnPool,
    I: Instruments,
{
    let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
    match &inner.storage {
        TableStorage::Owned(owned) => owned
            .columns
            .get(col_idx)
            .map_or(column_service::wrap(ColumnCursor::Empty), |col| {
                column_service::wrap(ColumnCursor::Owned(col.as_slice()))
            }),
        TableStorage::Filled(filled) => {
            let Some(col) = filled.columns.get(col_idx) else {
                return column_service::wrap(ColumnCursor::Empty);
            };
            let kind = shape_kind(&filled.shape, column);
            inner
                .columns
                .lent_column(&filled.cache, column, col, kind, filled.word_map.get())
        }
        TableStorage::Population(pop) => {
            let full = inner.population.materialize(pop);
            full.columns
                .get(col_idx)
                .map_or(column_service::wrap(ColumnCursor::Empty), |col| {
                    column_service::wrap(ColumnCursor::Owned(col.as_slice()))
                })
        }
    }
}

impl<P: ColumnPool, I: Instruments> TableRead for WorkerReader<'_, P, I> {
    fn matching(&self, column: ColumnNumber, key: CellWord, into: &mut Vec<RowNumber>) {
        match self.source() {
            ReaderSource::Empty => into.clear(),
            ReaderSource::Piece { block, rooms, .. } => {
                into.clear();
                let _hit: RowHit = rooms.find_in_piece(block, column, key, |row| {
                    into.push(row);
                    RowHit::Miss
                });
            }
            ReaderSource::Table(inner) => match &inner.storage {
                TableStorage::Population(pop) if reach(pop, column) == KeyReach::FilePieces => {
                    inner.population.matching_rows(pop, column, key, into);
                }
                TableStorage::Owned(_) | TableStorage::Filled(_) | TableStorage::Population(_) => {
                    into.clear();
                    into.extend_from_slice(self.rows_of(column, key).0);
                }
            },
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

    fn find(
        &self,
        column: ColumnNumber,
        key: CellWord,
        mut hit: impl FnMut(RowNumber) -> RowHit,
    ) -> RowHit {
        match self.source() {
            ReaderSource::Empty => RowHit::Miss,
            ReaderSource::Piece { block, rooms, .. } => {
                rooms.find_in_piece(block, column, key, hit)
            }
            ReaderSource::Table(inner) => match &inner.storage {
                TableStorage::Population(pop) => {
                    inner.population.find_in_population(pop, column, key, hit)
                }
                TableStorage::Owned(_) | TableStorage::Filled(_) => {
                    for &row in self.rows_of(column, key).0 {
                        if hit(row) == RowHit::Hit {
                            return RowHit::Hit;
                        }
                    }
                    RowHit::Miss
                }
            },
        }
    }
}

impl StoredRead for RawFillReader<'_> {
    fn width(&self) -> Count {
        Count::from(columns(&self.filled.shape).len())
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

impl TableColumns for RawFillReader<'_> {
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
