//! Bind the worker's specs reader.
use super::interface::SpecLookupServicePort;
/// Use the worker recorder for syntax lookups.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
) -> impl SpecLookupServicePort + Clone + Send + Sync + 'static {
    super::service::SpecLookupService::new(instruments)
}
