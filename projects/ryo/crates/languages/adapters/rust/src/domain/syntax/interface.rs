//! Typed Rust navigation over a selected element reader.

use super::types::{Kind, Leaf};
use ryo_language::{Position, Tree};

/// Rust grammar operations derived from the same element table used by the walk.
pub(crate) trait Syntax {
    /// Interpret a grammar kind.
    fn kind(&self, tree: &Tree<'_>, at: Position) -> Kind;
    /// Distinguish a token from a node.
    fn is_token(&self, tree: &Tree<'_>, at: Position) -> Leaf;
    /// Find the first child of the given kind.
    fn child(&self, tree: &Tree<'_>, at: Position, wanted: Kind) -> Option<Position>;
    /// Walk outward from the parent through the root.
    fn ancestors<'a>(
        &'a self,
        tree: &'a Tree<'a>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a;
}
