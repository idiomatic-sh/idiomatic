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

use crate::domain::spelling::types::RustSpelling;
use ryo_language::Offset;
use ryo_language::Position;

use crate::domain::file_view::types::RustTree;

use crate::domain::spelling::types::RustNameStart;

use crate::domain::spelling::types::Names as NameBuffer;

/// Rust navigation and spelling operations.
pub(crate) trait NavigationServicePort {
    /// The kind of the element at `at`.
    fn kind(&self, tree: &RustTree<'_>, at: Position) -> Kind;
    /// Where the element at `at` starts.
    fn start(&self, tree: &RustTree<'_>, at: Position) -> Offset;
    /// Where the element at `at` ends.
    fn end(&self, tree: &RustTree<'_>, at: Position) -> Offset;
    /// Whether the element at `at` is a token, a leaf, and not a node.
    fn is_token(&self, tree: &RustTree<'_>, at: Position) -> Leaf;
    /// The parent of the element at `at`; the root is its own.
    fn parent(&self, tree: &RustTree<'_>, at: Position) -> Position;
    /// The last element under the element at `at`.
    fn last_descendant(&self, tree: &RustTree<'_>, at: Position) -> Position;
    /// Whether `at` is the root of the tree.
    fn is_root(&self, tree: &RustTree<'_>, at: Position) -> Rootness;
    /// The first child of the element at `of` that is of `wanted` kind.
    fn child(&self, tree: &RustTree<'_>, of: Position, wanted: Kind) -> FoundPosition;
    /// The first child of the element at `of` that is a node.
    fn first_node(&self, tree: &RustTree<'_>, of: Position) -> FoundPosition;
    /// The first child of the element at `of` that is a node and not an attribute.
    fn first_body(&self, tree: &RustTree<'_>, of: Position) -> FoundPosition;
    /// The first node after the token of `marker` kind that is a child of `of`.
    fn node_after(&self, tree: &RustTree<'_>, of: Position, marker: Kind) -> FoundPosition;
    /// The text of the name a `NAME` or `NAME_REF` node at `of` holds: its first token.
    fn name_text(&self, tree: &RustTree<'_>, of: Position) -> FoundSymbol;
    /// The ancestors of the element at `at`, nearest first, the root last; `at` itself is not one.
    fn ancestors<'a>(
        &'a self,
        tree: &'a RustTree<'a>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a;
    /// The name of the text between `from` and `to` of the file, which is not a token of its own.
    fn written(&self, from: Offset, to: Offset) -> RustSpelling;
    /// Pushes the token at `at` onto the name being made.
    fn push_token(
        &self,
        tree: &RustTree<'_>,
        symbols: &mut NameBuffer,
        at: Position,
        gap: &mut Gap,
    );
    /// Stage the spelling at `at` for the caller to finish, collapsing trivia to single spaces.
    fn stage_collapsed(
        &self,
        tree: &RustTree<'_>,
        symbols: &mut NameBuffer,
        at: Position,
    ) -> RustNameStart;
    /// Whether an ancestor of the element at `at` is of `wanted` kind.
    fn is_inside(&self, tree: &RustTree<'_>, at: Position, wanted: Kind) -> Containment;
    /// Whether the element at `at` has a child of `wanted` kind.
    fn has_child(&self, tree: &RustTree<'_>, at: Position, wanted: Kind) -> Offspring;
    /// The name `text` as a name made after the file was read.
    fn derived(&self, symbols: &mut NameBuffer, text: NameText<'_>) -> RustSpelling;
    /// Whether the element at `at` is a type.
    fn is_type(&self, tree: &RustTree<'_>, at: Position) -> Typeness;
}
