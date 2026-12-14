//! Construct the component behind its contract.

/// Bind the provider's measuring kit for the lifetime of the project.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
) -> impl super::interface::LinksServicePort + Send + Sync {
    super::service::LinksService::new(instruments)
}
