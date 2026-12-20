//! Contract for reading a walked TOML file tree, decoding spans, and interning words.
use super::types::{
    DecodedSlice, DecodedToken, Decodings, TomlFile, TomlScratch, TomlSyntax, WrittenSlice,
};
use crate::domain::key_slots::types::KeyText;
use crate::domain::syntax::types::Kind;
use ryo_language::ByteSpan;
use ryo_language::Dictionary;
use ryo_language::FileColumns;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::NodeId;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::Symbol;
use ryo_language::connection::types::WalkRequest;

/// Operations over a walked TOML file view.
pub(crate) trait FileViewServicePort: Clone + Send + Sync + 'static {
    /// Instrumentation selected when constructing this view.
    type Instruments: Instruments;

    /// Borrows the worker and its scratch for one file.
    type Reader<'worker, 'f>: FileViewReadServicePort<'f, Self::Instruments>
        + From<(&'worker Self, &'f mut TomlScratch)>
    where
        Self: 'worker;

    /// The text of the key the part at `at` says: a bare key is itself, a quoted one is what the library decoded.
    fn key_text<'a>(&self, tree: &TomlSyntax<'a>, at: Position) -> KeyText<'a>;

    /// The kind of the element `at`.
    fn kind(&self, syntax: &TomlSyntax<'_>, at: Position) -> Kind;

    /// The elements directly below `at`, in order.
    fn children<'f>(&self, syntax: &TomlSyntax<'f>, at: Position) -> &'f [Position];

    /// The element `at` is in; the root is its own.
    fn parent(&self, syntax: &TomlSyntax<'_>, at: Position) -> Position;

    /// The text between two offsets of the file, as it is written; empty where the offsets are no text of the file.
    fn between<'f>(&self, syntax: &TomlSyntax<'f>, start: Offset, end: Offset) -> WrittenSlice<'f>;

    /// The text the element `at` spans, as it is written.
    fn written<'f>(&self, syntax: &TomlSyntax<'f>, at: Position) -> WrittenSlice<'f>;

    /// What the library decoded of the token `at`; nothing for a token it did not decode, or refused.
    fn decoded<'f>(&self, syntax: &TomlSyntax<'f>, at: Position) -> DecodedToken<'f>;

    /// Where an element is, as a row's span.
    fn span_at(&self, syntax: &TomlSyntax<'_>, at: Position) -> ByteSpan;

    /// An element as a row's node cell.
    fn node_cell(&self, syntax: &TomlSyntax<'_>, at: Position) -> NodeId;

    /// A text as a row's text cell: a word of the file.
    fn word(&self, words: &mut Dictionary, text: NameText<'_>) -> Symbol;

    /// Keeps what the library decoded of the token over `start..end`.
    fn record(&self, decodings: &mut Decodings, start: Offset, end: Offset, text: DecodedSlice<'_>);
}

/// Opens one file with the worker and reusable buffers bound at construction.
pub(crate) trait FileViewReadServicePort<'f, I: Instruments> {
    /// Bind the completed syntax tree and decoded tokens to the file's reusable side tables.
    fn open(
        self,
        table: &'f FileColumns,
        decodings: &'f Decodings,
        request: &WalkRequest<'f>,
    ) -> TomlFile<'f>;
}
