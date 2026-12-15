//! Bind the worker's fields reader.
use super::interface::FieldsServicePort;
use super::service::FieldsService;
use ryo_language::Instruments;

/// Use the worker recorder for syntax lookups.
pub(crate) fn new(
    instruments: impl Instruments,
) -> impl FieldsServicePort + Clone + Send + Sync + 'static {
    FieldsService::new(instruments)
}
