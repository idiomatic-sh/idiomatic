//! Field vocabulary published by the walk worker.

/// Publish one name per grammar field code, including the empty role at zero.
pub(crate) trait FieldsServicePort {
    /// Return names indexed by the code written on each edge of the tree.
    fn names(&self) -> ryo_language::FieldNames;
}
