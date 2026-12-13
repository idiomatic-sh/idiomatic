//! `StoredRead`, `TableColumns`, `TableRead` and `Iterator` implementations for `WorkerReader` and `WorkerPieces`.

use super::types::{PiecesCursor, RawFillReader, ReaderSource, WorkerPieces, WorkerReader};
use crate::tables::concepts::packed_words::service as words_service;
use crate::tables::concepts::population::interface::Populations as _;
use crate::tables::concepts::population::service::{matching_piece_indices, reach};
use crate::tables::concepts::population::types::PieceSelection;
use crate::tables::concepts::worker_table::interface::{FillColumns, TableHandles};

use crate::tables::concepts::worker_column::types::{ColumnCursor, WorkerColumn};
use crate::tables::concepts::worker_reader::interface::{TableLookup as _, TableView as _};
use crate::tables::concepts::worker_room::interface::WorkerRooms as _;
use crate::tables::concepts::worker_table::types::{TableStorage, WorkerTable};
use crate::tables::constants::NULL_WORD;

use ryo_table::table::service::columns;
use ryo_table::{
    CellKind, CellWord, ColumnNumber, Count, KeyReach, MatchedRows, RowCount, RowHit, RowNumber,
    StoredRead, TableColumns, TableRead,
};

impl<'t, C: FillColumns> WorkerReader<'t, C> {
    /// Wraps a borrowed `ReaderSource` in a `WorkerReader`.
    #[inline]
    #[must_use = "discarding the reader drops the table view"]
    pub(crate) const fn from_source(source: ReaderSource<'t, C>) -> Self {
        Self(source)
    }

    /// Opens a `Copy` `WorkerReader` borrowing `table`.
    #[inline]
    #[must_use = "discarding the reader drops the borrowed table view"]
    pub(crate) fn of_table(table: &'t WorkerTable<C>) -> Self
    where
        C: TableHandles,
    {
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

impl<'t, C: FillColumns> WorkerPieces<'t, C> {
    /// Wraps a `PiecesCursor` in a `WorkerPieces` iterator.
    #[must_use = "discarding the piece iterator skips all matching pieces"]
    pub(crate) const fn from_cursor(cursor: PiecesCursor<'t, C>) -> Self {
        Self(cursor)
    }

    /// Opens a `WorkerPieces` iterator for `table` on `(column, key)`.
    #[must_use = "discarding the piece iterator skips matching pieces"]
    pub(crate) fn for_table(table: &'t WorkerTable<C>, column: ColumnNumber, key: CellWord) -> Self
    where
        C: TableHandles,
    {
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
                    worker: &inner.context,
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

impl<'t, C: TableHandles> Iterator for WorkerPieces<'t, C> {
    type Item = WorkerReader<'t, C>;

    fn next(&mut self) -> Option<Self::Item> {
        match self.cursor_mut() {
            PiecesCursor::Single(slot) => slot.take(),
            PiecesCursor::Population {
                population,
                selection,
                index,
                worker,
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
                    worker,
                }))
            }
        }
    }
}

impl<C: TableHandles> StoredRead for WorkerReader<'_, C> {
    fn width(&self) -> Count {
        match self.source() {
            ReaderSource::Empty => Count::from(0),
            ReaderSource::Piece { block, .. } => Count::from(columns(&block.shape).len()),
            ReaderSource::Table(inner) => Count::from(columns(inner.shape()).len()),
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
fn shape_kind(shape: &ryo_table::Shape, column: ColumnNumber) -> CellKind {
    let index = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
    columns(shape)
        .get(index)
        .map_or(CellKind::Number, |decl| decl.kind)
}

impl<C: TableHandles> TableColumns for WorkerReader<'_, C> {
    type Cursor<'c>
        = WorkerColumn<'c>
    where
        Self: 'c;

    fn column(&self, column: ColumnNumber) -> WorkerColumn<'_> {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        match self.source() {
            ReaderSource::Empty => WorkerColumn::from_cursor(ColumnCursor::Empty),
            ReaderSource::Piece { block, .. } => block
                .columns
                .get(col_idx)
                .map_or(WorkerColumn::from_cursor(ColumnCursor::Empty), |stored| {
                    WorkerColumn::from_cursor(ColumnCursor::Packed(&stored.words, block.rows))
                }),
            ReaderSource::Table(inner) => inner.column_at(column),
        }
    }
}

impl<C: TableHandles> TableRead for WorkerReader<'_, C> {
    fn matching(&self, column: ColumnNumber, key: CellWord, into: &mut Vec<RowNumber>) {
        match self.source() {
            ReaderSource::Empty => into.clear(),
            ReaderSource::Piece { block, worker, .. } => {
                let start = worker
                    .rooms()
                    .enter(crate::tables::types::StorePoint::ReaderMatching);
                into.clear();
                let _hit: RowHit = worker.rooms().find_in_piece(block, column, key, |row| {
                    into.push(row);
                    RowHit::Miss
                });
                worker
                    .rooms()
                    .leave_matches(start, RowCount::from(into.len()));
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
            ReaderSource::Piece { block, worker, .. } => {
                worker.rooms().rows_of_piece(block, column, key)
            }
            ReaderSource::Table(inner) => inner.rows_of(column, key),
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
            ReaderSource::Piece { block, worker, .. } => {
                worker.rooms().find_in_piece(block, column, key, hit)
            }
            ReaderSource::Table(inner) => match &inner.storage {
                TableStorage::Population(pop) if reach(pop, column) == KeyReach::FilePieces => {
                    inner
                        .context
                        .population()
                        .find_in_population(pop, column, key, hit)
                }
                TableStorage::Owned(_) | TableStorage::Filled(_) | TableStorage::Population(_) => {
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
            || WorkerColumn::from_cursor(ColumnCursor::Empty),
            |col| WorkerColumn::from_cursor(ColumnCursor::Numbers(col.as_slice())),
        )
    }
}
