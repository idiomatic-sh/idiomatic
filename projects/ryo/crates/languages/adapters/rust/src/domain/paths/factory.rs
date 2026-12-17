//! Construct the component behind its contract.
use super::interface::PathsServicePort;
use super::service::PathsService;
use ryo_language::Instruments;

/// Bind the caller's policies and recorder to the project worker.
#[must_use = "creates the project worker"]
pub(crate) fn new(instruments: impl Instruments) -> impl PathsServicePort + Clone + Send + Sync {
    PathsService::new(instruments)
}
