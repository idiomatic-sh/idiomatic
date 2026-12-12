//! `TableService` constructors, indexed row lookups, and metadata accessors for `WorkerTable`.

use super::types::{
    FilledInner, OwnedInner, TableId, TableStorage, WorkerContext, WorkerTable, WorkerTableInner,
};
use crate::column_pool::interface::ColumnPool;
use crate::column_pool::types::PoolColumns;
use crate::tables::concepts::kept_indexes::service::{IndexService, rows_for};
use crate::tables::concepts::packed_words::service as words_service;
use crate::tables::concepts::population::service::{PopulationService, piece_offsets};
use crate::tables::concepts::population::types::Population;
use crate::tables::concepts::worker_column::service::{self as column_service, ColumnService};
use crate::tables::concepts::worker_column::types::{ColumnCursor, WorkerColumn};
use crate::tables::concepts::worker_room::service::RoomService;
use crate::tables::concepts::worker_room::types::WorkerRoom;
use crate::tables::constants::{MAX_SPARE_COLUMN_CAP, NULL_WORD};
use instrumentation::Instruments;
use ryo_table::table::service::{columns as shape_columns, run_word};
use ryo_table::{
    CellKind, CellWord, ColumnNumber, Count, IndexKey, MatchedRows, RowCount, RowNumber, Shape,
};
use std::cell::OnceCell;
use std::rc::Rc;

