//! `TableService` constructors, indexed row lookups, and metadata accessors for `WorkerTable`.

use super::interface::{FillColumns, TableHandles};
use super::types::{FilledInner, OwnedInner, TableId, TableStorage, WorkerTable, WorkerTableInner};
use crate::column_pool::interface::ColumnBuffers as _;
use crate::column_pool::interface::ColumnPool;
use crate::column_pool::types::PoolColumns;
use crate::tables::concepts::kept_indexes::interface::IndexRows as _;
use crate::tables::concepts::kept_indexes::interface::Indexes;
use crate::tables::concepts::packed_words::service as words_service;
use crate::tables::concepts::population::interface::Populations;
use crate::tables::concepts::population::service::piece_offsets;
use crate::tables::concepts::population::types::Population;
use crate::tables::concepts::worker_column::interface::LentColumns;
use crate::tables::concepts::worker_column::interface::NodeWord as _;
use crate::tables::concepts::worker_column::types::{ColumnCursor, WorkerColumn};
use crate::tables::concepts::worker_reader::interface::{TableLookup, TableView};
use crate::tables::concepts::worker_room::interface::WorkerRooms;
use crate::tables::concepts::worker_room::types::WorkerRoom;
use crate::tables::constants::{MAX_SPARE_COLUMN_CAP, NULL_WORD};
use instrumentation::Instruments;
use ryo_table::ColumnRead as _;
use ryo_table::table::service::{columns as shape_columns, run_word};
use ryo_table::{
    CellKind, CellWord, ColumnNumber, Count, IndexKey, MatchedRows, RowCount, RowNumber, Shape,
};
use std::cell::OnceCell;
use std::rc::Rc;

/// Allocate and bind worker tables using the injected pool and lookup services.
#[derive(Debug)]
pub struct TableService<P, I, R, X, L, M> {
    /// Pool scoped to this worker.
    pool: P,
    /// Recorder for table operations.
    instruments: I,
    /// Room identities and postings.
    rooms: Rc<R>,
    /// Column index cache.
    indexes: Rc<X>,
    /// Lent-column translator.
    columns: L,
    /// Packed population operations.
    population: Rc<M>,
}

impl<P, I: Instruments, R, X, L, M> TableService<P, I, R, X, L, M> {
    /// Bind one worker's dependencies.
    #[must_use = "discarding the service releases the worker resources"]
    pub(crate) const fn new(
        pool: P,
        instruments: I,
        rooms: Rc<R>,
        indexes: Rc<X>,
        columns: L,
        population: Rc<M>,
    ) -> Self {
        Self {
            pool,
            instruments,
            rooms,
            indexes,
            columns,
            population,
        }
    }
}

impl<P: ColumnPool, I, R, X, L, M> FillColumns for TableService<P, I, R, X, L, M> {
    type Pool = P;
    fn pool(&self) -> &P {
        &self.pool
    }
    /// Acquires up to `width` reusable columns from this worker's bounded `ColumnPool` for a fill.
    fn take_fill_columns(&self, width: Count) -> Vec<Vec<CellWord>> {
        let mut columns = self.pool.list(width);
        if usize::from(width) > 0 {
            self.pool.take(RowCount::from(0), width, &mut columns);
        }
        columns.into_vec()
    }

    /// Returns released fill columns through this worker's bounded `ColumnPool`, dropping
    /// zero-capacity and giant outlier columns (`capacity > MAX_SPARE_COLUMN_CAP`) directly.
    fn return_fill_columns(&self, mut columns: Vec<Vec<CellWord>>) {
        columns.retain(|column| {
            let cap = column.capacity();
            cap > 0 && cap <= MAX_SPARE_COLUMN_CAP
        });
        if columns.is_empty() {
            return;
        }
        self.pool.give(PoolColumns::from_vec(columns));
    }
}

impl<C: FillColumns> WorkerTable<C> {
    /// Wraps a shared `WorkerTableInner` in a `WorkerTable`.
    #[must_use = "discarding the table handle drops its backing storage"]
    pub(crate) fn from_inner(inner: Rc<WorkerTableInner<C>>) -> Self {
        Self { inner: Some(inner) }
    }
}
impl<C: TableHandles> TableView for WorkerTable<C> {
    type Inner = WorkerTableInner<C>;
    /// Borrows the inner table storage if still attached.
    fn inner(&self) -> Option<&WorkerTableInner<C>> {
        self.inner.as_deref()
    }

    /// Returns the row count of this `WorkerTable`.
    fn row_count(&self) -> RowCount {
        let Some(inner) = self.inner() else {
            return RowCount::from(0);
        };
        match &inner.storage {
            TableStorage::Owned(owned) => owned.rows,
            TableStorage::Filled(filled) => filled.rows,
            TableStorage::Population(pop) => pop.rows,
        }
    }
}
#[cfg(test)]
impl<C: FillColumns> WorkerTable<C> {
    /// Borrows the shared `Rc` inner handle in tests asserting zero-copy sharing.
    #[must_use = "discarding the Rc reference drops the sharing assertion"]
    pub(crate) fn inner_rc(&self) -> Option<&Rc<WorkerTableInner<C>>> {
        self.inner.as_ref()
    }

