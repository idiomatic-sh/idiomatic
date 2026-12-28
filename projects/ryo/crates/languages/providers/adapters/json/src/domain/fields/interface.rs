//! Port publishing the ordered JSON field-name vocabulary.

use ryo_language::connection::concepts::vocabulary::types::FieldNames;

/// Supplies the ordered field-name vocabulary for JSON trees.
pub(crate) trait FieldsServicePort: Clone + Send + Sync + 'static {
    /// Ordered field names indexed by `FieldCode`.
    fn names(&self) -> FieldNames;
}
