//! Contract for typed navigation in a Rust tree.

use super::types::FoundPosition;
use super::types::FoundSymbol;
use crate::domain::syntax::types::Containment;
use crate::domain::syntax::types::Gap;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax::types::Leaf;
use crate::domain::syntax::types::Offspring;
use crate::domain::syntax::types::Rootness;
use crate::domain::syntax::types::Typeness;

use ryo_language::NameText;

use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::Symbol;

use ryo_language::author::concepts::element_reads::types::Tree;

use ryo_language::author::concepts::names::types::NameStart;

use ryo_language::author::concepts::symbol_table::types::Symbols;

/// Rust navigation and spelling operations.
pub(crate) trait NavigationServicePort {
    /// The kind of the element at `at`.
    fn kind(&self, tree: &Tree<'_>, at: Position) -> Kind;
    /// Where the element at `at` starts.
    fn start(&self, tree: &Tree<'_>, at: Position) -> Offset;
    /// Where the element at `at` ends.
    fn end(&self, tree: &Tree<'_>, at: Position) -> Offset;
    /// Whether the element at `at` is a token, a leaf, and not a node.
    fn is_token(&self, tree: &Tree<'_>, at: Position) -> Leaf;
    /// The parent of the element at `at`; the root is its own.
    fn parent(&self, tree: &Tree<'_>, at: Position) -> Position;
    /// The last element under the element at `at`.
    fn last_descendant(&self, tree: &Tree<'_>, at: Position) -> Position;
    /// Whether `at` is the root of the tree.
    fn is_root(&self, tree: &Tree<'_>, at: Position) -> Rootness;
    /// The first child of the element at `of` that is of `wanted` kind.
    fn child(&self, tree: &Tree<'_>, of: Position, wanted: Kind) -> FoundPosition;
    /// The first child of the element at `of` that is a node.
    fn first_node(&self, tree: &Tree<'_>, of: Position) -> FoundPosition;
    /// The first child of the element at `of` that is a node and not an attribute.
    fn first_body(&self, tree: &Tree<'_>, of: Position) -> FoundPosition;
    /// The first node after the token of `marker` kind that is a child of `of`.
    fn node_after(&self, tree: &Tree<'_>, of: Position, marker: Kind) -> FoundPosition;
    /// The text of the name a `NAME` or `NAME_REF` node at `of` holds: its first token.
    fn name_text(&self, tree: &Tree<'_>, of: Position) -> FoundSymbol;
    /// The ancestors of the element at `at`, nearest first, the root last; `at` itself is not one.
    fn ancestors<'a>(
        &'a self,
        tree: &'a Tree<'a>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a;
    /// The name of the text between `from` and `to` of the file, which is not a token of its own.
    fn written(&self, tree: &Tree<'_>, symbols: &mut Symbols, from: Offset, to: Offset) -> Symbol;
    /// Pushes the token at `at` onto the name being made.
    fn push_token(&self, tree: &Tree<'_>, symbols: &mut Symbols, at: Position, gap: &mut Gap);
    /// Stage the spelling at `at` for the caller to finish, collapsing trivia to single spaces.
    fn stage_collapsed(&self, tree: &Tree<'_>, symbols: &mut Symbols, at: Position) -> NameStart;
    /// Whether an ancestor of the element at `at` is of `wanted` kind.
    fn is_inside(&self, tree: &Tree<'_>, at: Position, wanted: Kind) -> Containment;
    /// Whether the element at `at` has a child of `wanted` kind.
    fn has_child(&self, tree: &Tree<'_>, at: Position, wanted: Kind) -> Offspring;
    /// The name `text` as a name made after the file was read.
    fn interned(&self, tree: &Tree<'_>, symbols: &mut Symbols, text: NameText<'_>) -> Symbol;
    /// Whether the element at `at` is a type.
    fn is_type(&self, tree: &Tree<'_>, at: Position) -> Typeness;
}
