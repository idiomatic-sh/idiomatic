//! Bind the worker's signatures reader.
use super::interface::SignatureLookupServicePort;
/// Use the worker recorder for syntax lookups.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
) -> impl SignatureLookupServicePort + Clone + Send + Sync + 'static {
    super::service::SignatureLookupService::new(instruments)
}
