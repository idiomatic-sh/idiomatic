//! Bind worker reader before opening the worker.
use super::interface::WorkerReaderServicePort;
use super::service::WorkerReaderService;
use crate::tables::concepts::worker_table::interface::WorkerTableServicePort;
use instrumentation::Instruments;

/// Bind dependencies to open views over tables and file pieces.
pub fn new<C, I>(instruments: I) -> impl WorkerReaderServicePort<C, Table = C::Table>
where
    I: Instruments,
    C: WorkerTableServicePort<Kit = I>,
{
    WorkerReaderService::new(instruments)
}
