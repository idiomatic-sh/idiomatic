//! Construct the component behind its contract.

/// Bind the provider's selected inputs for the lifetime of the project.
pub(crate) fn new(
    packages: impl crate::domain::packages::interface::PackagesServicePort + Send + Sync + Clone,
    unnamed: ryo_language::Symbol,
    instruments: impl ryo_language::Instruments,
) -> impl super::interface::DependenciesServicePort + Clone + Send + Sync {
    super::service::DependenciesService::new(packages, unnamed, instruments)
}
