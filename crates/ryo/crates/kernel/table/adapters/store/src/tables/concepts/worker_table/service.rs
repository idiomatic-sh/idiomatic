//! Constructors and metadata accessors for `WorkerTable`.

use super::types::{FilledInner, OwnedInner, TableStorage, WorkerTable, WorkerTableInner};
use crate::column_pool::interface::ColumnPool;
use crate::tables::concepts::kept_indexes::service::new_kept;
use crate::tables::concepts::population::types::Population;
use crate::tables::concepts::worker_room::types::WorkerRoom;
use ryo_table::{CellWord, Count, RowCount, Shape};
use std::rc::Rc;

/// Wraps computed or retained columns in a `WorkerTable`.
#[must_use = "discarding the table handle drops its pooled columns"]
pub(crate) fn from_owned<P, I>(
    shape: Shape,
    rows: RowCount,
    columns: Vec<Vec<CellWord>>,
    pool: P,
    instruments: I,
    room: Rc<WorkerRoom>,
) -> WorkerTable<P, I>
where
    P: ColumnPool,
{
    let width = Count::from(ryo_table::table::service::columns(&shape).len());
    let indexes = new_kept(width, Rc::clone(&room));
    WorkerTable::from_inner(Rc::new(WorkerTableInner {
        storage: TableStorage::Owned(OwnedInner {
            shape,
            rows,
            columns,
            indexes,
        }),
        pool,
        instruments,
        room,
    }))
}

/// Wraps a shared `FilledInner` in a `WorkerTable`.
#[must_use = "discarding the table handle drops the filled table view"]
pub(crate) fn from_filled<P, I>(
    filled: Rc<FilledInner>,
    pool: P,
    instruments: I,
    room: Rc<WorkerRoom>,
) -> WorkerTable<P, I>
where
    P: ColumnPool,
{
    WorkerTable::from_inner(Rc::new(WorkerTableInner {
        storage: TableStorage::Filled(filled),
        pool,
        instruments,
        room,
    }))
}

/// Wraps a `Population` in a `WorkerTable`.
#[must_use = "discarding the table handle drops the assembled population"]
pub(crate) fn from_population<P, I>(
    population: Population,
    pool: P,
    instruments: I,
    room: Rc<WorkerRoom>,
) -> WorkerTable<P, I>
where
    P: ColumnPool,
{
    WorkerTable::from_inner(Rc::new(WorkerTableInner {
        storage: TableStorage::Population(population),
        pool,
        instruments,
        room,
    }))
}

/// Returns the row count of a `WorkerTable`.
#[must_use = "discarding the row count ignores table length"]
pub(crate) fn table_rows<P, I>(table: &WorkerTable<P, I>) -> RowCount
where
    P: ColumnPool,
{
    let Some(inner) = table.inner() else {
        return RowCount::from(0);
    };
    match &inner.storage {
        TableStorage::Owned(owned) => owned.rows,
        TableStorage::Filled(filled) => filled.rows,
        TableStorage::Population(pop) => pop.rows,
    }
}

/// Returns a reference to the `Shape` of a `WorkerTable`.
#[must_use = "discarding the shape ignores table metadata"]
pub(crate) fn table_shape<P, I>(table: &WorkerTable<P, I>) -> Option<&Shape>
where
    P: ColumnPool,
{
    let inner = table.inner()?;
    Some(match &inner.storage {
        TableStorage::Owned(owned) => &owned.shape,
        TableStorage::Filled(filled) => &filled.shape,
        TableStorage::Population(pop) => &pop.shape,
    })
}
