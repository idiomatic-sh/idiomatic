//! Bind the native Python path policy to the worker.

/// Construct the recognizer with the caller’s instruments.
pub(crate) fn new<I>(
    instruments: I,
) -> impl ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static
where
    I: ryo_language::Instruments,
{
    super::service::LanguageService::new(instruments)
}
