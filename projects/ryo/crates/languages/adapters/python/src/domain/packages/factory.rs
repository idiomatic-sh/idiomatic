//! Construct the component behind its contract.

/// Bind the provider's selected inputs for the lifetime of the project.
pub(crate) fn new(
    patterns: impl crate::domain::patterns::interface::PatternsServicePort + Send + Sync + Clone,
    instruments: impl ryo_language::Instruments,
) -> impl super::interface::PackagesServicePort + Clone + Send + Sync {
    super::service::PackagesService::new(patterns, instruments)
}
