//! Field-name vocabulary port for HTML5.

use ryo_language::connection::concepts::vocabulary::types::FieldNames;

/// Publishes the closed list of HTML5 structural field names.
pub(crate) trait FieldsServicePort: Clone + Send + Sync + 'static {
    /// Return ordered field names matching `FieldCode` indices.
    fn names(&self) -> FieldNames;
}