    /// Returns a reference to the `Shape` of this `WorkerTable`.
    #[must_use = "discarding the shape ignores table metadata"]
    pub(crate) fn shape(&self) -> Option<&Shape>
    where
        C: TableHandles,
    {
        Some(self.inner()?.shape())
    }
}

impl<
    P: ColumnPool,
    I: Instruments,
    R: WorkerRooms<I, Shared = WorkerRoom>,
    X: Indexes,
    L: LentColumns,
    M: Populations,
> TableHandles for TableService<P, I, R, X, L, M>
{
    type Table = WorkerTable<Self>;
    type Filled = FilledInner;
    type Kit = I;
    type Rooms = R;
    type Indexes = X;
    type Columns = L;
    type Population = M;
    fn instruments(&self) -> &I {
        &self.instruments
    }
    fn rooms(&self) -> &R {
        &self.rooms
    }
    fn indexes(&self) -> &X {
        &self.indexes
    }
    fn columns(&self) -> &L {
        &self.columns
    }
    fn population(&self) -> &M {
        &self.population
    }

    /// Wraps computed columns in a `WorkerTable`.
    fn wrap_owned(
        self: &Rc<Self>,
        shape: Shape,
        rows: RowCount,
        columns: Vec<Vec<CellWord>>,
    ) -> WorkerTable<Self> {
        self.wrap_owned_with_retained(shape, rows, columns, Count::from(0))
    }

    /// Wraps computed or retained columns in a `WorkerTable`, carrying `retained_cells` for pool release.
    fn wrap_owned_with_retained(
        self: &Rc<Self>,
        shape: Shape,
        rows: RowCount,
        columns: Vec<Vec<CellWord>>,
        retained_cells: Count,
    ) -> WorkerTable<Self> {
        self.instruments
            .measure(crate::tables::types::StorePoint::TableOwned.into(), || {
                let width = Count::from(shape_columns(&shape).len());
                let indexes = self.indexes.new_kept(width);
                let id = TableId(self.rooms.next_stamp());
                WorkerTable::from_inner(Rc::new(WorkerTableInner {
                    id,
                    storage: TableStorage::Owned(OwnedInner {
                        shape,
                        rows,
                        columns,
                        indexes,
                        retained_cells,
                    }),
                    context: Rc::clone(self),
                }))
            })
    }

    /// Wraps a shared `FilledInner` in a `WorkerTable`.
    fn wrap_filled(self: &Rc<Self>, filled: Rc<FilledInner>) -> WorkerTable<Self> {
        let id = TableId(self.rooms.next_stamp());
        WorkerTable::from_inner(Rc::new(WorkerTableInner {
            id,
            storage: TableStorage::Filled(filled),
            context: Rc::clone(self),
        }))
    }

    /// Wraps a `Population` in a `WorkerTable`.
    fn wrap_population(self: &Rc<Self>, population: Population) -> WorkerTable<Self> {
        let id = TableId(self.rooms.next_stamp());
        WorkerTable::from_inner(Rc::new(WorkerTableInner {
            id,
            storage: TableStorage::Population(population),
            context: Rc::clone(self),
        }))
    }
}

impl<C: TableHandles> TableLookup for WorkerTableInner<C> {
    /// Borrows the declared `Shape` of this table backing.
    #[inline]
    fn shape(&self) -> &Shape {
        match &self.storage {
            TableStorage::Owned(owned) => &owned.shape,
            TableStorage::Filled(filled) => &filled.shape,
            TableStorage::Population(pop) => &pop.shape,
        }
    }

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
                let kind = shape_columns(&filled.shape)
                    .get(col_idx)
                    .map_or(CellKind::Number, |decl| decl.kind);
                self.context.columns().lent_cell(
                    &filled.cache,
                    column,
                    row,
                    col,
                    kind,
                    filled.word_map.get(),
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
                            only.columns
                                .get(col_idx)
                                .map_or(NULL_WORD, |stored| words_service::at(&stored.words, row))
                        } else {
                            NULL_WORD
                        }
                    }
                    pieces => WorkerColumn::from_cursor(ColumnCursor::Population {
                        pieces,
                        offsets: piece_offsets(pop),
                        column,
                    })
                    .at(row),
                }
            }
        }
    }

    /// Opens a `WorkerColumn` cursor for `column` on this table backing.
    fn column_at(&self, column: ColumnNumber) -> WorkerColumn<'_> {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        match &self.storage {
            TableStorage::Owned(owned) => owned
                .columns
                .get(col_idx)
                .map_or(WorkerColumn::from_cursor(ColumnCursor::Empty), |col| {
                    WorkerColumn::from_cursor(ColumnCursor::Owned(col.as_slice()))
                }),
            TableStorage::Filled(filled) => {
                let Some(col) = filled.columns.get(col_idx) else {
                    return WorkerColumn::from_cursor(ColumnCursor::Empty);
                };
                let kind = shape_columns(&filled.shape)
                    .get(col_idx)
                    .map_or(CellKind::Number, |decl| decl.kind);
                self.context.columns().lent_column(
                    &filled.cache,
                    column,
                    col,
                    kind,
                    filled.word_map.get(),
                )
            }
            TableStorage::Population(pop) => {
                if let Some(full) = pop.materialized.get() {
                    return full
                        .columns
                        .get(col_idx)
                        .map_or(WorkerColumn::from_cursor(ColumnCursor::Empty), |col| {
                            WorkerColumn::from_cursor(ColumnCursor::Owned(col.as_slice()))
                        });
                }
                if col_idx >= shape_columns(&pop.shape).len() {
                    return WorkerColumn::from_cursor(ColumnCursor::Empty);
                }
                match pop.pieces.as_slice() {
                    [] => WorkerColumn::from_cursor(ColumnCursor::Empty),
                    [only] => only.columns.get(col_idx).map_or(
                        WorkerColumn::from_cursor(ColumnCursor::Empty),
                        |stored| {
                            WorkerColumn::from_cursor(ColumnCursor::Packed(
                                &stored.words,
                                only.rows,
                            ))
                        },
                    ),
                    pieces => WorkerColumn::from_cursor(ColumnCursor::Population {
                        pieces,
                        offsets: piece_offsets(pop),
                        column,
                    }),
                }
            }
        }
    }

    fn rows_of(&self, column: ColumnNumber, key: CellWord) -> MatchedRows<'_> {
        match &self.storage {
            TableStorage::Owned(owned) => self.owned_rows_of(owned, column, key),
            TableStorage::Filled(filled) => self.filled_rows_of(filled, column, key),
            TableStorage::Population(pop) => self.materialized_rows_of(pop, column, key),
        }
    }
}

