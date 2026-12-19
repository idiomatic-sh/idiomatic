//! Bind worker room before opening the worker.
use super::interface::WorkerRoomServicePort;
use super::service::WorkerRoomService;
use instrumentation::Instruments;

/// Bind dependencies to own the worker’s interned shapes, caches and scratch buffers.
pub fn new<I>(instruments: I) -> impl WorkerRoomServicePort<Start = I::Start>
where
    I: Instruments,
{
    WorkerRoomService::new(instruments)
}
