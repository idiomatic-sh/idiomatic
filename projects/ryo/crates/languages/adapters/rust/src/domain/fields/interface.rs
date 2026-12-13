//! Contract for assigning Rust grammar field roles to elements under their parents.

use super::types::TokenBitWord;
use crate::domain::labels::types::Field;
use crate::domain::syntax::types::Leaf;
use ryo_language::FileTreeWriter;
use ryo_language::{FieldCode, Position};

/// Navigation used by the grammar for field roles.
pub(crate) trait FieldTree {
    /// Parent position of `at` (root is self-parented).
    fn parent(&self, at: Position) -> Position;

    /// Grammar code recorded for the element at `at`.
    fn kind_bits(&self, at: Position) -> ryo_language::KindBits;

    /// Whether the element at `at` is a node or token.
    fn leaf(&self, at: Position) -> Leaf;

    /// Direct children of `at` in source order.
    fn children(&self, at: Position) -> impl Iterator<Item = Position> + '_;
}

/// Operations computing field codes, names, and roles for Rust tree elements.
pub(crate) trait Fields: ClassifyFields {
    /// Numeric field code stored in the file tree for `field`.
    fn field_bits(&self, field: Field) -> FieldCode;

    /// Role of the element at `at` under its parent in `tree`.
    fn field_of(&self, tree: &impl FieldTree, at: Position) -> Field;
}

/// Whole-file classification after the syntax writer finishes all siblings.
pub(crate) trait ClassifyFields {
    /// Whether a recorded element is a token or node.
    fn leaf_at(&self, token_bits: &[TokenBitWord], at: Position) -> Leaf;

    /// Populate the written tree's field column in place.
    fn classify(
        &self,
        tree: &mut FileTreeWriter<'_, impl ryo_language::Instruments>,
        token_bits: &[TokenBitWord],
    );
}
