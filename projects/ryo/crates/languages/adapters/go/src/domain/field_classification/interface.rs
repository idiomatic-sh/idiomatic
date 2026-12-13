//! Field classification over completed Go syntax trees.

use crate::domain::file_view::types::WalkedTree;
use crate::domain::roles::types::AstField;
use ryo_language::{ByteSlice, FileId, FileTreeWriter, Position};

/// Whole-file classification after the syntax writer finishes all siblings.
pub(crate) trait FieldClassification {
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

    /// Populate the written tree's field column if the walk requested it.
    fn classify(
        &self,
        tree: &mut FileTreeWriter<'_, impl ryo_language::Instruments>,
        source: ByteSlice<'_>,
        file: FileId,
        fields: ryo_language::FieldRequest,
    );
}