impl<P, I> WorkerContext<P, I> {
    /// Constructs a shared worker context building each leaf and population service once.
    #[must_use = "discarding the worker context drops its constructed worker services"]
    pub(crate) fn new(pool: P, instruments: I, room: Rc<WorkerRoom>) -> Self
    where
        I: Instruments,
    {
        let rooms = Rc::new(RoomService::new(Rc::clone(&room), instruments.clone()));
        let indexes = Rc::new(IndexService::new(room, instruments.clone()));
        let columns = ColumnService::new(instruments.clone());
        let population = Rc::new(PopulationService::new(
            Rc::clone(&rooms),
            Rc::clone(&indexes),
        ));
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

impl<P: ColumnPool, I> WorkerContext<P, I> {
    /// Acquires up to `width` reusable columns from this worker's bounded `ColumnPool` for a fill.
    #[must_use = "discarding taken fill columns drops their retained capacity"]
    pub(crate) fn take_fill_columns(&self, width: Count) -> Vec<Vec<CellWord>> {
        let mut columns = self.pool.list(width);
        if usize::from(width) > 0 {
            self.pool.take(RowCount::from(0), width, &mut columns);
        }
        columns.into_vec()
    }

    /// Returns released fill columns through this worker's bounded `ColumnPool`, dropping
    /// zero-capacity and giant outlier columns (`capacity > MAX_SPARE_COLUMN_CAP`) directly.
    pub(crate) fn return_fill_columns(&self, mut columns: Vec<Vec<CellWord>>) {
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

impl<P: ColumnPool, I> WorkerTable<P, I> {
    /// Wraps a shared `WorkerTableInner` in a `WorkerTable`.
    #[must_use = "discarding the table handle drops its backing storage"]
    pub(crate) fn from_inner(inner: Rc<WorkerTableInner<P, I>>) -> Self {
        Self { inner: Some(inner) }
    }

    /// Borrows the inner table storage if still attached.
    #[must_use = "discarding the inner reference drops the table view"]
    pub(crate) fn inner(&self) -> Option<&WorkerTableInner<P, I>> {
        self.inner.as_deref()
    }

    /// Borrows the shared `Rc` inner handle in tests asserting zero-copy sharing.
    #[cfg(test)]
    #[must_use = "discarding the Rc reference drops the sharing assertion"]
    pub(crate) fn inner_rc(&self) -> Option<&Rc<WorkerTableInner<P, I>>> {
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
#[derive(Debug)]
pub(crate) struct TableService<P, I> {
    /// Shared worker context providing pool, room, index, column, and population services.
    context: Rc<WorkerContext<P, I>>,
}

impl<P, I> TableService<P, I> {
    /// Constructs a table service over a shared worker context.
    #[must_use = "discarding the table service drops its worker context handle"]
    pub(crate) const fn new(context: Rc<WorkerContext<P, I>>) -> Self {
        Self { context }
    }
}

impl<P: ColumnPool, I: Instruments> TableService<P, I> {
    /// Wraps computed columns in a `WorkerTable`.
    #[must_use = "discarding the table handle drops its pooled columns"]
    pub(crate) fn wrap_owned(
        &self,
        shape: Shape,
        rows: RowCount,
        columns: Vec<Vec<CellWord>>,
    ) -> WorkerTable<P, I> {
        self.wrap_owned_with_retained(shape, rows, columns, Count::from(0))
    }

    /// Wraps computed or retained columns in a `WorkerTable`, carrying `retained_cells` for pool release.
    #[must_use = "discarding the table handle drops its owned columns"]
    pub(crate) fn wrap_owned_with_retained(
        &self,
        shape: Shape,
        rows: RowCount,
        columns: Vec<Vec<CellWord>>,
        retained_cells: Count,
    ) -> WorkerTable<P, I> {
        self.context.instruments.measure(
            crate::tables::types::StorePoint::TableOwned.into(),
            || {
                let width = Count::from(shape_columns(&shape).len());
                let indexes = self.context.indexes.new_kept(width);
                let id = TableId(self.context.rooms.next_stamp());
                WorkerTable::from_inner(Rc::new(WorkerTableInner {
                    id,
                    storage: TableStorage::Owned(OwnedInner {
                        shape,
                        rows,
                        columns,
                        indexes,
                        retained_cells,
                    }),
                    context: Rc::clone(&self.context),
                }))
            },
        )
    }

    /// Wraps a shared `FilledInner` in a `WorkerTable`.
    #[must_use = "discarding the table handle drops the filled table view"]
    pub(crate) fn wrap_filled(&self, filled: Rc<FilledInner>) -> WorkerTable<P, I> {
        let id = TableId(self.context.rooms.next_stamp());
        WorkerTable::from_inner(Rc::new(WorkerTableInner {
            id,
            storage: TableStorage::Filled(filled),
            context: Rc::clone(&self.context),
        }))
    }

    /// Wraps a `Population` in a `WorkerTable`.
    #[must_use = "discarding the table handle drops the assembled population"]
    pub(crate) fn wrap_population(&self, population: Population) -> WorkerTable<P, I> {
        let id = TableId(self.context.rooms.next_stamp());
        WorkerTable::from_inner(Rc::new(WorkerTableInner {
            id,
            storage: TableStorage::Population(population),
            context: Rc::clone(&self.context),
        }))
    }
}

impl<P: ColumnPool, I> WorkerTableInner<P, I> {
    /// Borrows the declared `Shape` of this table backing.
    #[inline]
    pub(crate) fn shape(&self) -> &Shape {
        match &self.storage {
            TableStorage::Owned(owned) => &owned.shape,
            TableStorage::Filled(filled) => &filled.shape,
            TableStorage::Population(pop) => &pop.shape,
        }
    }
}

impl<P: ColumnPool, I: Instruments> WorkerTableInner<P, I> {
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
                let kind = shape_columns(&filled.shape)
                    .get(col_idx)
                    .map_or(CellKind::Number, |decl| decl.kind);
                self.context.columns.lent_cell(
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
                let kind = shape_columns(&filled.shape)
                    .get(col_idx)
                    .map_or(CellKind::Number, |decl| decl.kind);
                self.context.columns.lent_column(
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
                if col_idx >= shape_columns(&pop.shape).len() {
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
            .indexes
            .get_or_build(&owned.indexes, column, || {
                col.iter()
                    .take(rows)
                    .map(|&word| IndexKey::from(u64::from(word)))
            })
        else {
            return MatchedRows(&[]);
        };
        rows_for(index, key)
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
        let kind = shape_columns(&filled.shape)
            .get(col_idx)
            .map_or(CellKind::Number, |decl| decl.kind);
        let rows = usize::from(filled.rows);
        let indexes = &self.context.indexes;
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
                    col.iter().take(rows).map(|&word| {
                        IndexKey::from(u64::from(column_service::translate_node(word)))
                    })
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
        index.map_or(MatchedRows(&[]), |built| rows_for(built, key))
    }

    /// Materializes `pop` once and looks up `key` in its lazily-built whole-table index.
    pub(crate) fn materialized_rows_of<'a>(
        &'a self,
        pop: &'a Population,
        column: ColumnNumber,
        key: CellWord,
    ) -> MatchedRows<'a> {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        let full = self.context.population.materialize(pop);
        let Some(col) = full.columns.get(col_idx) else {
            return MatchedRows(&[]);
        };
        let row_len = usize::from(full.rows);
        self.context
            .indexes
            .get_or_build(&full.indexes, column, || {
                col.iter()
                    .take(row_len)
                    .map(|&word| IndexKey::from(u64::from(word)))
            })
            .map_or(MatchedRows(&[]), |index| rows_for(index, key))
    }
}
