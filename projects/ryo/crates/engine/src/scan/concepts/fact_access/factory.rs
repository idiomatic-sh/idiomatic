//! Bind the scan worker's catalog recorder before selecting any file.
use super::interface::FactAccessServicePort;
use super::service::FactAccessService;
use instrumentation::Instruments;

/// Share one recorder across all catalog requests from this worker.
pub fn new<I>(instruments: I) -> impl FactAccessServicePort<Instruments = I> + Clone
where
    I: Instruments,
{
    FactAccessService::<I>::new(instruments)
}
