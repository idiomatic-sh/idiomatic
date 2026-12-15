//! `TableService` constructors, indexed row lookups, and metadata accessors for `WorkerTable`.

use super::types::{FilledInner, OwnedInner, TableId, TableStorage, WorkerTable, WorkerTableInner};
use crate::tables::concepts::kept_indexes::interface::KeptIndexesServicePort;
use crate::tables::concepts::population::interface::PopulationServicePort;
use crate::tables::concepts::worker_column::interface::WorkerColumnServicePort;
use crate::tables::concepts::worker_room::interface::WorkerRoomServicePort;
use ryo_table::column_pool::interface::ColumnPoolServicePort;
use ryo_table::column_pool::types::PoolColumns;

use crate::tables::concepts::packed_words as words_service;
use crate::tables::concepts::population::piece_offsets;
use crate::tables::concepts::population::types::Population;
use crate::tables::concepts::worker_column as column_service;
use crate::tables::concepts::worker_column::types::{ColumnCursor, WorkerColumn};

use crate::tables::constants::{MAX_SPARE_COLUMN_CAP, NULL_WORD};
use instrumentation::Instruments;

use ryo_table::row_lookup::types::IndexKey;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::ColumnNumber;
use ryo_table::table::types::Count;
use ryo_table::table::types::MatchedRows;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::RowNumber;
use std::cell::OnceCell;
use std::rc::Rc;

use super::interface::WorkerTableServicePort;

