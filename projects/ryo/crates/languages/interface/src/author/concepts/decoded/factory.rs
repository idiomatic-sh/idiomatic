//! Construct the component behind its contract.
use super::interface::DecodedServicePort;
use super::service::DecodedService;
use instrumentation::Instruments;

/// Retain the worker recorder across all numeric rows.
pub(crate) fn new(
    instruments: impl Instruments,
) -> impl DecodedServicePort + Clone + Send + Sync + 'static {
    DecodedService::new(instruments)
}
