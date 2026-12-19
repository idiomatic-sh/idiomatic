//! Construct the component behind its contract.
use super::interface::PatternsServicePort;
use super::service::PatternsService;
use ryo_language::Instruments;

/// Bind the provider's selected inputs for the lifetime of the project.
pub(crate) fn new(instruments: impl Instruments) -> impl PatternsServicePort + Clone + Send + Sync {
    PatternsService::new(instruments)
}
