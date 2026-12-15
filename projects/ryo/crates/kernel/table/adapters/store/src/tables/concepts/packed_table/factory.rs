//! Bind packed table before opening the worker.
use super::interface::PackedTableServicePort;
use super::service::PackedTableService;
use crate::tables::concepts::worker_room::types::WorkerRoom;

use instrumentation::Instruments;
use std::rc::Rc;
/// Bind dependencies to remap carried tables into a worker’s file and symbol namespaces.
pub(crate) fn new<I>(room: Rc<WorkerRoom>, instruments: I) -> impl PackedTableServicePort
where
    I: Instruments,
{
    PackedTableService::new(room, instruments)
}
