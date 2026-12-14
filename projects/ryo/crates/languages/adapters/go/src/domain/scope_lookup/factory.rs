//! Bind the worker's scopes reader.
use super::interface::ScopeLookupServicePort;
/// Use the worker recorder for syntax lookups.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
) -> impl ScopeLookupServicePort + Clone + Send + Sync + 'static {
    super::service::ScopeLookupService::new(instruments)
}
