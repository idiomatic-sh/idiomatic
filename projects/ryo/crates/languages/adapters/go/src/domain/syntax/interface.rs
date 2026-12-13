//! The `syntax` concept's output trait: where a file's syntax is written as its elements come.
use crate::domain::tokens::types::Token;

use super::types::{Kind, Leaf, Rootness, SiblingOrder, Spelled, Text};
use crate::domain::file_view::types::WalkWords;
use ryo_language::{ByteSpan, Position, Symbol};
use ryo_language::{NameText, Offset};

/// Where a file's syntax is written as its elements come. What writes a tree writes it once, through this.
pub(crate) trait Output {
    /// Opens a node of `kind` at `start`.
    fn enter(&mut self, kind: Kind, start: Offset);
    /// Writes a token of `kind` from `start` to `end`, with the text its library decoded from it when it has one.
    fn token(&mut self, kind: Kind, start: Offset, end: Offset, decoded: Option<NameText<'_>>);
    /// Closes the innermost node at `end`.
    fn leave(&mut self, end: Offset);
    /// Records what is said of the file at a place.
    fn diagnose(&mut self, message: NameText<'_>, start: Offset, end: Offset);
}

/// Read the elements of a finished tree using the lifetime of its backing file.
pub(crate) trait ReadSyntax<'f> {
    /// The kind of the element at `at`.
    #[must_use = "returns the Go syntax kind of the tree element"]
    fn kind(self, at: Position) -> Kind;
    /// Whether the element at `at` is a token, a leaf, and not a node: the tokens are numbered after the nodes.
    #[must_use = "returns whether the tree element is a token or a node"]
    fn is_token(&self, at: Position) -> Leaf;
    /// The parent of the element at `at`; the root is its own.
    #[must_use = "returns the parent position of the tree element"]
    fn parent(self, at: Position) -> Position;
    /// Whether `at` is the root of the tree.
    #[must_use = "returns whether the tree element is the root"]
    fn is_root(&self, at: Position) -> Rootness;
    /// The elements directly under `at`, in order.
    fn children(self, at: Position) -> impl Iterator<Item = Position> + 'f;
    /// The nodes under the element at `at`, in order: its children that are no token.
    fn nodes(self, at: Position) -> impl Iterator<Item = Position> + 'f;
    /// The elements above the element at `at`, nearest first, up to and including the root.
    fn ancestors(self, at: Position) -> impl Iterator<Item = Position> + 'f;
    /// The tokens under the element at `at`, in order: its children that are tokens, comments among them.
    fn tokens(self, at: Position) -> impl Iterator<Item = Spelled> + 'f;
    /// The first token under the element at `at` that is `wanted`.
    #[must_use = "returns the first matching token child if present"]
    fn token(self, at: Position, wanted: Token) -> Option<Position>;
    /// The first child of the element at `at` whose kind is `wanted`.
    #[must_use = "returns the first matching child element if present"]
    fn child(self, at: Position, wanted: Kind) -> Option<Position>;
    /// The text the element at `at` spans, as it is written in the file.
    #[must_use = "returns the source slice written for the tree element"]
    fn written(self, at: Position) -> Text<'f>;
    /// The start of the element at `at`.
    #[must_use = "returns the starting byte offset of the tree element"]
    fn start_at(self, at: Position) -> Offset;
    /// The end of the element at `at`.
    #[must_use = "returns the ending byte offset of the tree element"]
    fn end_at(self, at: Position) -> Offset;
    /// The text the element at `at` spans, as a name.
    fn spanned(self, words: &WalkWords<'_, impl ryo_language::Instruments>, at: Position)
    -> Symbol;
    /// The text of the first token among the children of the element at `of`: the name a node that holds one holds.
    fn first_token_text(
        self,
        words: &WalkWords<'_, impl ryo_language::Instruments>,
        of: Position,
    ) -> Option<Symbol>;
    /// Where an element is, as a row's span.
    #[must_use = "returns the byte span of the tree element"]
    fn span_of(self, at: Position) -> ByteSpan;
    /// Whether the element `first` comes before its sibling `second`: the tokens are numbered after the nodes, so two siblings are told
    /// by their places among the children of their parent.
    #[must_use = "returns whether first precedes second among siblings"]
    fn before(self, first: Position, second: Position) -> SiblingOrder;
}

/// Intern source text into the current file's dictionary.
pub(crate) trait ReadWords {
    /// A text as a name of the file.
    fn word(&self, text: NameText<'_>) -> Symbol;
}

/// The provider's grammar vocabulary.
pub(crate) trait Syntax {
    /// Static names in grammar order.
    fn names(&self) -> ryo_language::WalkKinds;
    /// Whether a grammar kind carries its own text.
    fn spells(&self, kind: ryo_language::KindBits) -> ryo_language::TextCarriage;
}
