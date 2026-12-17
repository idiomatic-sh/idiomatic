//! Construct the native path recognizer.
use super::service::LanguageService;
use ryo_language::Instruments;
use ryo_language::walk::concepts::language::interface::LanguageServicePort;

/// Bind the provider’s measuring kit for all path queries.
pub(crate) fn new<I>(instruments: I) -> impl LanguageServicePort + Send + Sync + 'static
where
    I: Instruments,
{
    LanguageService::new(instruments)
}
