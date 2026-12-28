//! Port publishing ordered CSS grammar field names.

use ryo_language::connection::concepts::vocabulary::types::FieldNames;

/// Domain service exposing the ordered CSS field vocabulary.
pub(crate) trait FieldsServicePort: Clone + Send + Sync + 'static {
    /// Ordered field names indexed by `FieldCode`.
    fn names(&self) -> FieldNames;
}
