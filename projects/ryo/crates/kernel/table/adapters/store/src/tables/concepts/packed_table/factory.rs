//! Bind packed table before opening the worker.
use super::interface::PackedTableServicePort;
use super::service::PackedTableService;
use super::types::PackedTable;
use crate::tables::concepts::worker_room::interface::WorkerRoomServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort;

use instrumentation::Instruments;
use std::rc::Rc;
/// Bind dependencies to remap carried tables into a worker’s file and symbol namespaces.
pub(crate) fn new<I, R, F, V>(room: Rc<R>, read: F, instruments: I) -> impl PackedTableServicePort
where
    I: Instruments,
    R: WorkerRoomServicePort,
    F: Fn(&PackedTable) -> V,
    V: StoredReadServicePort + 'static,
{
    PackedTableService::new(room, read, instruments)
}
