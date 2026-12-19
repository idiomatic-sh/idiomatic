//! Construct the component behind its contract.
use super::interface::LinksServicePort;
use super::service::LinksService;
use ryo_language::Instruments;

/// Bind the provider's measuring kit for the lifetime of the project.
pub(crate) fn new(instruments: impl Instruments) -> impl LinksServicePort + Send + Sync {
    LinksService::new(instruments)
}
