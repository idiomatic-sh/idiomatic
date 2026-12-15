//! Construct the component behind its contract.
use super::interface::PackagesServicePort;
use super::service::PackagesService;
use crate::domain::patterns::interface::PatternsServicePort;
use ryo_language::Instruments;

/// Bind the provider's selected inputs for the lifetime of the project.
pub(crate) fn new(
    patterns: impl PatternsServicePort + Send + Sync + Clone,
    instruments: impl Instruments,
) -> impl PackagesServicePort + Clone + Send + Sync {
    PackagesService::new(patterns, instruments)
}
