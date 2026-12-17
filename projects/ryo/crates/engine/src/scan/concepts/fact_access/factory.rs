//! Bind the scan worker's catalog recorder before selecting any file.
use super::interface::FactAccessServicePort;
use super::service::FactAccessService;
use instrumentation::Instruments;

/// Share one recorder across all catalog requests from this worker.
pub fn new<I: Instruments>(instruments: I) -> impl FactAccessServicePort<Kit = I> + Clone {
    FactAccessService::new(instruments)
}
