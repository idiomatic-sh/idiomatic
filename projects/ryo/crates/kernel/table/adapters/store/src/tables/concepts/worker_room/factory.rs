//! Bind worker room before opening the worker.
use super::interface::WorkerRoomServicePort;
use super::service::WorkerRoomService;
use super::types::WorkerRoom;
use instrumentation::Instruments;

use std::rc::Rc;
/// Bind dependencies to own the worker’s interned shapes, caches and scratch buffers.
pub(crate) fn new<I>(
    room: Rc<WorkerRoom>,
    instruments: I,
) -> impl WorkerRoomServicePort<Start = I::Start>
where
    I: Instruments,
{
    WorkerRoomService::new(room, instruments)
}
