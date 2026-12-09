//! `TableService` constructors, indexed row lookups, and metadata accessors for `WorkerTable`.

use super::types::{
    FilledInner, OwnedInner, TableId, TableStorage, WorkerTable, WorkerTableInner,
    WorkerTableStorage,
};
use crate::column_pool::interface::ColumnPool;
use crate::tables::concepts::kept_indexes::service::rows_for;
use crate::tables::concepts::population::service::PopulationService;
use crate::tables::concepts::population::types::Population;
use crate::tables::concepts::worker_column::service::{self as column_service, ColumnService};
use crate::tables::concepts::worker_column::types::{ColumnCursor, WorkerColumn};
use crate::tables::concepts::worker_room::service::RoomService;
use crate::tables::constants::NULL_WORD;
use instrumentation::Instruments;
use ryo_table::table::service::{columns as shape_columns, run_word};
use ryo_table::{
    CellKind, CellWord, ColumnNumber, Count, IndexKey, MatchedRows, RowCount, RowNumber, Shape,
};
use std::cell::OnceCell;
use std::rc::Rc;

impl<P: ColumnPool, I> WorkerTable<P, I> {
    /// Wraps a shared `WorkerTableInner` in a `WorkerTable`.
    #[must_use = "discarding the table handle drops its backing storage"]
    pub(crate) fn from_inner(inner: Rc<WorkerTableInner<P, I>>) -> Self {
        Self::from(WorkerTableStorage { inner: Some(inner) })
    }

    /// Borrows the inner table storage if still attached.
    #[must_use = "discarding the inner reference drops the table view"]
    pub(crate) fn inner(&self) -> Option<&WorkerTableInner<P, I>> {
        self.as_ref().inner.as_deref()
    }

    /// Borrows the shared `Rc` inner handle in tests asserting zero-copy sharing.
    #[cfg(test)]
    #[must_use = "discarding the Rc reference drops the sharing assertion"]
    pub(crate) fn inner_rc(&self) -> Option<&Rc<WorkerTableInner<P, I>>> {
        self.as_ref().inner.as_ref()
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

/// Constructs `WorkerTable` handles wired with their worker's pool and read services.
#[derive(Debug)]
pub(crate) struct TableService<P, I> {
    /// Column pool receiving owned columns on final drop.
    pool: P,
    /// Lent-column translation service attached to created tables.
    columns: ColumnService<I>,
    /// Population, piece-room, and lazy-index service attached to created tables.
    population: PopulationService<I>,
}

impl<P, I> TableService<P, I> {
    /// Constructs a table service from its pool, column, and population services.
    #[must_use = "discarding the table service drops its pool and read handles"]
    pub(crate) const fn new(
        pool: P,
        columns: ColumnService<I>,
        population: PopulationService<I>,
    ) -> Self {
        Self {
            pool,
            columns,
            population,
        }
    }

    /// Borrows the worker-room service for standard measurement helpers.
    pub(crate) const fn rooms(&self) -> &RoomService<I> {
        self.population.rooms()
    }
}

impl<P: ColumnPool, I: Instruments> TableService<P, I> {
    /// Wraps computed or retained columns in a `WorkerTable`.
    #[must_use = "discarding the table handle drops its pooled columns"]
    pub(crate) fn wrap_owned(
        &self,
        shape: Shape,
        rows: RowCount,
        columns: Vec<Vec<CellWord>>,
    ) -> WorkerTable<P, I> {
        let width = Count::from(shape_columns(&shape).len());
        let indexes = self.population.indexes().new_kept(width);
        let id = TableId(self.population.rooms().next_stamp());
        WorkerTable::from_inner(Rc::new(WorkerTableInner {
            id,
            storage: TableStorage::Owned(OwnedInner {
                shape,
                rows,
                columns,
                indexes,
            }),
            pool: self.pool.clone(),
            columns: self.columns.clone(),
            population: self.population.clone(),
        }))
    }

    /// Wraps a shared `FilledInner` in a `WorkerTable`.
    #[must_use = "discarding the table handle drops the filled table view"]
    pub(crate) fn wrap_filled(&self, filled: Rc<FilledInner>) -> WorkerTable<P, I> {
        let id = TableId(self.population.rooms().next_stamp());
        WorkerTable::from_inner(Rc::new(WorkerTableInner {
            id,
            storage: TableStorage::Filled(filled),
            pool: self.pool.clone(),
            columns: self.columns.clone(),
            population: self.population.clone(),
        }))
    }

    /// Wraps a `Population` in a `WorkerTable`.
    #[must_use = "discarding the table handle drops the assembled population"]
    pub(crate) fn wrap_population(&self, population: Population) -> WorkerTable<P, I> {
        let id = TableId(self.population.rooms().next_stamp());
        WorkerTable::from_inner(Rc::new(WorkerTableInner {
            id,
            storage: TableStorage::Population(population),
            pool: self.pool.clone(),
            columns: self.columns.clone(),
            population: self.population.clone(),
        }))
    }
}

impl<P: ColumnPool, I: Instruments> Clone for TableService<P, I> {
    fn clone(&self) -> Self {
        Self {
            pool: self.pool.clone(),
            columns: self.columns.clone(),
            population: self.population.clone(),
        }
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
                self.columns
                    .lent_cell(&filled.cache, column, row, col, kind, filled.word_map.get())
            }
            TableStorage::Population(pop) => {
                let full = self.population.materialize(pop);
                full.columns
                    .get(col_idx)
                    .and_then(|col| col.get(row_idx))
                    .copied()
                    .unwrap_or(NULL_WORD)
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
                self.columns
                    .lent_column(&filled.cache, column, col, kind, filled.word_map.get())
            }
            TableStorage::Population(pop) => {
                let full = self.population.materialize(pop);
                full.columns
                    .get(col_idx)
                    .map_or(column_service::wrap(ColumnCursor::Empty), |col| {
                        column_service::wrap(ColumnCursor::Owned(col.as_slice()))
                    })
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
            .population
            .indexes()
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
        let indexes = self.population.indexes();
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
        let full = self.population.materialize(pop);
        let Some(col) = full.columns.get(col_idx) else {
            return MatchedRows(&[]);
        };
        let row_len = usize::from(full.rows);
        self.population
            .indexes()
            .get_or_build(&full.indexes, column, || {
                col.iter()
                    .take(row_len)
                    .map(|&word| IndexKey::from(u64::from(word)))
            })
            .map_or(MatchedRows(&[]), |index| rows_for(index, key))
    }
}
