//! Bind Cargo packages behind the project reader contract.
use super::interface::PackagesServicePort;
use super::service::PackagesService;
use crate::domain::dependencies::interface::ReadDeclarationsServicePort;
use crate::domain::paths::interface::PathsServicePort;
use crate::domain::rust_targets::interface::DiscoverTargetsServicePort;
use crate::domain::workspaces::interface::WorkspacesServicePort;
use ryo_language::Instruments;

/// Choose the policies and recorder once for this project.
#[must_use = "creates the project worker"]
pub(crate) fn new(
    paths: impl PathsServicePort + Send + Sync,
    workspaces: impl WorkspacesServicePort + Send + Sync,
    targets: impl DiscoverTargetsServicePort + Send + Sync,
    dependencies: impl ReadDeclarationsServicePort + Send + Sync,
    instruments: impl Instruments,
) -> impl PackagesServicePort + Send + Sync {
    PackagesService::new(paths, workspaces, targets, dependencies, instruments)
}
