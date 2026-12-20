//! Read a single Go field.
use super::types::FieldType;
use crate::domain::file_view::types::WalkedTree;
use ryo_language::Position;
/// Split a field into its declared names and type.
pub(crate) trait FieldsServicePort {
    /// Returns the type node of a `Field` node (the last node, or the one before a struct tag).
    fn field_type(&self, tree: &WalkedTree<'_>, field: Position) -> FieldType;
    /// Iterates the identifier names declared by a `Field` node.
    fn field_names<'a>(
        &self,
        tree: &'a WalkedTree<'_>,
        field: Position,
    ) -> impl Iterator<Item = Position> + 'a;
}
