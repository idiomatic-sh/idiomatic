//! Field vocabulary published by the walk worker.
use ryo_language::connection::concepts::vocabulary::types::FieldNames;

/// Publish one name per grammar field code, including the empty role at zero.
pub(crate) trait FieldsServicePort {
    /// Return names indexed by the code written on each edge of the tree.
    fn names(&self) -> FieldNames;
}
