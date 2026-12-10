//! Contract for the `roles` domain concept.

use super::types::AstField;
use crate::domain::file_view::types::WalkedTree;
use ryo_language::{FieldCode, NameText, Position};

/// Operations for Go `go/ast` field roles and `Field` node name/type splitting.
pub(crate) trait Roles {
    /// Encodes `field` into its element-table `FieldCode`.
    fn field_bits(&self, field: AstField) -> FieldCode;
    /// Returns the kebab-case field name for `field`.
    fn field_name(&self, field: AstField) -> NameText<'static>;
    /// Iterates every `AstField` in numeric code order.
    fn fields(&self) -> impl Iterator<Item = AstField>;
    /// Returns the `AstField` role of the element at `at` under its parent.
    fn field_of(&self, tree: &WalkedTree<'_>, at: Position) -> AstField;
    /// Returns the encoded `FieldCode` role of the element at `at`.
    fn role_of(&self, tree: &WalkedTree<'_>, at: Position) -> FieldCode;
    /// Returns the type node of a `Field` node (the last node, or the one before a struct tag).
    fn field_type(&self, tree: &WalkedTree<'_>, field: Position) -> Option<Position>;
    /// Iterates the identifier names declared by a `Field` node.
    fn field_names<'a>(
        &self,
        tree: &'a WalkedTree<'_>,
        field: Position,
    ) -> impl Iterator<Item = Position> + 'a;
}
