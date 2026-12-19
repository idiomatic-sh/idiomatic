//! Construct the component behind its contract.
use super::interface::DependenciesServicePort;
use super::service::DependenciesService;
use crate::domain::packages::interface::PackagesServicePort;
use ryo_language::Instruments;
use ryo_language::Symbol;

/// Bind the provider's selected inputs for the lifetime of the project.
pub(crate) fn new(
    packages: impl PackagesServicePort + Send + Sync + Clone,
    unnamed: Symbol,
    instruments: impl Instruments,
) -> impl DependenciesServicePort + Clone + Send + Sync {
    DependenciesService::new(packages, unnamed, instruments)
}