/// Manage table lifetimes and their worker-local resources.
pub(super) struct WorkerTableService<P, I, R, X, L, A>
where
    P: ColumnPoolServicePort,
    I: Instruments,
    R: WorkerRoomServicePort<Start = I::Start>,
    X: KeptIndexesServicePort,
    L: WorkerColumnServicePort,
    A: PopulationServicePort,
{
    /// Injected pool.
    pool: P,
    /// Injected instruments.
    instruments: I,
    /// Injected rooms.
    rooms: Rc<R>,
    /// Injected indexes.
    indexes: Rc<X>,
    /// Injected columns.
    columns: L,
    /// Injected population.
    population: A,
}
impl<P, I, R, X, L, A> WorkerTableService<P, I, R, X, L, A>
where
    P: ColumnPoolServicePort,
    I: Instruments,
    R: WorkerRoomServicePort<Start = I::Start>,
    X: KeptIndexesServicePort,
    L: WorkerColumnServicePort,
    A: PopulationServicePort,
{
    /// Retain this worker's configured inputs.
    pub(super) fn new(
        pool: P,
        instruments: I,
        rooms: Rc<R>,
        indexes: Rc<X>,
        columns: L,
        population: A,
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
impl<P, I, R, X, L, A> WorkerTableServicePort for WorkerTableService<P, I, R, X, L, A>
where
    P: ColumnPoolServicePort,
    I: Instruments,
    R: WorkerRoomServicePort<Start = I::Start>,
    X: KeptIndexesServicePort,
    L: WorkerColumnServicePort,
    A: PopulationServicePort,
{
    type Pool = P;
    type Kit = I;
    type Rooms = R;
    type Indexes = X;
    type Columns = L;
    type Population = A;

    /// Acquires up to `width` reusable columns from this worker's bounded `ColumnPoolServicePort` for a fill.
    fn take_fill_columns(&self, width: Count) -> Vec<Vec<CellWord>> {
        let mut columns = self.pool.list(width);
        if usize::from(width) > 0 {
            self.pool.take(RowCount::from(0), width, &mut columns);
        }
        columns.0
    }

    /// Returns released fill columns through this worker's bounded `ColumnPoolServicePort`, dropping
    /// zero-capacity and giant outlier columns (`capacity > MAX_SPARE_COLUMN_CAP`) directly.
    fn return_fill_columns(&self, mut columns: Vec<Vec<CellWord>>) {
        columns.retain(|column| {
            let cap = column.capacity();
            cap > 0 && cap <= MAX_SPARE_COLUMN_CAP
        });
        if columns.is_empty() {
            return;
        }
        self.pool.give(PoolColumns(columns));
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
                let width = Count::from(shape.as_ref().len());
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
    fn pool(&self) -> &Self::Pool {
        &self.pool
    }
    fn instruments(&self) -> &Self::Kit {
        &self.instruments
    }
    fn rooms(&self) -> &Self::Rooms {
        &self.rooms
    }
    fn indexes(&self) -> &Self::Indexes {
        &self.indexes
    }
    fn columns(&self) -> &Self::Columns {
        &self.columns
    }
    fn population(&self) -> &Self::Population {
        &self.population
    }
}
impl<C: WorkerTableServicePort> WorkerTable<C> {
    /// Wraps a shared `WorkerTableInner` in a `WorkerTable`.
    #[must_use = "discarding the table handle drops its backing storage"]
    pub(crate) fn from_inner(inner: Rc<WorkerTableInner<C>>) -> Self {
        Self { inner: Some(inner) }
    }

    /// Borrows the inner table storage if still attached.
    #[must_use = "discarding the inner reference drops the table view"]
    pub(crate) fn inner(&self) -> Option<&WorkerTableInner<C>> {
        self.inner.as_deref()
    }

    /// Borrows the shared `Rc` inner handle in tests asserting zero-copy sharing.
    #[cfg(test)]
    #[must_use = "discarding the Rc reference drops the sharing assertion"]
    pub(crate) fn inner_rc(&self) -> Option<&Rc<WorkerTableInner<C>>> {
        self.inner.as_ref()
    }

    /// Returns the row count of this `WorkerTable`.
    #[must_use = "discarding the row count ignores table length"]
    pub(crate) fn row_count(&self) -> RowCount {
        let Some(inner) = self.inner() else {
            return RowCount::from(0);
        };
        match &inner.storage {
            TableStorage::Owned(owned) => owned.rows,
            TableStorage::Filled(filled) => filled.rows,
            TableStorage::Population(pop) => pop.rows,
        }
    }

    /// Returns a reference to the `Shape` of this `WorkerTable`.
    #[cfg(test)]
    #[must_use = "discarding the shape ignores table metadata"]
    pub(crate) fn shape(&self) -> Option<&Shape> {
        Some(self.inner()?.shape())
    }
}

/// Constructs `WorkerTable` handles wired with their worker's shared `WorkerContext`.
impl<C: WorkerTableServicePort> WorkerTableInner<C> {
    /// Borrows the declared `Shape` of this table backing.
    #[inline]
    pub(crate) fn shape(&self) -> &Shape {
        match &self.storage {
            TableStorage::Owned(owned) => &owned.shape,
            TableStorage::Filled(filled) => &filled.shape,
            TableStorage::Population(pop) => &pop.shape,
        }
    }

    /// Reads one cell from this table backing.
    #[inline]
    pub(crate) fn cell_at(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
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
                    pieces => {
                        column_service::population_at(pieces, piece_offsets(pop), column, row)
                    }
                }
            }
        }
    }

    /// Opens a `WorkerColumn` cursor for `column` on this table backing.
    pub(crate) fn column_at(&self, column: ColumnNumber) -> WorkerColumn<'_> {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        match &self.storage {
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
                let kind = filled
                    .shape
                    .as_ref()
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
                        .map_or(column_service::wrap(ColumnCursor::Empty), |col| {
                            column_service::wrap(ColumnCursor::Owned(col.as_slice()))
                        });
                }
                if col_idx >= pop.shape.as_ref().len() {
                    return column_service::wrap(ColumnCursor::Empty);
                }
                match pop.pieces.as_slice() {
                    [] => column_service::wrap(ColumnCursor::Empty),
                    [only] => only.columns.get(col_idx).map_or(
                        column_service::wrap(ColumnCursor::Empty),
                        |stored| {
                            column_service::wrap(ColumnCursor::Packed(&stored.words, only.rows))
                        },
                    ),
                    pieces => column_service::wrap(ColumnCursor::Population {
                        pieces,
                        offsets: piece_offsets(pop),
                        column,
                    }),
                }
            }
        }
    }

    /// Looks up `key` in an owned table's lazily-built column index.
    pub(crate) fn owned_rows_of<'a>(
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
            .get_or_build(&owned.indexes, column, {
                col.iter()
                    .take(rows)
                    .map(|&word| IndexKey::from(u64::from(word)))
            })
        else {
            return MatchedRows(&[]);
        };
        self.context.indexes().rows_for(index, key)
    }

    /// Looks up `key` in a filled table's lazily-built column index (one-pass exact-size key iterator).
    pub(crate) fn filled_rows_of<'a>(
        &'a self,
        filled: &'a FilledInner,
        column: ColumnNumber,
        key: CellWord,
    ) -> MatchedRows<'a> {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        let Some(col) = filled.columns.get(col_idx) else {
            return MatchedRows(&[]);
        };
        let kind = filled
            .shape
            .as_ref()
            .get(col_idx)
            .map_or(CellKind::Number, |decl| decl.kind);
        let rows = usize::from(filled.rows);
        let indexes = &self.context.indexes();
        let index = if let Some(cached) = filled.cache.cells.get(col_idx).and_then(OnceCell::get) {
            indexes.get_or_build(&filled.indexes, column, {
                cached
                    .iter()
                    .take(rows)
                    .map(|&word| IndexKey::from(u64::from(word)))
            })
        } else {
            match kind {
                CellKind::Node => indexes.get_or_build(&filled.indexes, column, {
                    col.iter().take(rows).map(|&word| {
                        IndexKey::from(u64::from(column_service::translate_node(word)))
                    })
                }),
                CellKind::Symbol => match filled.word_map.get() {
                    Some(map) => indexes.get_or_build(&filled.indexes, column, {
                        col.iter().take(rows).map(|&word| {
                            IndexKey::from(u64::from(CellWord::from(u64::from(u32::from(
                                map[word],
                            )))))
                        })
                    }),
                    None => indexes.get_or_build(&filled.indexes, column, {
                        col.iter()
                            .take(rows)
                            .map(|&word| IndexKey::from(u64::from(word)))
                    }),
                },
                CellKind::File | CellKind::Span | CellKind::Number | CellKind::Flag => indexes
                    .get_or_build(&filled.indexes, column, {
                        col.iter()
                            .take(rows)
                            .map(|&word| IndexKey::from(u64::from(word)))
                    }),
            }
        };
        index.map_or(MatchedRows(&[]), |built| {
            self.context.indexes().rows_for(built, key)
        })
    }

    /// Materializes `pop` once and looks up `key` in its lazily-built whole-table index.
    pub(crate) fn materialized_rows_of<'a>(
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
            .get_or_build(&full.indexes, column, {
                col.iter()
                    .take(row_len)
                    .map(|&word| IndexKey::from(u64::from(word)))
            })
            .map_or(MatchedRows(&[]), |index| {
                self.context.indexes().rows_for(index, key)
            })
    }
}
