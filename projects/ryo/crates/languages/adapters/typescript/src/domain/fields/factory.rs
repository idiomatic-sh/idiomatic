//! Bind the field vocabulary at worker construction.

use super::interface::FieldsServicePort;
use ryo_language::Instruments;

/// Publish names for the TypeScript grammar on the caller's recorder.
pub(crate) fn new(instruments: impl Instruments) -> impl FieldsServicePort {
    super::service::FieldsService::new(instruments)
}
