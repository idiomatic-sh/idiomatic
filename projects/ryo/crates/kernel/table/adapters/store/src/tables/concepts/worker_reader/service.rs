//! `StoredReadServicePort`, `TableColumnsServicePort`, `TableReadServicePort` and `Iterator` implementations for `WorkerReader` and `WorkerPieces`.
use super::interface::WorkerReaderServicePort;
use super::types::{PiecesCursor, ReaderSource, WorkerPieces};
use crate::tables::concepts::kept_indexes::interface::KeptIndexesServicePort;
use crate::tables::concepts::packed_population::interface::PackedPopulationServicePort;
use crate::tables::concepts::packed_population::types::{PieceSelection, Population};
use crate::tables::concepts::packed_words::types::PackedCell;
use crate::tables::concepts::worker_column::interface::WorkerColumnServicePort;
use crate::tables::concepts::worker_column::types::{ColumnCursor, NodeWord};
use crate::tables::concepts::worker_room::interface::WorkerRoomServicePort;
use crate::tables::concepts::worker_table::interface::WorkerTableServicePort;
use crate::tables::concepts::worker_table::types::TableView;
use crate::tables::concepts::worker_table::types::{
    FilledInner, OwnedInner, TableStorage, WorkerTableInner,
};
use crate::tables::constants::NULL_WORD;
use crate::tables::types::StorePoint;
use instrumentation::Instruments;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::row_lookup::types::{ColumnIndex, ColumnLookup, IndexKey};
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    CellKind, CellWord, Count, IndexState, KeyReach, MatchedRows, RowCount, RowNumber,
};
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_read::interface::TableReadServicePort;
use std::cell::OnceCell;
use std::marker::PhantomData;

/// A `Copy` reader over one table or piece (pointers only, no destructor).
pub(super) struct WorkerReader<'t, C: WorkerTableServicePort>(pub(super) ReaderSource<'t, C>);

impl<C: WorkerTableServicePort> Clone for WorkerReader<'_, C> {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}

impl<C: WorkerTableServicePort> Copy for WorkerReader<'_, C> {}

/// Raw untranslated `Copy` reader returned by `WorkerTablesServicePort::raw` for validated fill extent checks.
#[derive(Debug)]
pub(super) struct RawFillReader<'t, L> {
    /// Shared validated language fill read without translation.
    pub(super) filled: &'t FilledInner,
    /// The chosen column reader family.
    pub(super) columns: PhantomData<L>,
}

impl<L> Clone for RawFillReader<'_, L> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<L> Copy for RawFillReader<'_, L> {}
impl<'t, L> From<&'t FilledInner> for RawFillReader<'t, L> {
    fn from(filled: &'t FilledInner) -> Self {
        Self {
            filled,
            columns: PhantomData,
        }
    }
}

impl<'t, C: WorkerTableServicePort> From<ReaderSource<'t, C>> for WorkerReader<'t, C> {
    fn from(source: ReaderSource<'t, C>) -> Self {
        Self(source)
    }
}
impl<'t, C: WorkerTableServicePort> WorkerReader<'t, C> {
    /// Opens a `Copy` `WorkerReader` borrowing `table`.
    #[inline]
    #[must_use = "discarding the reader drops the borrowed table view"]
    fn of_table(table: &'t C::Table) -> Self {
        match TableView::from(&**table) {
            TableView::Attached(inner) => Self::from(ReaderSource::Table(inner)),
            TableView::Released => Self::from(ReaderSource::Empty),
        }
    }

    /// Returns the underlying `ReaderSource`.
    #[inline]
    #[must_use = "discarding the source drops the reader backing"]
    const fn source(&self) -> ReaderSource<'t, C> {
        self.0
    }
}

impl<'t, C: WorkerTableServicePort, R> WorkerPieces<'t, C, R> {
    /// Wraps a `PiecesCursor` in a `WorkerPieces` iterator.
    #[must_use = "discarding the piece iterator skips all matching pieces"]
    const fn from_cursor(cursor: PiecesCursor<'t, C>) -> Self {
        Self(cursor, PhantomData)
    }

