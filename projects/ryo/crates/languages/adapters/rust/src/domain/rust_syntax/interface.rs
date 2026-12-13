//! Operations on Rust syntax and its grammar vocabulary.

use crate::domain::syntax::types::{Containment, Gap, Kind, Leaf, Offspring, Rootness, Typeness};
use ryo_language::{
    ByteSpan, ChildOrdinal, Diagnostic, Flag, NameText, NodeId, Offset, Position, Symbol, Symbols,
    Tree,
};

/// Read a Rust tree and derive the symbols needed by relation writers.
pub(crate) trait RustSyntax {
    /// The preorder table underlying all navigation, including file-level iteration.
    fn elements(&self) -> &impl ryo_language::ElementReads;
    /// Resolve a file-local symbol for a dictionary column.
    fn symbol_text<'a>(
        &self,
        symbols: &'a Symbols,
        source: ryo_language::ByteSlice<'a>,
        symbol: Symbol,
    ) -> ryo_language::SymbolText<'a>;
    /// Reset the same symbol representation used to read dictionary columns.
    fn clear_symbols(&self, symbols: &mut Symbols);
    /// Reset all indexes for the next file.
    fn clear_indexes(&self, indexes: &mut crate::domain::model::types::ReadIndexes);
    /// Build or reuse the measured line index for this source.
    fn line_starts<'a>(
        &self,
        source: ryo_language::ByteSlice<'_>,
        indexes: &'a mut crate::domain::model::types::ReadIndexes,
    ) -> &'a [Offset];
    /// Read a function name under the worker's token lookup measurement.
    fn first_token_text(&self, tree: &Tree<'_>, at: Position) -> ryo_language::FirstToken;
    /// Encode a mention column using the same cell representation as node identities.
    fn to_bits(&self, value: ryo_language::Value) -> ryo_language::CellWord;
    /// Encode a Rust grammar kind for comparison against the element table.
    fn kind_bits(&self, kind: Kind) -> ryo_language::KindBits;

    /// Decode a stored grammar code.
    fn kind_of(&self, bits: ryo_language::KindBits) -> Kind;
    /// Collect grammar names under the registering worker's measuring kit.
    fn kind_names(&self) -> ryo_language::WalkKinds;
    /// The kind of the element at `at`.
    #[must_use = "discarding the returned value drops computed data"]
    fn kind(&self, tree: &Tree<'_>, at: Position) -> Kind;

    /// Where the element at `at` starts.
    #[must_use = "discarding the returned value drops computed data"]
    fn start(&self, tree: &Tree<'_>, at: Position) -> Offset;

    /// Where the element at `at` ends.
    #[must_use = "discarding the returned value drops computed data"]
    fn end(&self, tree: &Tree<'_>, at: Position) -> Offset;

    /// Whether the element at `at` is a token, a leaf, and not a node.
    #[must_use = "discarding the returned value drops computed data"]
    fn is_token(&self, tree: &Tree<'_>, at: Position) -> Leaf;

    /// The text of the token at `at`, as the name it was interned as.
    #[must_use = "discarding the returned value drops computed data"]
    fn text(&self, tree: &Tree<'_>, at: Position) -> Symbol;

    /// The content of a comment without its line, block or documentation delimiters.
    fn comment_text(&self, tree: &Tree<'_>, symbols: &mut Symbols, at: Position) -> Symbol;

    /// Whether the comment at `at` is documentation, as rustdoc reads it.
    #[must_use = "discarding the returned value drops computed data"]
    fn documentation(&self, tree: &Tree<'_>, at: Position) -> Flag;

    /// The parent of the element at `at`; the root is its own.
    #[must_use = "discarding the returned value drops computed data"]
    fn parent(&self, tree: &Tree<'_>, at: Position) -> Position;

    /// The last element under the element at `at`.
    #[must_use = "discarding the returned value drops computed data"]
    fn last_descendant(&self, tree: &Tree<'_>, at: Position) -> Position;

    /// Whether `at` is the root of the tree.
    #[must_use = "discarding the returned value drops computed data"]
    fn is_root(&self, tree: &Tree<'_>, at: Position) -> Rootness;

    /// The first child of the element at `of` that is of `wanted` kind.
    #[must_use = "discarding the returned value drops computed data"]
    fn child(&self, tree: &Tree<'_>, of: Position, wanted: Kind) -> Option<Position>;

    /// The first child of the element at `of` that is a node.
    #[must_use = "discarding the returned value drops computed data"]
    fn first_node(&self, tree: &Tree<'_>, of: Position) -> Option<Position>;

    /// The first child of the element at `of` that is a node and not an attribute.
    #[must_use = "discarding the returned value drops computed data"]
    fn first_body(&self, tree: &Tree<'_>, of: Position) -> Option<Position>;

    /// The first node after the token of `marker` kind that is a child of `of`.
    #[must_use = "discarding the returned value drops computed data"]
    fn node_after(&self, tree: &Tree<'_>, of: Position, marker: Kind) -> Option<Position>;

    /// The text of the name a `NAME` or `NAME_REF` node at `of` holds: its first token.
    #[must_use = "discarding the returned value drops computed data"]
    fn name_text(&self, tree: &Tree<'_>, of: Position) -> Option<Symbol>;

    /// Visit ancestors nearest first through the root, excluding the starting node on valid trees.
    /// A malformed parent cycle may revisit the start. The preorder index bounds the number of steps.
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
    fn stage_collapsed(
        &self,
        tree: &Tree<'_>,
        symbols: &mut Symbols,
        at: Position,
    ) -> ryo_language::NameStart;

    /// Whether an ancestor of the element at `at` is of `wanted` kind.
    #[must_use = "discarding the returned value drops computed data"]
    fn is_inside(&self, tree: &Tree<'_>, at: Position, wanted: Kind) -> Containment;

    /// Whether the element at `at` has a child of `wanted` kind.
    #[must_use = "discarding the returned value drops computed data"]
    fn has_child(&self, tree: &Tree<'_>, at: Position, wanted: Kind) -> Offspring;

    /// The name `text` as a name made after the file was read.
    fn interned(&self, tree: &Tree<'_>, symbols: &mut Symbols, text: NameText<'_>) -> Symbol;

    /// File-local identity of a syntax element.
    fn node_id(&self, tree: &Tree<'_>, at: Position) -> NodeId;

    /// The place of the `number`-th parser diagnostic as a node id of the file.
    #[must_use = "discarding the returned value drops computed data"]
    fn diagnostic_id(&self, tree: &Tree<'_>, number: ChildOrdinal) -> NodeId;

    /// What the parser said at one place, as a name.
    fn diagnostic_message(
        &self,
        tree: &Tree<'_>,
        symbols: &mut Symbols,
        diagnostic: &Diagnostic<'_>,
    ) -> Symbol;

    /// Where the parser said it.
    #[must_use = "discarding the returned value drops computed data"]
    fn diagnostic_span(&self, diagnostic: &Diagnostic<'_>) -> ByteSpan;

    /// Whether the element at `at` is a type.
    #[must_use = "discarding the returned value drops computed data"]
    fn is_type(&self, tree: &Tree<'_>, at: Position) -> Typeness;
}
