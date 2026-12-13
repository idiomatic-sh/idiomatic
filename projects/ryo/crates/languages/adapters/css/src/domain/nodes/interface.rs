//! CSS node classification and ownership.

use super::types::{Category, Node};
use ryo_language::{NameText, Position};

/// Classify CSS nodes and read the owners of selected occurrences.
pub(crate) trait Nodes {
    /// The provider's selected reader for syntax data.
    type View;

    /// The standard's category of a CSS node.
    fn category(&self, node: Node) -> Category;

    /// Nearest enclosing rule, declaration, or stylesheet.
    fn owner<'a, S>(&self, syntax: &S, at: Position) -> Position
    where
        Self::View: NodeReads<'a, S>;

    /// Visit each decoded string with its enclosing owner in source order.
    fn emit_owned_string_rows<'a, S>(
        &self,
        syntax: &S,
        emit: impl FnMut(Position, Position, NameText<'a>),
    ) where
        Self::View: NodeReads<'a, S>;
}

/// Syntax operations required to classify string owners.
pub(crate) trait NodeReads<'a, S> {
    /// String tokens in source order.
    fn string_positions(&self, syntax: &S) -> &'a [Position];
    /// The enclosing position, or the root itself.
    fn parent_of(&self, syntax: &S, at: Position) -> Position;
    /// The node at this position, if any.
    fn node_at(&self, syntax: &S, at: Position) -> Option<Node>;
    /// Recorded text of a string token.
    fn decoded_string(&self, syntax: &S, at: Position) -> Option<NameText<'a>>;
}