    /// Opens a `WorkerPieces` iterator for `table` on `(column, key)`.
    #[must_use = "discarding the piece iterator skips matching pieces"]
    fn for_table(table: &'t C::Table, column: ColumnNumber, key: CellWord) -> Self {
        let TableView::Attached(inner) = TableView::from(&**table) else {
            return Self::from_cursor(PiecesCursor::Single(None));
        };
        match &inner.storage {
            TableStorage::Population(pop) => {
                let selection = inner
                    .context
                    .population
                    .matching_piece_indices(pop, column, key);
                Self::from_cursor(PiecesCursor::Population {
                    population: pop,
                    selection,
                    index: Count::from(0),
                    rooms: &inner.context.rooms,
                    _pool: PhantomData,
                })
            }
            TableStorage::Owned(_) | TableStorage::Filled(_) => {
                Self::from_cursor(PiecesCursor::Single(Some(ReaderSource::Table(inner))))
            }
        }
    }

    /// Borrows the underlying iterator cursor mutably.
    const fn cursor_mut(&mut self) -> &mut PiecesCursor<'t, C> {
        &mut self.0
    }
}

impl<'t, C, R> Iterator for WorkerPieces<'t, C, R>
where
    C: WorkerTableServicePort,
    R: From<ReaderSource<'t, C>>,
{
    type Item = R;

    fn next(&mut self) -> Option<Self::Item> {
        match self.cursor_mut() {
            PiecesCursor::Single(slot) => slot.take().map(Self::Item::from),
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
                Some(Self::Item::from(ReaderSource::Piece {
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
            ReaderSource::Table(inner) => Count::from(inner.as_ref().as_ref().len()),
        }
    }

    fn kind(&self, column: ColumnNumber) -> CellKind {
        match self.source() {
            ReaderSource::Empty => CellKind::Number,
            ReaderSource::Piece { block, .. } => shape_kind(&block.shape, column),
            ReaderSource::Table(inner) => shape_kind(inner.as_ref(), column),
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
                    block.columns.get(col_idx).map_or(NULL_WORD, |stored| {
                        CellWord::from(PackedCell(&stored.words, row))
                    })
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
fn shape_kind(shape: &Shape, column: ColumnNumber) -> CellKind {
    let index = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
    shape
        .as_ref()
        .get(index)
        .map_or(CellKind::Number, |decl| decl.kind)
}

impl<C: WorkerTableServicePort> TableColumnsServicePort for WorkerReader<'_, C> {
    type Cursor<'c>
        = <C::Columns as WorkerColumnServicePort>::Cursor<'c>
    where
        Self: 'c;

    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_> {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        match self.source() {
            ReaderSource::Empty => Self::Cursor::from(ColumnCursor::Empty),
            ReaderSource::Piece { block, .. } => block
                .columns
                .get(col_idx)
                .map_or(Self::Cursor::from(ColumnCursor::Empty), |stored| {
                    Self::Cursor::from(ColumnCursor::Packed(&stored.words, block.rows))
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
                let start = rooms.enter(StorePoint::ReaderMatching);
                into.clear();
                into.extend_from_slice(rooms.rows_of_piece(block, column, key).0);
                rooms.leave_matches(start, RowCount::from(into.len()));
            }
            ReaderSource::Table(inner) => {
                let start = inner.context.rooms.enter(StorePoint::ReaderMatching);
                match &inner.storage {
                    TableStorage::Population(pop)
                        if inner.context.population.reach(pop, column) == KeyReach::FilePieces =>
                    {
                        inner
                            .context
                            .population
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
                    .rooms
                    .leave_matches(start, RowCount::from(into.len()));
            }
        }
    }

    #[inline]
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
                TableStorage::Population(pop)
                    if inner.context.population.reach(pop, column) == KeyReach::FilePieces =>
                {
                    Some(
                        inner
                            .context
                            .population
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

    #[inline]
    fn index_state(&self, column: ColumnNumber) -> IndexState {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        match self.source() {
            ReaderSource::Empty => IndexState::Indexed,
            ReaderSource::Piece { block, .. } => {
                if block
                    .postings
                    .get()
                    .and_then(|slots| slots.get(col_idx))
                    .is_some_and(|slot| slot.get().is_some())
                {
                    IndexState::Indexed
                } else {
                    IndexState::Unindexed
                }
            }
            ReaderSource::Table(inner) => match &inner.storage {
                TableStorage::Owned(owned) => {
                    if owned
                        .indexes
                        .slots
                        .get(col_idx)
                        .is_some_and(|slot| slot.get().is_some())
                    {
                        IndexState::Indexed
                    } else {
                        IndexState::Unindexed
                    }
                }
                TableStorage::Filled(filled) => {
                    if filled
                        .indexes
                        .slots
                        .get(col_idx)
                        .is_some_and(|slot| slot.get().is_some())
                    {
                        IndexState::Indexed
                    } else {
                        IndexState::Unindexed
                    }
                }
                TableStorage::Population(_) => IndexState::Unindexed,
            },
        }
    }

    #[inline]
    fn column_lookup(&self, column: ColumnNumber) -> ColumnLookup<'_> {
        match self.source() {
            ReaderSource::Empty | ReaderSource::Piece { .. } => ColumnLookup::Unavailable,
            ReaderSource::Table(inner) => match &inner.storage {
                TableStorage::Owned(owned) => inner
                    .owned_index(owned, column)
                    .map_or(ColumnLookup::Unavailable, ColumnLookup::from),
                TableStorage::Filled(filled) => inner
                    .filled_index(filled, column)
                    .map_or(ColumnLookup::Unavailable, ColumnLookup::from),
                TableStorage::Population(pop) => {
                    if inner.context.population.reach(pop, column) == KeyReach::FilePieces {
                        ColumnLookup::Unavailable
                    } else {
                        inner
                            .materialized_index(pop, column)
                            .map_or(ColumnLookup::Unavailable, ColumnLookup::from)
                    }
                }
            },
        }
    }
}

impl<L> StoredReadServicePort for RawFillReader<'_, L> {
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

impl<C: WorkerTableServicePort> TableColumnsServicePort for RawFillReader<'_, C> {
    type Cursor<'c>
        = <C::Columns as WorkerColumnServicePort>::Cursor<'c>
    where
        Self: 'c;
    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_> {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        self.filled.columns.get(col_idx).map_or_else(
            || Self::Cursor::from(ColumnCursor::Empty),
            |col| Self::Cursor::from(ColumnCursor::Numbers(col.as_slice())),
        )
    }
}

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
impl<I, C> WorkerReaderServicePort<C> for WorkerReaderService<I>
where
    I: Instruments,
    C: WorkerTableServicePort<Kit = I>,
{
    type Table = C::Table;
    type Reader<'t>
        = WorkerReader<'t, C>
    where
        C: 't;
    type Pieces<'t>
        = WorkerPieces<'t, C, Self::Reader<'t>>
    where
        C: 't;
    fn open<'t>(&self, table: &'t Self::Table) -> Self::Reader<'t>
    where
        C: 't,
    {
        self.instruments
            .measure_leaf(StorePoint::ReaderOpen.into(), || {
                Self::Reader::of_table(table)
            })
    }
    type Raw<'t>
        = RawFillReader<'t, C>
    where
        C: 't;
    fn raw<'t>(&self, filled: &'t FilledInner) -> Self::Raw<'t>
    where
        C: 't,
    {
        Self::Raw::from(filled)
    }
    fn pieces<'t>(
        &self,
        table: &'t Self::Table,
        column: ColumnNumber,
        key: CellWord,
    ) -> Self::Pieces<'t>
    where
        C: 't,
    {
        Self::Pieces::for_table(table, column, key)
    }
}
impl<P, R, X, L, A> WorkerTableInner<P, R, X, L, A>
where
    R: WorkerRoomServicePort,
    X: KeptIndexesServicePort,
    L: WorkerColumnServicePort,
    A: PackedPopulationServicePort,
{
    /// Reads one cell from this table backing.
    #[inline]
    fn cell_at(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        let row_idx = usize::try_from(u32::from(row)).unwrap_or(usize::MAX);
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        match &self.storage {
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
                let kind = filled
                    .shape
                    .as_ref()
                    .get(col_idx)
                    .map_or(CellKind::Number, |decl| decl.kind);
                self.context.columns.lent_cell(
                    &filled.cache,
                    column,
                    row,
                    col,
                    kind,
                    filled.word_map.get().into(),
                )
            }
            TableStorage::Population(pop) => {
                if let Some(full) = pop.materialized.get() {
                    return full
                        .columns
                        .get(col_idx)
                        .and_then(|col| col.get(row_idx))
                        .copied()
                        .unwrap_or(NULL_WORD);
                }
                match pop.pieces.as_slice() {
                    [] => NULL_WORD,
                    [only] => {
                        if row_idx < usize::from(only.rows) {
                            only.columns.get(col_idx).map_or(NULL_WORD, |stored| {
                                CellWord::from(PackedCell(&stored.words, row))
                            })
                        } else {
                            NULL_WORD
                        }
                    }
                    pieces => L::Cursor::from(ColumnCursor::Population {
                        pieces,
                        offsets: self.context.population.piece_offsets(pop),
                        column,
                    })
                    .at(row),
                }
            }
        }
    }

    /// Opens a `ColumnReader` cursor for `column` on this table backing.
    fn column_at(&self, column: ColumnNumber) -> L::Cursor<'_> {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        match &self.storage {
            TableStorage::Owned(owned) => owned
                .columns
                .get(col_idx)
                .map_or(L::Cursor::from(ColumnCursor::Empty), |col| {
                    L::Cursor::from(ColumnCursor::Owned(col.as_slice()))
                }),
            TableStorage::Filled(filled) => {
                let Some(col) = filled.columns.get(col_idx) else {
                    return L::Cursor::from(ColumnCursor::Empty);
                };
                let kind = filled
                    .shape
                    .as_ref()
                    .get(col_idx)
                    .map_or(CellKind::Number, |decl| decl.kind);
                self.context.columns.lent_column(
                    &filled.cache,
                    column,
                    col,
                    kind,
                    filled.word_map.get().into(),
                )
            }
            TableStorage::Population(pop) => {
                if let Some(full) = pop.materialized.get() {
                    return full
                        .columns
                        .get(col_idx)
                        .map_or(L::Cursor::from(ColumnCursor::Empty), |col| {
                            L::Cursor::from(ColumnCursor::Owned(col.as_slice()))
                        });
                }
                if col_idx >= pop.shape.as_ref().len() {
                    return L::Cursor::from(ColumnCursor::Empty);
                }
                match pop.pieces.as_slice() {
                    [] => L::Cursor::from(ColumnCursor::Empty),
                    [only] => only
                        .columns
                        .get(col_idx)
                        .map_or(L::Cursor::from(ColumnCursor::Empty), |stored| {
                            L::Cursor::from(ColumnCursor::Packed(&stored.words, only.rows))
                        }),
                    pieces => L::Cursor::from(ColumnCursor::Population {
                        pieces,
                        offsets: self.context.population.piece_offsets(pop),
                        column,
                    }),
                }
            }
        }
    }

    /// Resolves or builds an owned table's lazily-built column index using a zero-copy word slice.
    #[inline]
    fn owned_index<'a>(
        &'a self,
        owned: &'a OwnedInner,
        column: ColumnNumber,
    ) -> Option<&'a ColumnIndex> {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        let col = owned.columns.get(col_idx)?;
        let rows = usize::from(owned.rows);
        let slice = col.get(..rows).unwrap_or(col.as_slice());
        self.context
            .indexes
            .get_or_build_slice(&owned.indexes, column, slice)
            .ok()
    }

    /// Looks up `key` in an owned table's lazily-built column index.
    #[inline]
    fn owned_rows_of<'a>(
        &'a self,
        owned: &'a OwnedInner,
        column: ColumnNumber,
        key: CellWord,
    ) -> MatchedRows<'a> {
        self.owned_index(owned, column)
            .map_or(MatchedRows(&[]), |index| {
                self.context.indexes.rows_for(index, key)
            })
    }

    /// Resolves or builds a filled table's lazily-built column index (zero-copy for raw/cached slices).
    #[inline]
    fn filled_index<'a>(
        &'a self,
        filled: &'a FilledInner,
        column: ColumnNumber,
    ) -> Option<&'a ColumnIndex> {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        let col = filled.columns.get(col_idx)?;
        let kind = filled
            .shape
            .as_ref()
            .get(col_idx)
            .map_or(CellKind::Number, |decl| decl.kind);
        let rows = usize::from(filled.rows);
        let indexes = &self.context.indexes;
        let index = if let Some(cached) = filled.cache.cells.get(col_idx).and_then(OnceCell::get) {
            let slice = cached.get(..rows).unwrap_or(cached.as_slice());
            indexes.get_or_build_slice(&filled.indexes, column, slice)
        } else {
            match kind {
                CellKind::Node => indexes.get_or_build(&filled.indexes, column, {
                    col.iter()
                        .take(rows)
                        .map(|&word| IndexKey::from(u64::from(CellWord::from(NodeWord(word)))))
                }),
                CellKind::Symbol => {
                    if let Some(map) = filled.word_map.get() {
                        indexes.get_or_build(&filled.indexes, column, {
                            col.iter().take(rows).map(|&word| {
                                IndexKey::from(u64::from(CellWord::from(u64::from(u32::from(
                                    map[word],
                                )))))
                            })
                        })
                    } else {
                        let slice = col.get(..rows).unwrap_or(col.as_slice());
                        indexes.get_or_build_slice(&filled.indexes, column, slice)
                    }
                }
                CellKind::File | CellKind::Span | CellKind::Number | CellKind::Flag => {
                    let slice = col.get(..rows).unwrap_or(col.as_slice());
                    indexes.get_or_build_slice(&filled.indexes, column, slice)
                }
            }
        };
        index.ok()
    }

    /// Looks up `key` in a filled table's lazily-built column index (one-pass exact-size key iterator).
    #[inline]
    fn filled_rows_of<'a>(
        &'a self,
        filled: &'a FilledInner,
        column: ColumnNumber,
        key: CellWord,
    ) -> MatchedRows<'a> {
        self.filled_index(filled, column)
            .map_or(MatchedRows(&[]), |built| {
                self.context.indexes.rows_for(built, key)
            })
    }

    /// Materializes `pop` once and resolves or builds its lazily-built whole-table index.
    #[inline]
    fn materialized_index<'a>(
        &'a self,
        pop: &'a Population,
        column: ColumnNumber,
    ) -> Option<&'a ColumnIndex> {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        let full = self.context.population.materialize(pop);
        let col = full.columns.get(col_idx)?;
        let row_len = usize::from(full.rows);
        let slice = col.get(..row_len).unwrap_or(col.as_slice());
        self.context
            .indexes
            .get_or_build_slice(&full.indexes, column, slice)
            .ok()
    }

    /// Materializes `pop` once and looks up `key` in its lazily-built whole-table index.
    #[inline]
    fn materialized_rows_of<'a>(
        &'a self,
        pop: &'a Population,
        column: ColumnNumber,
        key: CellWord,
    ) -> MatchedRows<'a> {
        self.materialized_index(pop, column)
            .map_or(MatchedRows(&[]), |index| {
                self.context.indexes.rows_for(index, key)
            })
    }
}
