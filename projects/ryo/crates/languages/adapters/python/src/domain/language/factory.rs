//! Bind the native Python path policy to the worker.
use super::service::LanguageService;
use ryo_language::Instruments;
use ryo_language::walk::concepts::language::interface::LanguageServicePort;

/// Construct the recognizer with the caller’s instruments.
pub(crate) fn new<I>(instruments: I) -> impl LanguageServicePort + Send + Sync + 'static
where
    I: Instruments,
{
    LanguageService::new(instruments)
}
