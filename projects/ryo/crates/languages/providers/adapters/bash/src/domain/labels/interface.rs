//! Contract for publishing ordered Bash grammar field names.

use ryo_language::connection::concepts::vocabulary::types::FieldNames;

/// Publishes Bash field names in exact `FieldCode` order.
pub(crate) trait LabelsServicePort: Send + Sync {
    /// Return the ordered list of Bash field names.
    fn names(&self) -> FieldNames;
}
