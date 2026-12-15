//! Bind worker reader before opening the worker.
use super::interface::WorkerReaderServicePort;
use super::service::WorkerReaderService;
use instrumentation::Instruments;

/// Bind dependencies to open views over tables and file pieces.
pub(crate) fn new<I>(instruments: I) -> impl WorkerReaderServicePort<I>
where
    I: Instruments,
{
    WorkerReaderService::new(instruments)
}
