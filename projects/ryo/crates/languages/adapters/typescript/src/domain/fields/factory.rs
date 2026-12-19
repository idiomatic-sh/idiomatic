//! Bind the field vocabulary at worker construction.
use super::interface::FieldsServicePort;
use super::service::FieldsService;
use ryo_language::Instruments;

/// Publish names for the TypeScript grammar on the caller's recorder.
pub(crate) fn new(instruments: impl Instruments) -> impl FieldsServicePort {
    FieldsService::new(instruments)
}
