//! Construct the component behind its contract.
use super::interface::DecodedServicePort;
use super::service::DecodedService;
use crate::project::interface::WorkerRoles;
use instrumentation::Instruments;

/// Retain the worker recorder across all numeric rows.
pub fn new(
    instruments: impl Instruments,
) -> impl DecodedServicePort + WorkerRoles + Clone + Send + Sync + 'static {
    DecodedService::new(instruments)
}
