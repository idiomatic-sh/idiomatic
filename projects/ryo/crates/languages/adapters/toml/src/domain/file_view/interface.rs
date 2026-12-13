//! Contract for reading a walked TOML file tree, decoding spans, and interning words.

use super::types::{DecodedSlice, Decodings, TomlFile, TomlScratch, TomlSyntax, WrittenSlice};
use crate::domain::syntax::types::Kind;
use ryo_language::{ByteSpan, Dictionary, NameText, NodeId, Offset, Position, Symbol};

/// Operations over a walked TOML file view.
pub(crate) trait FileView {
    /// The worker kit bound to the file writer.
    type Instruments: ryo_language::Instruments;
    /// The kind of the element `at`.
    fn kind(&self, syntax: &TomlSyntax<'_, impl ryo_language::Instruments>, at: Position) -> Kind;

    /// The elements directly below `at`, in order.
    fn children<'f, K>(
        &self,
        syntax: &TomlSyntax<'f, K>,
        at: Position,
    ) -> impl Iterator<Item = Position> + use<'f, K, Self>
    where
        K: ryo_language::Instruments;

    /// The element `at` is in; the root is its own.
    fn parent(
        &self,
        syntax: &TomlSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Position;

    /// The text between two offsets of the file, as it is written; empty where the offsets are no text of the file.
    fn between<'f>(
        &self,
        syntax: &TomlSyntax<'f, impl ryo_language::Instruments>,
        start: Offset,
        end: Offset,
    ) -> WrittenSlice<'f>;

    /// The text the element `at` spans, as it is written.
    fn written<'f>(
        &self,
        syntax: &TomlSyntax<'f, impl ryo_language::Instruments>,
        at: Position,
    ) -> WrittenSlice<'f>;

    /// What the library decoded of the token `at`; nothing for a token it did not decode, or refused.
    fn decoded<'f>(
        &self,
        syntax: &TomlSyntax<'f, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<DecodedSlice<'f>>;

    /// Where an element is, as a row's span.
    fn span_at(
        &self,
        syntax: &TomlSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> ByteSpan;

    /// An element as a row's node cell.
    fn node_cell(
        &self,
        syntax: &TomlSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> NodeId;

    /// A text as a row's text cell: a word of the file.
    fn word(
        &self,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        text: NameText<'_>,
    ) -> Symbol;

    /// The decoded key or its original spelling when no decoding is available.
    fn key_text<'a>(
        &self,
        tree: &TomlSyntax<'a, impl ryo_language::Instruments>,
        at: Position,
    ) -> crate::domain::key_slots::types::KeyText<'a>;

    /// Keeps what the library decoded of the token over `start..end`.
    fn record(&self, decodings: &mut Decodings, start: Offset, end: Offset, text: DecodedSlice<'_>);

    /// Commit the syntax tree and bind the file's reusable side tables.
    fn open<'f>(
        &self,
        writer: &'f mut ryo_language::FileTreeWriter<'_, Self::Instruments>,
        request: &ryo_language::WalkRequest<'f>,
        scratch: &'f mut TomlScratch,
    ) -> TomlFile<'f, Self::Instruments>;
}
