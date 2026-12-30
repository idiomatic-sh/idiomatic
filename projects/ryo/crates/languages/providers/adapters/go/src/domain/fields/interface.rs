//! Port publishing ordered Go grammar field names.

use ryo_language::connection::concepts::vocabulary::types::FieldNames;

/// Supplies ordered Go grammar field names aligned with `FieldCode`.
pub(crate) trait FieldsServicePort: Send + Sync + 'static {
    /// Ordered field names with `none` at index `0`.
    fn names(&self) -> FieldNames;
}