impl<C: TableHandles> WorkerTableInner<C> {
    /// Looks up `key` in an owned table's lazily-built column index.
    fn owned_rows_of<'a>(
        &'a self,
        owned: &'a OwnedInner,
        column: ColumnNumber,
        key: CellWord,
    ) -> MatchedRows<'a> {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        let Some(col) = owned.columns.get(col_idx) else {
            return MatchedRows(&[]);
        };
        let rows = usize::from(owned.rows);
        let Some(index) = self
            .context
            .indexes()
            .get_or_build(&owned.indexes, column, || {
                col.iter()
                    .take(rows)
                    .map(|&word| IndexKey::from(u64::from(word)))
            })
        else {
            return MatchedRows(&[]);
        };
        index.rows_for(key)
    }

    /// Looks up `key` in a filled table's lazily-built column index (one-pass exact-size key iterator).
    fn filled_rows_of<'a>(
        &'a self,
        filled: &'a FilledInner,
        column: ColumnNumber,
        key: CellWord,
    ) -> MatchedRows<'a> {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        let Some(col) = filled.columns.get(col_idx) else {
            return MatchedRows(&[]);
        };
        let kind = shape_columns(&filled.shape)
            .get(col_idx)
            .map_or(CellKind::Number, |decl| decl.kind);
        let rows = usize::from(filled.rows);
        let indexes = &self.context.indexes();
        let index = if let Some(cached) = filled.cache.cells.get(col_idx).and_then(OnceCell::get) {
            indexes.get_or_build(&filled.indexes, column, || {
                cached
                    .iter()
                    .take(rows)
                    .map(|&word| IndexKey::from(u64::from(word)))
            })
        } else {
            match kind {
                CellKind::Node => indexes.get_or_build(&filled.indexes, column, || {
                    col.iter()
                        .take(rows)
                        .map(|&word| IndexKey::from(u64::from(word.local_node())))
                }),
                CellKind::Symbol => match filled.word_map.get() {
                    Some(map) => indexes.get_or_build(&filled.indexes, column, || {
                        col.iter()
                            .take(rows)
                            .map(|&word| IndexKey::from(u64::from(run_word(map, word))))
                    }),
                    None => indexes.get_or_build(&filled.indexes, column, || {
                        col.iter()
                            .take(rows)
                            .map(|&word| IndexKey::from(u64::from(word)))
                    }),
                },
                CellKind::File | CellKind::Span | CellKind::Number | CellKind::Flag => indexes
                    .get_or_build(&filled.indexes, column, || {
                        col.iter()
                            .take(rows)
                            .map(|&word| IndexKey::from(u64::from(word)))
                    }),
            }
        };
        index.map_or(MatchedRows(&[]), |built| built.rows_for(key))
    }

    /// Materializes `pop` once and looks up `key` in its lazily-built whole-table index.
    fn materialized_rows_of<'a>(
        &'a self,
        pop: &'a Population,
        column: ColumnNumber,
        key: CellWord,
    ) -> MatchedRows<'a> {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        let full = self.context.population().materialize(pop);
        let Some(col) = full.columns.get(col_idx) else {
            return MatchedRows(&[]);
        };
        let row_len = usize::from(full.rows);
        self.context
            .indexes()
            .get_or_build(&full.indexes, column, || {
                col.iter()
                    .take(row_len)
                    .map(|&word| IndexKey::from(u64::from(word)))
            })
            .map_or(MatchedRows(&[]), |index| index.rows_for(key))
    }
}
