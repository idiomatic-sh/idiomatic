//! Construct the component behind its contract.
use super::interface::ProjectNamespaceServicePort;
use super::service::ProjectNamespaceService;
use ryo_language::Instruments;

/// Bind the provider's measuring kit for the lifetime of the project.
pub(crate) fn new(instruments: impl Instruments) -> impl ProjectNamespaceServicePort + Send + Sync {
    ProjectNamespaceService::new(instruments)
}
