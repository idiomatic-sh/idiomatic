//! Contract for reading a walked CSS file's syntax tree, decoded tokens, spans, and words.
use super::types::{CssFile, CssScratch, DecodedToken, Decodings, Syntax};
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

/// Operations over a walked CSS file view and its decoded token side-table.
pub(crate) trait FileViewServicePort: Send + Sync + 'static {
    /// Instrumentation selected when constructing this view.
    type Instruments: Instruments;

    /// Borrows the worker and its scratch for one file.
    type Reader<'worker, 'f>: FileViewReadServicePort<'f, Self::Instruments>
        + From<(&'worker Self, &'f mut CssScratch)>
    where
        Self: 'worker;

    /// Returns the grammar kind of the element at `at`.
    fn kind(&self, syntax: &Syntax<'_>, at: Position) -> Kind;

    /// Borrows the direct child positions of `at` in source order.
    fn children<'f>(&self, syntax: &Syntax<'f>, at: Position) -> &'f [Position];

    /// Returns the parent position of `at`; the root is its own parent.
    fn parent(&self, syntax: &Syntax<'_>, at: Position) -> Position;

    /// Returns the UTF-8 source slice between `start` and `end`, or empty when unreadable.
    fn between<'f>(&self, syntax: &Syntax<'f>, start: Offset, end: Offset) -> NameText<'f>;

    /// Returns the UTF-8 source text spanned by `at`.
    fn written<'f>(&self, syntax: &Syntax<'f>, at: Position) -> NameText<'f>;

    /// Returns what the parser decoded of the token at `at`, if recorded.
    fn decoded<'f>(&self, syntax: &Syntax<'f>, at: Position) -> DecodedToken<'f>;

    /// Returns the byte span of `at`.
    fn span_at(&self, syntax: &Syntax<'_>, at: Position) -> ByteSpan;

    /// Returns the encoded `NodeId` of `at`.
    fn node_cell(&self, syntax: &Syntax<'_>, at: Position) -> NodeId;

    /// Interns `text` into the per-file dictionary `words` and returns its `Symbol`.
    fn word(&self, words: &mut Dictionary, text: NameText<'_>) -> Symbol;

    /// Records the decoded `text` for the token spanning `start..end` in `decodings`.
    fn record(&self, decodings: &mut Decodings, start: Offset, end: Offset, text: NameText<'_>);
}

/// Opens one file with the worker and reusable buffers bound at construction.
pub(crate) trait FileViewReadServicePort<'f, I: Instruments> {
    /// Bind the completed syntax tree and decoded tokens to the file's reusable side tables.
    fn open(
        self,
        table: &'f FileColumns,
        decodings: &'f Decodings,
        request: &WalkRequest<'f>,
    ) -> CssFile<'f>;
}
