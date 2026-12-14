//! Construct the worker's token scanner and vocabulary.

/// Bind the recorder before the worker reads its first file.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
) -> impl super::interface::TokenLinksServicePort + Clone + Send + Sync + 'static {
    super::service::TokenLinksService::new(instruments)
}
