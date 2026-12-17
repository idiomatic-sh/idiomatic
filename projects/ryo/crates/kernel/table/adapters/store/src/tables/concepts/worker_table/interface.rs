//! Operations for worker table.
use super::types::{FilledInner, WorkerTableInner};
use crate::tables::concepts::kept_indexes::interface::KeptIndexesServicePort;
use crate::tables::concepts::packed_population::interface::PackedPopulationServicePort;
use crate::tables::concepts::packed_population::types::Population;
use crate::tables::concepts::worker_column::interface::WorkerColumnServicePort;
use crate::tables::concepts::worker_room::interface::WorkerRoomServicePort;
use instrumentation::Instruments;
use ryo_table::column_pool::interface::ColumnPoolServicePort;
use std::ops::Deref;

use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::Count;
use ryo_table::table::types::RowCount;
use std::rc::Rc;

/// Manage table lifetimes and their worker-local resources.
pub trait WorkerTableServicePort: Sized {
    /// Worker-owned lease whose final release returns storage.
    type Table: Clone + Deref<Target = WorkerTable<Self>>;
    /// Configured worker-bound column pool.
    type Pool: ColumnPoolServicePort;
    /// Instrumentation shared by this worker.
    type Kit: Instruments;
    /// Worker-local registry of shapes and packed file identities.
    type Rooms: WorkerRoomServicePort<Start = <Self::Kit as Instruments>::Start>;
    /// Reusable lookup indexes.
    type Indexes: KeptIndexesServicePort;
    /// Borrowed column translator.
    type Columns: WorkerColumnServicePort;
    /// Lookup and materialization service for packed files.
    type Population: PackedPopulationServicePort;

    /// Reserve an outer list for the provider’s columns.
    fn take_fill_columns(&self, width: Count) -> Vec<Vec<CellWord>>;
    /// Return discarded provider buffers to the worker.
    fn return_fill_columns(&self, columns: Vec<Vec<CellWord>>);
    /// Publish filled columns as a pooled worker table.
    fn wrap_owned(
        self: &Rc<Self>,
        shape: Shape,
        rows: RowCount,
        columns: Vec<Vec<CellWord>>,
    ) -> Self::Table;
    /// Publish columns with their existing retention charge.
    fn wrap_owned_with_retained(
        self: &Rc<Self>,
        shape: Shape,
        rows: RowCount,
        columns: Vec<Vec<CellWord>>,
        retained_cells: Count,
    ) -> Self::Table;
    /// Share validated provider data without copying it.
    fn wrap_filled(self: &Rc<Self>, filled: Rc<FilledInner>) -> Self::Table;
    /// Publish a collection of files for lazy reading.
    fn wrap_population(self: &Rc<Self>, population: Population) -> Self::Table;
    /// Borrow the worker-bound column pool.
    fn pool(&self) -> &Self::Pool;
    /// Access this worker’s instrumentation.
    fn instruments(&self) -> &Self::Kit;
    /// Borrow the worker’s interning and scratch service.
    fn rooms(&self) -> &Self::Rooms;
    /// Borrow the index builder and recycling service.
    fn indexes(&self) -> &Self::Indexes;
    /// Borrow the lazy column translator.
    fn columns(&self) -> &Self::Columns;
    /// Borrow the worker’s population reader.
    fn population(&self) -> &Self::Population;
}

/// A table on its worker (`!Send`). Cloning shares storage without copying cells; dropping
/// the last handle gives columns back through `P::give` (or to its `PreparedShape` spare).
///
#[derive(Debug)]
pub struct WorkerTable<C> {
    /// Shared inner table state (`None` only during `Drop`).
    pub(crate) inner: Option<Rc<WorkerTableInner<C>>>,
}
