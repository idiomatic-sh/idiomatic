//! Contract for inspecting a walked JSON file's syntax tree, source text, and decoded strings.
use super::types::{
    DecodedString, DecodedToken, Decodings, ElementText, JsonFile, JsonScratch, JsonSyntax,
};
use crate::domain::syntax::types::Kind;
use ryo_language::ByteSpan;
use ryo_language::Dictionary;
use ryo_language::FileColumns;
use ryo_language::Instruments;
use ryo_language::NodeId;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::Symbol;
use ryo_language::connection::types::WalkRequest;

/// Operations over a walked JSON file view.
pub(crate) trait FileViewServicePort: Clone + Send + Sync + 'static {
    /// Instrumentation selected when constructing this view.
    type Instruments: Instruments;

    /// Borrows the worker and its scratch for one file.
    type Reader<'worker, 'f>: FileViewReadServicePort<'f, Self::Instruments>
        + From<(&'worker Self, &'f mut JsonScratch)>
    where
        Self: 'worker;

    /// The kind of the element `at`.
    fn kind(&self, syntax: &JsonSyntax<'_>, at: Position) -> Kind;

    /// The elements directly below `at`, in order.
    fn children<'f>(&self, syntax: &JsonSyntax<'f>, at: Position) -> &'f [Position];

    /// The element `at` is in; the root is its own.
    fn parent(&self, syntax: &JsonSyntax<'_>, at: Position) -> Position;

    /// The text between two offsets of the file, as it is written; empty where invalid.
    fn between<'f>(&self, syntax: &JsonSyntax<'f>, start: Offset, end: Offset) -> ElementText<'f>;

    /// The text the element `at` spans, as it is written.
    fn written<'f>(&self, syntax: &JsonSyntax<'f>, at: Position) -> ElementText<'f>;

    /// What the library decoded of the token `at`; nothing for a token it did not decode.
    fn decoded<'f>(&self, syntax: &JsonSyntax<'f>, at: Position) -> DecodedToken<'f>;

    /// Where an element is, as a row's byte span.
    fn span_at(&self, syntax: &JsonSyntax<'_>, at: Position) -> ByteSpan;

    /// An element as a row's node cell.
    fn node_cell(&self, syntax: &JsonSyntax<'_>, at: Position) -> NodeId;

    /// Interns `text` into the per-file dictionary `words` and returns its `Symbol`.
    fn word(&self, words: &mut Dictionary, text: ElementText<'_>) -> Symbol;

    /// Records decoded string `text` for the token spanning `start..end`.
    fn record(
        &self,
        decodings: &mut Decodings,
        start: Offset,
        end: Offset,
        text: DecodedString<'_>,
    );
}

/// Opens one file with the worker and reusable buffers bound at construction.
pub(crate) trait FileViewReadServicePort<'f, I: Instruments> {
    /// Bind the completed syntax tree to the file's reusable side tables.
    fn open(self, table: &'f FileColumns, request: &WalkRequest<'f>) -> JsonFile<'f>;
}
