//! Contract for reading a walked CSS file's syntax tree, decoded tokens, spans, and words.

use super::types::{CssFile, CssScratch, Decodings, Syntax};
use crate::domain::syntax::types::Kind;
use ryo_language::{ByteSpan, Dictionary, NameText, NodeId, Offset, Position, Symbol};

/// Operations over a walked CSS file view and its decoded token side-table.
pub(crate) trait FileViewServicePort<I: ryo_language::Instruments>:
    Send + Sync + 'static
{
    /// Returns the grammar kind of the element at `at`.
    fn kind(&self, syntax: &Syntax<'_, I>, at: Position) -> Kind;

    /// Borrows the direct child positions of `at` in source order.
    fn children<'f>(&self, syntax: &Syntax<'f, I>, at: Position) -> &'f [Position];

    /// Returns the parent position of `at`; the root is its own parent.
    fn parent(&self, syntax: &Syntax<'_, I>, at: Position) -> Position;

    /// Returns the UTF-8 source slice between `start` and `end`, or empty when unreadable.
    fn between<'f>(&self, syntax: &Syntax<'f, I>, start: Offset, end: Offset) -> NameText<'f>;

    /// Returns the UTF-8 source text spanned by `at`.
    fn written<'f>(&self, syntax: &Syntax<'f, I>, at: Position) -> NameText<'f>;

    /// Returns what the parser decoded of the token at `at`, if recorded.
    fn decoded<'f>(&self, syntax: &Syntax<'f, I>, at: Position) -> Option<NameText<'f>>;

    /// Returns the byte span of `at`.
    fn span_at(&self, syntax: &Syntax<'_, I>, at: Position) -> ByteSpan;

    /// Returns the encoded `NodeId` of `at`.
    fn node_cell(&self, syntax: &Syntax<'_, I>, at: Position) -> NodeId;

    /// Interns `text` into the per-file dictionary `words` and returns its `Symbol`.
    fn word(&self, words: &mut Dictionary<I>, text: NameText<'_>) -> Symbol;

    /// Records the decoded `text` for the token spanning `start..end` in `decodings`.
    fn record(&self, decodings: &mut Decodings, start: Offset, end: Offset, text: NameText<'_>);

    /// Commit the syntax tree and bind the file's reusable side tables.
    fn open<'f>(
        &self,
        writer: &'f mut ryo_language::FileTreeWriter<'_, I>,
        request: &ryo_language::WalkRequest<'f>,
        scratch: &'f mut CssScratch,
    ) -> CssFile<'f, I>;
}
