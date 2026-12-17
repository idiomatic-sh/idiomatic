//! Publish the field names that correspond to the element table's role codes.
use ryo_language::connection::concepts::vocabulary::types::FieldNames;

/// Field vocabulary of the selected Python grammar.
pub(crate) trait LabelsServicePort {
    /// Include the no-field role at code zero.
    fn names(&self) -> FieldNames;
}
