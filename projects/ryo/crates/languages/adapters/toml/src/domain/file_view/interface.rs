//! Contract for reading a walked TOML file tree, decoding spans, and interning words.

use super::types::{DecodedSlice, Decodings, TomlSyntax, WrittenSlice};
use crate::domain::syntax::types::Kind;
use ryo_language::{ByteSpan, Dictionary, NameText, NodeId, Offset, Position, Symbol};

/// Operations over a walked TOML file view.
pub(crate) trait FileView {
    /// The kind of the element `at`.
    fn kind(&self, syntax: &TomlSyntax<'_>, at: Position) -> Kind;

    /// The elements directly below `at`, in order.
    fn children<'f>(
        &self,
        syntax: &TomlSyntax<'f>,
        at: Position,
    ) -> impl Iterator<Item = Position> + use<'f, Self>;

    /// The element `at` is in; the root is its own.
    fn parent(&self, syntax: &TomlSyntax<'_>, at: Position) -> Position;

    /// The text between two offsets of the file, as it is written; empty where the offsets are no text of the file.
    fn between<'f>(&self, syntax: &TomlSyntax<'f>, start: Offset, end: Offset) -> WrittenSlice<'f>;

    /// The text the element `at` spans, as it is written.
    fn written<'f>(&self, syntax: &TomlSyntax<'f>, at: Position) -> WrittenSlice<'f>;

    /// What the library decoded of the token `at`; nothing for a token it did not decode, or refused.
    fn decoded<'f>(&self, syntax: &TomlSyntax<'f>, at: Position) -> Option<DecodedSlice<'f>>;

    /// Where an element is, as a row's span.
    fn span_at(&self, syntax: &TomlSyntax<'_>, at: Position) -> ByteSpan;

    /// An element as a row's node cell.
    fn node_cell(&self, syntax: &TomlSyntax<'_>, at: Position) -> NodeId;

    /// A text as a row's text cell: a word of the file.
    fn word(&self, words: &mut Dictionary, text: NameText<'_>) -> Symbol;

    /// Keeps what the library decoded of the token over `start..end`.
    fn record(&self, decodings: &mut Decodings, start: Offset, end: Offset, text: DecodedSlice<'_>);
}
