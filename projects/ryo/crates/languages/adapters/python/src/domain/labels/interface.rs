//! Publish the field names that correspond to the element table's role codes.

/// Field vocabulary of the selected Python grammar.
pub(crate) trait LabelsServicePort {
    /// Include the no-field role at code zero.
    fn names(&self) -> ryo_language::FieldNames;
}
