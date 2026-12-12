//! Contract for assigning Rust grammar field roles to elements under their parents.

use super::types::TokenBitWord;
use crate::domain::labels::types::Field;
use crate::domain::syntax::types::{Kind, Leaf};
use ryo_language::FileTreeWriter;
use ryo_language::{FieldCode, NameText, Position};

/// Navigation used by the grammar for field roles.
pub(crate) trait FieldTree {
    /// Parent position of `at` (root is self-parented).
    fn parent(&self, at: Position) -> Position;

    /// Language kind of the element at `at`.
    fn kind(&self, at: Position) -> Kind;

    /// Whether the element at `at` is a node or token.
    fn leaf(&self, at: Position) -> Leaf;

    /// Direct children of `at` in source order.
    fn children(&self, at: Position) -> impl Iterator<Item = Position> + '_;
}

/// Operations computing field codes, names, and roles for Rust tree elements.
pub(crate) trait Fields {
    /// Whole-file classifier bound at provider construction.
    type Classifier<I: ryo_language::Instruments>: ClassifyFields;

    /// Bind the provider kit for the field pass.
    fn classifier<I>(&self, instruments: I) -> Self::Classifier<I>
    where
        I: ryo_language::Instruments;

    /// Whether a recorded element is a token or node.
    fn leaf_at(&self, token_bits: &[TokenBitWord], at: Position) -> Leaf;

    /// Numeric field code stored in the file tree for `field`.
    fn field_bits(&self, field: Field) -> FieldCode;

    /// Kebab-case vocabulary name for `field`.
    fn field_name(&self, field: Field) -> NameText<'static>;

    /// Iterates every field role in ascending numeric order.
    fn fields(&self) -> impl Iterator<Item = Field>;

    /// Role of the element at `at` under its parent in `tree`.
    fn field_of(&self, tree: &impl FieldTree, at: Position) -> Field;
}

/// Whole-file classification after the syntax writer finishes all siblings.
pub(crate) trait ClassifyFields {
    /// Populate the written tree's field column in place.
    fn classify(&self, tree: &mut FileTreeWriter<'_>, token_bits: &[TokenBitWord]);
}
