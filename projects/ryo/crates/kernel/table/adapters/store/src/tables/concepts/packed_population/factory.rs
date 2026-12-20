//! Bind population before opening the worker.
use super::interface::PackedPopulationServicePort;
use super::service::PackedPopulationService;
use crate::tables::concepts::kept_indexes::interface::KeptIndexesServicePort;
use crate::tables::concepts::worker_room::interface::WorkerRoomServicePort;
use crate::tables::concepts::worker_room::types::RoomSpan;
use instrumentation::Instruments;

use std::rc::Rc;
/// Bind dependencies to route lookups over a collection of packed files.
pub fn new<I, R, X>(
    rooms: Rc<R>,
    indexes: Rc<X>,
    instruments: I,
) -> impl PackedPopulationServicePort
where
    I: Instruments,
    R: WorkerRoomServicePort<Start = RoomSpan<I>>,
    X: KeptIndexesServicePort,
{
    PackedPopulationService::new(rooms, indexes, instruments)
}
