//! Construct the component behind its contract.
use super::interface::MergingServicePort;
use super::service::MergingService;
use ryo_language::Instruments;

/// Bind the provider's measuring kit for the lifetime of the project.
pub(crate) fn new(instruments: impl Instruments) -> impl MergingServicePort + Send + Sync {
    MergingService::new(instruments)
}
