//! Read a single Go field.
use crate::domain::file_view::types::WalkedTree;
use ryo_language::Position;
/// Split a field into its declared names and type.
pub(crate) trait FieldsServicePort {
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
