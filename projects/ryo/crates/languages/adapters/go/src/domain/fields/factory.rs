//! Bind the worker's fields reader.
use super::interface::FieldsServicePort;
/// Use the worker recorder for syntax lookups.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
) -> impl FieldsServicePort + Clone + Send + Sync + 'static {
    super::service::FieldsService::new(instruments)
}
