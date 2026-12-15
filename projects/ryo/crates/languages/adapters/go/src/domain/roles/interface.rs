//! Contract for the `roles` domain concept.
use super::types::AstField;
use ryo_language::{ByteSlice, Count, FieldCode, FieldNames, FileId, NameText, TreeRead};

/// Operations for Go `go/ast` field roles.
pub(crate) trait RolesServicePort {
    /// Encodes `field` into its element-table `FieldCode`.
    fn field_bits(&self, field: AstField) -> FieldCode;
    /// Returns the kebab-case field name for `field`.
    fn field_name(&self, field: AstField) -> NameText<'static>;
    /// The names indexed by the same field codes this classifier writes.
    fn vocabulary(&self) -> FieldNames;

    /// Populate the written tree's field column in place.
    fn classify(&self, tree: &mut impl TreeRead, source: ByteSlice<'_>, file: FileId) -> Count;
}
