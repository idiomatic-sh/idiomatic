//! Bind the worker's signatures reader.
use super::interface::SignatureLookupServicePort;
use super::service::SignatureLookupService;
use ryo_language::Instruments;

/// Use the worker recorder for syntax lookups.
pub(crate) fn new(
    instruments: impl Instruments,
) -> impl SignatureLookupServicePort + Clone + Send + Sync + 'static {
    SignatureLookupService::new(instruments)
}
