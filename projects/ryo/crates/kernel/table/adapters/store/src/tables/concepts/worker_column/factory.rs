//! Bind worker column before opening the worker.
use super::interface::WorkerColumnServicePort;
use super::service::WorkerColumnService;
use instrumentation::Instruments;

/// Bind dependencies to read and lazily translate borrowed provider data.
pub(crate) fn new<I>(instruments: I) -> impl WorkerColumnServicePort
where
    I: Instruments,
{
    WorkerColumnService::new(instruments)
}
