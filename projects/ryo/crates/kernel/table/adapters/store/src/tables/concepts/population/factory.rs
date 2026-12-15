//! Bind population before opening the worker.
use super::interface::PopulationServicePort;
use super::service::PopulationService;
use crate::tables::concepts::kept_indexes::interface::KeptIndexesServicePort;
use crate::tables::concepts::worker_room::interface::WorkerRoomServicePort;
use instrumentation::Instruments;

use std::rc::Rc;
/// Bind dependencies to route lookups over a collection of packed files.
pub(crate) fn new<I, R, X>(
    rooms: Rc<R>,
    indexes: Rc<X>,
    instruments: I,
) -> impl PopulationServicePort
where
    I: Instruments,
    R: WorkerRoomServicePort<Start = I::Start>,
    X: KeptIndexesServicePort,
{
    PopulationService::new(rooms, indexes, instruments)
}
