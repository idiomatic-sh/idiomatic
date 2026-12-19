//! Bind worker room before opening the worker.
use super::interface::WorkerRoomServicePort;
use super::service::WorkerRoomService;
use instrumentation::Instruments;
use ryo_table::tables::types::WorkerShare;

/// Bind dependencies to own the worker’s interned shapes, caches and scratch buffers.
pub fn new<I>(share: WorkerShare, instruments: I) -> impl WorkerRoomServicePort<Start = I::Start>
where
    I: Instruments,
{
    WorkerRoomService::new(share, instruments)
}
