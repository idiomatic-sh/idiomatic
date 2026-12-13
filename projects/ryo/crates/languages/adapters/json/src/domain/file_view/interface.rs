//! Contract for inspecting a walked JSON file's syntax tree, source text, and decoded strings.

use super::types::{DecodedString, Decodings, ElementText, JsonFile, JsonScratch, JsonSyntax};
use crate::domain::syntax::types::Kind;
use ryo_language::{ByteSpan, Dictionary, NodeId, Offset, Position, Symbol};

/// Operations over a walked JSON file view.
pub(crate) trait FileView {
    /// Instrument type of the file tree owned by the walk.
    type Instruments: ryo_language::Instruments;

    /// The kind of the element `at`.
    fn kind(&self, syntax: &JsonSyntax<'_, impl ryo_language::Instruments>, at: Position) -> Kind;

    /// The elements directly below `at`, in order.
    fn children<'f>(
        &self,
        syntax: &JsonSyntax<'f, impl ryo_language::Instruments>,
        at: Position,
    ) -> &'f [Position];

    /// The element `at` is in; the root is its own.
    fn parent(
        &self,
        syntax: &JsonSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Position;

    /// The text between two offsets of the file, as it is written; empty where invalid.
    fn between<'f>(
        &self,
        syntax: &JsonSyntax<'f, impl ryo_language::Instruments>,
        start: Offset,
        end: Offset,
    ) -> ElementText<'f>;

    /// The text the element `at` spans, as it is written.
    fn written<'f>(
        &self,
        syntax: &JsonSyntax<'f, impl ryo_language::Instruments>,
        at: Position,
    ) -> ElementText<'f>;

    /// What the library decoded of the token `at`; nothing for a token it did not decode.
    fn decoded<'f>(
        &self,
        syntax: &JsonSyntax<'f, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<DecodedString<'f>>;

    /// Where an element is, as a row's byte span.
    fn span_at(
        &self,
        syntax: &JsonSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> ByteSpan;

    /// An element as a row's node cell.
    fn node_cell(
        &self,
        syntax: &JsonSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> NodeId;

    /// Interns `text` into the per-file dictionary `words` and returns its `Symbol`.
    fn word(
        &self,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        text: ElementText<'_>,
    ) -> Symbol;

    /// Records decoded string `text` for the token spanning `start..end`.
    fn record(
        &self,
        decodings: &mut Decodings,
        start: Offset,
        end: Offset,
        text: DecodedString<'_>,
    );

    /// Commit the syntax tree and bind the file's reusable side tables.
    fn open<'f>(
        &'f self,
        writer: &'f mut ryo_language::FileTreeWriter<'_, Self::Instruments>,
        request: &ryo_language::WalkRequest<'f>,
        scratch: &'f mut JsonScratch,
    ) -> JsonFile<'f, Self::Instruments>;
}
