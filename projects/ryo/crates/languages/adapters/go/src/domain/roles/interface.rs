//! Contract for the `roles` domain concept.

use super::types::AstField;
use crate::domain::file_view::types::WalkedTree;
use ryo_language::{ByteSlice, Count, FieldCode, FileId, FileTreeWriter, NameText, Position};

/// Operations for Go `go/ast` field roles and `Field` node name/type splitting.
pub(crate) trait Roles {
    /// Whole-file classifier bound at provider construction.
    type Classifier<I: ryo_language::Instruments>: ClassifyRoles;

    /// Bind the provider kit for the field pass.
    fn classifier<I>(&self, instruments: I) -> Self::Classifier<I>
    where
        I: ryo_language::Instruments;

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

/// Whole-file classification after the syntax writer finishes all siblings.
pub(crate) trait ClassifyRoles {
    /// The names indexed by the same field codes this classifier writes.
    fn vocabulary(&self) -> ryo_language::FieldNames;

    /// The grammar field for an element in this file.
    fn field_of(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> AstField;
    /// The grammar field for a child node of a known holder.
    fn node_role(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
        holder: crate::domain::nodes::types::Node,
    ) -> AstField;

    /// Bind the file and its progress count to the tree writer's field callback.
    fn fields_for<K>(
        &self,
        source: ByteSlice<'_>,
        file: FileId,
        classified: &std::cell::Cell<Count>,
    ) -> impl Fn(&ryo_language::FileTree<K>, Position) -> FieldCode
    where
        K: ryo_language::Instruments;

    /// Populate the written tree's field column in place.
    fn classify(
        &self,
        tree: &mut FileTreeWriter<'_, impl ryo_language::Instruments>,
        source: ByteSlice<'_>,
        file: FileId,
    ) -> Count;
}
