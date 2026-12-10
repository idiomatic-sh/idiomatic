//! Contract for assigning Rust grammar field roles to elements under their parents.

use crate::domain::labels::types::Field;
use crate::domain::syntax::types::{Kind, Leaf};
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
    /// Numeric field code stored in the file tree for `field`.
    fn field_bits(&self, field: Field) -> FieldCode;

    /// Kebab-case vocabulary name for `field`.
    fn field_name(&self, field: Field) -> NameText<'static>;

    /// Iterates every field role in ascending numeric order.
    fn fields(&self) -> impl Iterator<Item = Field>;

    /// Role of the element at `at` under its parent in `tree`.
    fn field_of(&self, tree: &impl FieldTree, at: Position) -> Field;
}
