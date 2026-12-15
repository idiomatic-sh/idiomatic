//! Bind the worker's scopes reader.
use super::interface::ScopeLookupServicePort;
use super::service::ScopeLookupService;
use ryo_language::Instruments;

/// Use the worker recorder for syntax lookups.
pub(crate) fn new(
    instruments: impl Instruments,
) -> impl ScopeLookupServicePort + Clone + Send + Sync + 'static {
    ScopeLookupService::new(instruments)
}
