//! Bind worker table before opening the worker.
use super::interface::WorkerTableServicePort;
use super::service::WorkerTableService;
use crate::tables::concepts::kept_indexes::interface::KeptIndexesServicePort;
use crate::tables::concepts::packed_population::interface::PackedPopulationServicePort;
use crate::tables::concepts::worker_column::interface::WorkerColumnServicePort;
use crate::tables::concepts::worker_room::interface::WorkerRoomServicePort;
use crate::tables::concepts::worker_room::types::RoomSpan;
use instrumentation::Instruments;
use ryo_table::column_pool::interface::ColumnPoolServicePort;

use std::rc::Rc;
/// Bind dependencies to manage table lifetimes and their worker-local resources.
pub fn new<P, I, R, X, L, A>(
    pool: P,
    instruments: I,
    rooms: Rc<R>,
    indexes: Rc<X>,
    columns: L,
    population: A,
) -> impl WorkerTableServicePort<Kit = I, Pool = P>
where
    P: ColumnPoolServicePort,
    I: Instruments,
    R: WorkerRoomServicePort<Start = RoomSpan<I>>,
    X: KeptIndexesServicePort,
    L: WorkerColumnServicePort,
    A: PackedPopulationServicePort,
{
    WorkerTableService::new(pool, instruments, rooms, indexes, columns, population)
}
