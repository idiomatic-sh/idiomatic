//! Construct the component behind its contract.
use super::interface::ManifestsServicePort;
use super::service::ManifestsService;
use ryo_language::Instruments;

/// Bind the provider's measuring kit for the lifetime of the project.
pub(crate) fn new(instruments: impl Instruments) -> impl ManifestsServicePort + Send + Sync {
    ManifestsService::new(instruments)
}
