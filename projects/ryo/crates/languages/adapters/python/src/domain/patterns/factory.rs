//! Construct the component behind its contract.

/// Bind the provider's selected inputs for the lifetime of the project.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
) -> impl super::interface::PatternsServicePort + Clone + Send + Sync {
    super::service::PatternsService::new(instruments)
}
