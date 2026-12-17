//! `TableService` constructors, indexed row lookups, and metadata accessors for `WorkerTable`.
use super::interface::{WorkerTable, WorkerTableServicePort};
use super::types::{FilledInner, OwnedInner, TableId, TableStorage, TableView, WorkerTableInner};
use crate::tables::concepts::kept_indexes::interface::KeptIndexesServicePort;
use crate::tables::concepts::packed_population::interface::PackedPopulationServicePort;
use crate::tables::concepts::packed_population::types::Population;
use crate::tables::concepts::worker_column::interface::WorkerColumnServicePort;
use crate::tables::concepts::worker_room::interface::WorkerRoomServicePort;
use crate::tables::constants::MAX_SPARE_COLUMN_CAP;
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
    A: PackedPopulationServicePort,
{
    type Table = TableLease<Self>;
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
    ) -> Self::Table {
        self.wrap_owned_with_retained(shape, rows, columns, Count::from(0))
    }

    /// Wraps computed or retained columns in a `WorkerTable`, carrying `retained_cells` for pool release.
    fn wrap_owned_with_retained(
        self: &Rc<Self>,
        shape: Shape,
        rows: RowCount,
        columns: Vec<Vec<CellWord>>,
        retained_cells: Count,
    ) -> Self::Table {
        self.instruments.measure(StorePoint::TableOwned.into(), || {
            let width = Count::from(shape.as_ref().len());
            let indexes = self.indexes.new_kept(width);
            let id = TableId(self.rooms.next_stamp());
            TableLease::from_inner(Rc::new(WorkerTableInner {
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
    fn wrap_filled(self: &Rc<Self>, filled: Rc<FilledInner>) -> Self::Table {
        let id = TableId(self.rooms.next_stamp());
        TableLease::from_inner(Rc::new(WorkerTableInner {
            id,
            storage: TableStorage::Filled(filled),
            context: Rc::clone(self),
        }))
    }

    /// Wraps a `Population` in a `WorkerTable`.
    fn wrap_population(self: &Rc<Self>, population: Population) -> Self::Table {
        let id = TableId(self.rooms.next_stamp());
        TableLease::from_inner(Rc::new(WorkerTableInner {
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
/// Returns the backing storage to its originating worker on final release.
#[derive(Debug)]
pub(super) struct TableLease<C: WorkerTableServicePort>(WorkerTable<C>);

impl<C: WorkerTableServicePort> Deref for TableLease<C> {
    type Target = WorkerTable<C>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<C: WorkerTableServicePort> TableLease<C> {
    /// Wraps a shared `WorkerTableInner` in a `WorkerTable`.
    #[must_use = "discarding the table handle drops its backing storage"]
    fn from_inner(inner: Rc<WorkerTableInner<C>>) -> Self {
        Self(WorkerTable { inner: Some(inner) })
    }
}
impl<'a, C: WorkerTableServicePort> From<&'a WorkerTable<C>> for TableView<'a, C> {
    fn from(table: &'a WorkerTable<C>) -> Self {
        table
            .inner
            .as_deref()
            .map_or(Self::Released, Self::Attached)
    }
}
#[cfg(test)]
impl<C: WorkerTableServicePort> WorkerTable<C> {
    /// Borrows the shared `Rc` inner handle in tests asserting zero-copy sharing.
    #[must_use = "discarding the Rc reference drops the sharing assertion"]
    pub(crate) fn inner_rc(&self) -> Option<&Rc<WorkerTableInner<C>>> {
        self.inner.as_ref()
    }

    /// Returns a reference to the `Shape` of this `WorkerTable`.
    #[must_use = "discarding the shape ignores table metadata"]
    pub(crate) fn shape(&self) -> Option<&Shape> {
        Some(self.inner.as_deref()?.as_ref())
    }
}

impl<C: WorkerTableServicePort> From<&WorkerTable<C>> for RowCount {
    fn from(table: &WorkerTable<C>) -> Self {
        match table.inner.as_deref().map(|inner| &inner.storage) {
            None => Self::from(0),
            Some(TableStorage::Owned(owned)) => owned.rows,
            Some(TableStorage::Filled(filled)) => filled.rows,
            Some(TableStorage::Population(pop)) => pop.rows,
        }
    }
}

impl<C: WorkerTableServicePort> AsRef<Shape> for WorkerTableInner<C> {
    fn as_ref(&self) -> &Shape {
        match &self.storage {
            TableStorage::Owned(owned) => &owned.shape,
            TableStorage::Filled(filled) => &filled.shape,
            TableStorage::Population(pop) => &pop.shape,
        }
    }
}

impl<C: WorkerTableServicePort> Clone for TableLease<C> {
    fn clone(&self) -> Self {
        Self(WorkerTable {
            inner: self.inner.as_ref().map(Rc::clone),
        })
    }
}

impl<C: WorkerTableServicePort> Drop for TableLease<C> {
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
                    context.indexes().recycle(&mut owned.indexes);
                    let columns = core::mem::take(&mut owned.columns);
                    let retained = owned.retained_cells;
                    if usize::from(retained) > 0 {
                        context.pool().give_retained(retained, PoolColumns(columns));
                    } else if !columns.is_empty() || columns.capacity() > 0 {
                        context.pool().give(PoolColumns(columns));
                    } else {
                        // Empty unretained column vector needs no pool return.
                    }
                }
                TableStorage::Filled(filled_rc) => {
                    if let Ok(mut filled) = Rc::try_unwrap(filled_rc) {
                        context.indexes().recycle(&mut filled.indexes);
                        let columns = core::mem::take(&mut filled.columns);
                        if !columns.is_empty() {
                            context.return_fill_columns(columns);
                        }
                    }
                }
                TableStorage::Population(mut population) => {
                    if let Some(full) = population.materialized.get_mut() {
                        context.indexes().recycle(&mut full.indexes);
                    }
                }
            }
        }
    }
}
