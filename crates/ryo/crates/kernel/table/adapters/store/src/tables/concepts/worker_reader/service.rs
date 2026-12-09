//! `StoredRead`, `TableColumns`, `TableRead` and `Iterator` implementations for `WorkerReader` and `WorkerPieces`.

use super::types::{PiecesCursor, RawFillReader, ReaderSource, WorkerPieces, WorkerReader};
use crate::column_pool::interface::ColumnPool;
use crate::tables::concepts::kept_indexes::service::{
    filled_rows_of, get_or_build, owned_rows_of, rows_for,
};
use crate::tables::concepts::packed_words::service as words_service;
use crate::tables::concepts::population::service::{
    PieceSelection, find_in_population, matching_piece_indices, matching_rows, materialize, reach,
};
use crate::tables::concepts::worker_column::service as column_service;
use crate::tables::concepts::worker_column::types::{ColumnCursor, WorkerColumn};
use crate::tables::concepts::worker_room::service::find_in_piece;
use crate::tables::concepts::worker_table::types::{TableStorage, WorkerTable, WorkerTableInner};
use crate::tables::constants::NULL_WORD;
use instrumentation::Instruments;
use ryo_table::table::service::columns;
use ryo_table::{
    CellKind, CellWord, ColumnNumber, Count, IndexKey, KeyReach, MatchedRows, RowCount, RowHit,
    RowNumber, StoredRead, TableColumns, TableRead,
};
use std::marker::PhantomData;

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
                instruments: &inner.instruments,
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
                instruments,
                ..
            } => {
                let current = usize::from(*index);
                let piece = match *selection {
                    PieceSelection::All => population.pieces.get(current)?,
                    PieceSelection::One(piece_idx) => {
                        if current != 0 {
                            return None;
                        }
                        population.pieces.get(piece_idx.0)?
                    }
                    PieceSelection::Slice(indices) => {
                        let &piece_idx = indices.get(current)?;
                        population.pieces.get(piece_idx.0)?
                    }
                };
                *index = Count::from(current.saturating_add(1));
                Some(WorkerReader::from_source(ReaderSource::Piece {
                    block: piece,
                    instruments,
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
            ReaderSource::Table(inner) => match &inner.storage {
                TableStorage::Owned(owned) => Count::from(columns(&owned.shape).len()),
                TableStorage::Filled(filled) => Count::from(columns(&filled.shape).len()),
                TableStorage::Population(pop) => Count::from(columns(&pop.shape).len()),
            },
        }
    }

    fn kind(&self, column: ColumnNumber) -> CellKind {
        let index = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        let shape = match self.source() {
            ReaderSource::Empty => return CellKind::Number,
            ReaderSource::Piece { block, .. } => &block.shape,
            ReaderSource::Table(inner) => match &inner.storage {
                TableStorage::Owned(owned) => &owned.shape,
                TableStorage::Filled(filled) => &filled.shape,
                TableStorage::Population(pop) => &pop.shape,
            },
        };
        columns(shape)
            .get(index)
            .map_or(CellKind::Number, |decl| decl.kind)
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
            ReaderSource::Piece { block, .. } => block
                .columns
                .get(col_idx)
                .map_or(NULL_WORD, |words| words_service::at(words, row)),
            ReaderSource::Table(inner) => cell_of_inner(inner, row, column),
        }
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
            .map_or(NULL_WORD, |cell| {
                #[cfg(test)]
                column_service::record_owned_cell(cell);
                *cell
            }),
        TableStorage::Filled(filled) => {
            let Some(col) = filled.columns.get(col_idx) else {
                return NULL_WORD;
            };
            let kind = columns(&filled.shape)
                .get(col_idx)
                .map_or(CellKind::Number, |decl| decl.kind);
            column_service::lent_cell(
                &filled.cache,
                column,
                row,
                col,
                kind,
                filled.word_map.get(),
                &inner.instruments,
            )
        }
        TableStorage::Population(pop) => {
            let full = materialize(pop, &inner.room, &inner.instruments);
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
            let kind = columns(&filled.shape)
                .get(col_idx)
                .map_or(CellKind::Number, |decl| decl.kind);
            column_service::lent_column(
                &filled.cache,
                column,
                col,
                kind,
                filled.word_map.get(),
                &inner.instruments,
            )
        }
        TableStorage::Population(pop) => {
            let full = materialize(pop, &inner.room, &inner.instruments);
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
            ReaderSource::Piece {
                block, instruments, ..
            } => {
                into.clear();
                let _hit: RowHit = find_in_piece(block, column, key, instruments, |row| {
                    into.push(row);
                    RowHit::Miss
                });
            }
            ReaderSource::Table(inner) => match &inner.storage {
                TableStorage::Population(pop) if reach(pop, column) == KeyReach::FilePieces => {
                    matching_rows(pop, column, key, &inner.instruments, into);
                }
                TableStorage::Owned(_) | TableStorage::Filled(_) | TableStorage::Population(_) => {
                    into.clear();
                    into.extend_from_slice(self.rows_of(column, key).0);
                }
            },
        }
    }

    fn rows_of(&self, column: ColumnNumber, key: CellWord) -> MatchedRows<'_> {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        match self.source() {
            ReaderSource::Empty | ReaderSource::Piece { .. } => MatchedRows(&[]),
            ReaderSource::Table(inner) => match &inner.storage {
                TableStorage::Owned(owned) => owned_rows_of(owned, column, key, &inner.instruments),
                TableStorage::Filled(filled) => {
                    filled_rows_of(filled, column, key, &inner.instruments)
                }
                TableStorage::Population(pop) => {
                    let full = materialize(pop, &inner.room, &inner.instruments);
                    let Some(col) = full.columns.get(col_idx) else {
                        return MatchedRows(&[]);
                    };
                    let row_len = usize::from(full.rows);
                    let Some(index) =
                        get_or_build(&full.indexes, column, &inner.instruments, || {
                            col.iter()
                                .take(row_len)
                                .map(|&word| IndexKey::from(u64::from(word)))
                        })
                    else {
                        return MatchedRows(&[]);
                    };
                    rows_for(index, key)
                }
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
            ReaderSource::Piece {
                block, instruments, ..
            } => find_in_piece(block, column, key, instruments, hit),
            ReaderSource::Table(inner) => match &inner.storage {
                TableStorage::Population(pop) => {
                    find_in_population(pop, column, key, &inner.instruments, hit)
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
        let index = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        columns(&self.filled.shape)
            .get(index)
            .map_or(CellKind::Number, |decl| decl.kind)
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
        self.filled
            .columns
            .get(col_idx)
            .map_or(column_service::wrap(ColumnCursor::Empty), |col| {
                column_service::wrap(ColumnCursor::Numbers(col.as_slice()))
            })
    }
}
