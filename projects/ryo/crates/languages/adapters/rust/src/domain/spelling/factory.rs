//! Bind the composite name recorder.
use super::interface::SpellingServicePort;
use super::service::SpellingService;
use ryo_language::Instruments;
/// Bind the worker recorder for composite names.
pub(crate) fn new(instruments: impl Instruments) -> impl SpellingServicePort + Clone + Send + Sync {
    SpellingService::new(instruments)
}
