//! Construct the component behind its contract.
use super::interface::WorkspacesServicePort;
use super::service::WorkspacesService;
use crate::domain::dependencies::interface::ReadDeclarationsServicePort;
use crate::domain::paths::interface::PathsServicePort;
use ryo_language::Instruments;

/// Bind the caller's policies and recorder to the project worker.
#[must_use = "creates the project worker"]
pub(crate) fn new(
    paths: impl PathsServicePort + Send + Sync,
    dependencies: impl ReadDeclarationsServicePort + Send + Sync,
    instruments: impl Instruments,
) -> impl WorkspacesServicePort + Send + Sync {
    WorkspacesService::new(paths, dependencies, instruments)
}
