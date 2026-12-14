//! Contract for the `roles` domain concept.

use super::types::AstField;

use ryo_language::{ByteSlice, Count, FieldCode, FileId, FileTreeWriter, NameText};

/// Operations for Go `go/ast` field roles.
pub(crate) trait RolesServicePort {
    /// Encodes `field` into its element-table `FieldCode`.
    fn field_bits(&self, field: AstField) -> FieldCode;
    /// Returns the kebab-case field name for `field`.
    fn field_name(&self, field: AstField) -> NameText<'static>;
    /// The names indexed by the same field codes this classifier writes.
    fn vocabulary(&self) -> ryo_language::FieldNames;

    /// Populate the written tree's field column in place.
    fn classify(
        &self,
        tree: &mut FileTreeWriter<'_, impl ryo_language::Instruments>,
        source: ByteSlice<'_>,
        file: FileId,
    ) -> Count;
}
