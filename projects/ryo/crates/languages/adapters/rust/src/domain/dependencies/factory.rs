//! Bind Cargo dependencies behind the project reader contract.
use super::interface::DependenciesServicePort;
use super::service::DependenciesService;
use crate::domain::conditions::interface::ConditionsServicePort;
use crate::domain::paths::interface::PathsServicePort;
use crate::domain::rust_targets::interface::CrateNamesServicePort;
use ryo_language::Instruments;

/// Choose the policies and recorder once for this project.
#[must_use = "creates the project worker"]
pub(crate) fn new(
    paths: impl PathsServicePort + Send + Sync,
    conditions: impl ConditionsServicePort + Send + Sync,
    targets: impl CrateNamesServicePort + Send + Sync,
    instruments: impl Instruments,
) -> impl DependenciesServicePort + Send + Sync {
    DependenciesService::new(paths, conditions, targets, instruments)
}
