//! Construct the native path recognizer.

/// Bind the provider’s measuring kit for all path queries.
pub(crate) fn new<I>(
    instruments: I,
) -> impl ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static
where
    I: ryo_language::Instruments,
{
    super::service::LanguageService::new(instruments)
}
