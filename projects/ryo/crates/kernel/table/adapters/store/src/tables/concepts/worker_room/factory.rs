//! Bind worker room before opening the worker.
use super::interface::WorkerRoomServicePort;
use super::service::WorkerRoomService;
use super::types::RoomSpan;
use instrumentation::Instruments;

/// Bind dependencies to own the worker’s interned shapes, caches and scratch buffers.
pub fn new<I>(instruments: I) -> impl WorkerRoomServicePort<Start = RoomSpan<I>>
where
    I: Instruments,
{
    WorkerRoomService::new(instruments)
}
