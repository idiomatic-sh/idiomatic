//! Contract for the `roles` domain concept.

use super::types::AstField;
use crate::domain::file_view::types::WalkedTree;
use ryo_language::{FieldCode, NameText, Position};

/// Operations for Go `go/ast` field roles and `Field` node name/type splitting.
pub(crate) trait Roles {
    /// Write the field codes of a completed tree, counting the elements visited.
    fn write_fields<K>(
        &self,
        tree: &mut ryo_language::FileTreeWriter<'_, K>,
        role: impl Fn(&ryo_language::FileTree<K>, Position) -> AstField,
    ) -> ryo_language::Count
    where
        K: ryo_language::Instruments;
    /// Encodes `field` into its element-table `FieldCode`.
    fn field_bits(&self, field: AstField) -> FieldCode;
    /// Returns the kebab-case field name for `field`.
    fn field_name(&self, field: AstField) -> NameText<'static>;
    /// Iterates every `AstField` in numeric code order.
    fn fields(&self) -> impl Iterator<Item = AstField>;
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
