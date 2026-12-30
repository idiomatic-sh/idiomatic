//! Ordered SQL field-name vocabulary publication contract.

use ryo_language::connection::concepts::vocabulary::types::FieldNames;

/// Publishes the closed list of SQL grammar field names indexed by `FieldCode`.
pub(crate) trait FieldsServicePort: Clone + Send + Sync + 'static {
    /// Return all SQL field names in `FieldCode` discriminant order.
    fn names(&self) -> FieldNames;
}
