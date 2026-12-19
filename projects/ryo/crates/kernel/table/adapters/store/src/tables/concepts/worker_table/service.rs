//! `TableService` constructors, indexed row lookups, and metadata accessors for `WorkerTable`.
use super::interface::WorkerTableServicePort;
use super::types::{
    FilledInner, OwnedInner, TableContext, TableId, TableLease, TableStorage, TableView,
    WorkerTable, WorkerTableInner,
};
use crate::tables::concepts::kept_indexes::interface::KeptIndexesServicePort;
use crate::tables::concepts::packed_population::interface::PackedPopulationServicePort;
use crate::tables::concepts::packed_population::types::Population;
use crate::tables::concepts::worker_column::interface::WorkerColumnServicePort;
use crate::tables::concepts::worker_room::interface::WorkerRoomServicePort;
use crate::tables::types::StorePoint;
use instrumentation::Instruments;
use ryo_table::column_pool::interface::ColumnPoolServicePort;
use ryo_table::column_pool::types::PoolColumns;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellWord, Count, RowCount};
use std::ops::Deref;
use std::rc::Rc;

/// Manage table lifetimes and their worker-local resources.
pub(super) struct WorkerTableService<P, I, R, X, L, A>
where
    P: ColumnPoolServicePort,
    I: Instruments,
    R: WorkerRoomServicePort<Start = I::Start>,
    X: KeptIndexesServicePort,
    L: WorkerColumnServicePort,
    A: PackedPopulationServicePort,
{
    /// Shared worker context retained by every live table lease on this worker.
    context: Rc<TableContext<P, R, X, L, A>>,
    /// Injected instruments.
    instruments: I,
}
impl<P, I, R, X, L, A> WorkerTableService<P, I, R, X, L, A>
where
    P: ColumnPoolServicePort,
    I: Instruments,
    R: WorkerRoomServicePort<Start = I::Start>,
    X: KeptIndexesServicePort,
    L: WorkerColumnServicePort,
    A: PackedPopulationServicePort,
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
        let max_fill_spare_cap = rooms.budgets().fill_spare_cap;
        Self {
            context: Rc::new(TableContext {
                pool,
                rooms,
                indexes,
                columns,
                population,
                max_fill_spare_cap,
            }),
            instruments,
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
    A: PackedPopulationServicePort,
{
    type Table = TableLease<P, R, X, L, A>;
    type Pool = P;
    type Kit = I;
    type Rooms = R;
    type Indexes = X;
    type Columns = L;
    type Population = A;

    /// Acquires up to `width` reusable columns from this worker's bounded `ColumnPoolServicePort` for a fill.
    fn take_fill_columns(&self, width: Count) -> Vec<Vec<CellWord>> {
        let mut columns = self.context.pool.list(width);
        if usize::from(width) > 0 {
            self.context
                .pool
                .take(RowCount::from(0), width, &mut columns);
        }
        columns.0
    }

    /// Returns released fill columns through this worker's bounded `ColumnPoolServicePort`, dropping
    /// zero-capacity and giant outlier columns (`capacity > max_fill_spare_cap`) directly.
    fn return_fill_columns(&self, columns: Vec<Vec<CellWord>>) {
        if let Some(reusable) = filter_fill_columns(columns, self.context.max_fill_spare_cap) {
            self.context.pool.give(reusable);
        }
    }
    /// Wraps computed columns in a `WorkerTable`.
    fn wrap_owned(&self, shape: Shape, rows: RowCount, columns: Vec<Vec<CellWord>>) -> Self::Table {
        self.wrap_owned_with_retained(shape, rows, columns, Count::from(0))
    }

    /// Wraps computed or retained columns in a `WorkerTable`, carrying `retained_cells` for pool release.
    fn wrap_owned_with_retained(
        &self,
        shape: Shape,
        rows: RowCount,
        columns: Vec<Vec<CellWord>>,
        retained_cells: Count,
    ) -> Self::Table {
        self.instruments.measure(StorePoint::TableOwned.into(), || {
            let width = Count::from(shape.as_ref().len());
            let indexes = self.context.indexes.new_kept(width);
            let id = TableId(self.context.rooms.next_stamp());
            Self::Table::from_inner(Rc::new(WorkerTableInner {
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
        })
    }

    /// Wraps a shared `FilledInner` in a `WorkerTable`.
    fn wrap_filled(&self, filled: Rc<FilledInner>) -> Self::Table {
        let id = TableId(self.context.rooms.next_stamp());
        Self::Table::from_inner(Rc::new(WorkerTableInner {
            id,
            storage: TableStorage::Filled(filled),
            context: Rc::clone(&self.context),
        }))
    }

    /// Wraps a `Population` in a `WorkerTable`.
    fn wrap_population(&self, population: Population) -> Self::Table {
        let id = TableId(self.context.rooms.next_stamp());
        Self::Table::from_inner(Rc::new(WorkerTableInner {
            id,
            storage: TableStorage::Population(population),
            context: Rc::clone(&self.context),
        }))
    }
    fn pool(&self) -> &Self::Pool {
        &self.context.pool
    }
    fn instruments(&self) -> &Self::Kit {
        &self.instruments
    }
    fn rooms(&self) -> &Self::Rooms {
        &self.context.rooms
    }
    fn indexes(&self) -> &Self::Indexes {
        &self.context.indexes
    }
    fn columns(&self) -> &Self::Columns {
        &self.context.columns
    }
    fn population(&self) -> &Self::Population {
        &self.context.population
    }
}

/// Drops zero-capacity and giant outlier columns (`capacity > max_cap`) before returning to the pool.
fn filter_fill_columns(mut columns: Vec<Vec<CellWord>>, max_cap: Count) -> Option<PoolColumns> {
    let ceiling = usize::from(max_cap);
    columns.retain(|column| {
        let cap = column.capacity();
        cap > 0 && cap <= ceiling
    });
    if columns.is_empty() {
        None
    } else {
        Some(PoolColumns(columns))
    }
}

/// Shared reference to an active worker-local table payload.
type SharedTableInner<P, R, X, L, A> = Rc<WorkerTableInner<P, R, X, L, A>>;

impl<P, R, X, L, A> Deref for TableLease<P, R, X, L, A>
where
    P: ColumnPoolServicePort,
    X: KeptIndexesServicePort,
    L: WorkerColumnServicePort,
{
    type Target = WorkerTable<P, R, X, L, A>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<P, R, X, L, A> TableLease<P, R, X, L, A>
where
    P: ColumnPoolServicePort,
    X: KeptIndexesServicePort,
    L: WorkerColumnServicePort,
{
    /// Wraps a shared `WorkerTableInner` in a `TableLease`.
    #[must_use = "discarding the table handle drops its backing storage"]
    fn from_inner(inner: SharedTableInner<P, R, X, L, A>) -> Self {
        Self(WorkerTable { inner: Some(inner) })
    }
}
impl<'a, P, R, X, L, A> From<&'a WorkerTable<P, R, X, L, A>> for TableView<'a, P, R, X, L, A> {
    fn from(table: &'a WorkerTable<P, R, X, L, A>) -> Self {
        table
            .inner
            .as_deref()
            .map_or(Self::Released, Self::Attached)
    }
}
#[cfg(test)]
impl<P, R, X, L, A> WorkerTable<P, R, X, L, A> {
    /// Borrows the shared `Rc` inner handle in tests asserting zero-copy sharing.
    #[must_use = "discarding the Rc reference drops the sharing assertion"]
    pub(crate) fn inner_rc(&self) -> Option<&SharedTableInner<P, R, X, L, A>> {
        self.inner.as_ref()
    }

    /// Returns a reference to the `Shape` of this `WorkerTable`.
    #[must_use = "discarding the shape ignores table metadata"]
    pub(crate) fn shape(&self) -> Option<&Shape> {
        Some(self.inner.as_deref()?.as_ref())
    }
}

impl<P, R, X, L, A> From<&WorkerTable<P, R, X, L, A>> for RowCount {
    fn from(table: &WorkerTable<P, R, X, L, A>) -> Self {
        match table.inner.as_deref().map(|inner| &inner.storage) {
            None => Self::from(0),
            Some(TableStorage::Owned(owned)) => owned.rows,
            Some(TableStorage::Filled(filled)) => filled.rows,
            Some(TableStorage::Population(pop)) => pop.rows,
        }
    }
}

impl<P, R, X, L, A> AsRef<Shape> for WorkerTableInner<P, R, X, L, A> {
    fn as_ref(&self) -> &Shape {
        match &self.storage {
            TableStorage::Owned(owned) => &owned.shape,
            TableStorage::Filled(filled) => &filled.shape,
            TableStorage::Population(pop) => &pop.shape,
        }
    }
}

impl<P, R, X, L, A> Clone for TableLease<P, R, X, L, A>
where
    P: ColumnPoolServicePort,
    X: KeptIndexesServicePort,
    L: WorkerColumnServicePort,
{
    fn clone(&self) -> Self {
        Self(WorkerTable {
            inner: self.inner.as_ref().map(Rc::clone),
        })
    }
}

impl<P, R, X, L, A> Drop for TableLease<P, R, X, L, A>
where
    P: ColumnPoolServicePort,
    X: KeptIndexesServicePort,
    L: WorkerColumnServicePort,
{
    fn drop(&mut self) {
        let Some(rc) = self.0.inner.take() else {
            return;
        };
        if let Ok(inner) = Rc::try_unwrap(rc) {
            let WorkerTableInner {
                storage, context, ..
            } = inner;
            match storage {
                TableStorage::Owned(mut owned) => {
                    context.indexes.recycle(&mut owned.indexes);
                    let columns = core::mem::take(&mut owned.columns);
                    let retained = owned.retained_cells;
                    if usize::from(retained) > 0 {
                        context.pool.give_retained(retained, PoolColumns(columns));
                    } else if !columns.is_empty() || columns.capacity() > 0 {
                        context.pool.give(PoolColumns(columns));
                    } else {
                        // Empty unretained column vector needs no pool return.
                    }
                }
                TableStorage::Filled(filled_rc) => {
                    if let Ok(mut filled) = Rc::try_unwrap(filled_rc) {
                        context.indexes.recycle(&mut filled.indexes);
                        context.columns.release_cache(&filled.cache);
                        if let Some(reusable) = filter_fill_columns(
                            core::mem::take(&mut filled.columns),
                            context.max_fill_spare_cap,
                        ) {
                            context.pool.give(reusable);
                        }
                    }
                }
                TableStorage::Population(mut population) => {
                    if let Some(full) = population.materialized.get_mut() {
                        context.indexes.recycle(&mut full.indexes);
                    }
                }
            }
        }
    }
}
