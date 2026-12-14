//! Contract for assigning Rust grammar field roles to elements under their parents.

use super::types::TokenBitWord;
use crate::domain::syntax::types::{Kind, Leaf};
use ryo_language::{FieldCode, Position};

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

/// Assign roles to the completed syntax tree of one file.
pub(crate) trait FieldsServicePort {
    /// Recorder type chosen for the walk.
    type Instruments: ryo_language::Instruments;

    /// Numeric field code used to index the vocabulary.
    fn field_bits(&self, field: crate::domain::labels::types::Field) -> FieldCode;

    /// Whether a recorded element is a token or node.
    fn leaf_at(&self, token_bits: &[TokenBitWord], at: Position) -> Leaf;

    /// The vocabulary indexed by the codes written by this classifier.
    fn vocabulary(&self) -> ryo_language::FieldNames;

    /// Bind this file's token mask for the duration of the tree's field pass.
    fn classify<'a>(
        &'a self,
        token_bits: &'a [TokenBitWord],
    ) -> impl Fn(&ryo_language::FileTree<Self::Instruments>, Position) -> FieldCode + 'a;
}
