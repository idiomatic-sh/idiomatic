//! Contract for the `roles` domain concept.

use super::types::AstField;
use crate::domain::file_view::types::WalkedTree;
use ryo_language::{ByteSlice, Count, FieldCode, FileId, FileTreeWriter, NameText, Position};

/// Operations for Go `go/ast` field roles and `Field` node name/type splitting.
pub(crate) trait RolesServicePort {
    /// Encodes `field` into its element-table `FieldCode`.
    fn field_bits(&self, field: AstField) -> FieldCode;
    /// Returns the kebab-case field name for `field`.
    fn field_name(&self, field: AstField) -> NameText<'static>;
    /// Returns the type node of a `Field` node (the last node, or the one before a struct tag).
    fn field_type(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        field: Position,
    ) -> Option<Position>;
    /// Iterates the identifier names declared by a `Field` node.
    fn field_names<'a>(
        &self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        field: Position,
    ) -> impl Iterator<Item = Position> + 'a;
}

/// Write the field column and publish its vocabulary.
pub(crate) trait ClassifyRoles {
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
