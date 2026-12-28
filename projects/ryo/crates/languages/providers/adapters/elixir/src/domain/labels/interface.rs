//! Port publishing Elixir field names in vocabulary order.

use ryo_language::connection::concepts::vocabulary::types::FieldNames;

/// Ordered field-name publisher for Elixir.
pub(crate) trait LabelsServicePort: Send + Sync + 'static {
    /// Return all Elixir field names indexed by `FieldCode`.
    fn names(&self) -> FieldNames;
}
