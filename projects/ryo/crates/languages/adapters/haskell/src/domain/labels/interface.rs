//! Grammar field-name contract for the Haskell provider.

use ryo_language::connection::concepts::vocabulary::types::FieldNames;

/// Publishes the ordered field-name vocabulary for Haskell syntax trees.
pub(crate) trait LabelsServicePort: Send + Sync {
    /// Ordered field names indexed by `FieldCode`.
    fn names(&self) -> FieldNames;
}
