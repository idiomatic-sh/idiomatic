//! Contract for inspecting a walked Markdown file view, resolving link targets, and interning cells.
use super::types::{
    Decodings, HeadingLevel, JoinedTarget, MarkdownDecodedText, MarkdownFile, MarkdownScratch,
    MarkdownSyntax, MarkerName, RowText, TextSlices,
};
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
use ryo_language::author::types::SourcePath;
use ryo_language::connection::types::WalkRequest;

/// Operations over a walked Markdown file view and its decoded token store.
pub(crate) trait FileViewServicePort: Clone + Send + Sync + 'static {
    /// Instrumentation selected when constructing this view.
    type Instruments: Instruments;

    /// Borrows the worker and its scratch for one file.
    type Reader<'worker, 'f>: FileViewReadServicePort<'f, Self::Instruments>
        + From<(&'worker Self, &'f mut MarkdownScratch)>
    where
        Self: 'worker;

    /// The kind of the element at `at`.
    fn kind(&self, syntax: &MarkdownSyntax<'_>, at: Position) -> Kind;

    /// The elements directly below `at`, in order.
    fn children<'f>(
        &self,
        syntax: &MarkdownSyntax<'f>,
        at: Position,
    ) -> impl Iterator<Item = Position> + use<'f, Self>;

    /// The element `at` is in; the root is its own.
    fn parent(&self, syntax: &MarkdownSyntax<'_>, at: Position) -> Position;

    /// The text between two offsets of the file, as written; empty where invalid.
    fn between<'f>(&self, syntax: &MarkdownSyntax<'f>, start: Offset, end: Offset) -> NameText<'f>;

    /// The text the element `at` spans, as written.
    fn written<'f>(&self, syntax: &MarkdownSyntax<'f>, at: Position) -> NameText<'f>;

    /// What the library decoded of the element `at`.
    fn decoded<'f>(&self, syntax: &MarkdownSyntax<'f>, at: Position) -> MarkdownDecodedText<'f>;

    /// The text the first marker of the construct `at` carries.
    fn named_by<'f>(&self, syntax: &MarkdownSyntax<'f>, at: Position) -> MarkerName<'f>;

    /// Heading depth of `at`, or `NotHeading` when not a heading with a valid depth marker.
    fn level_of(&self, syntax: &MarkdownSyntax<'_>, at: Position) -> HeadingLevel;

    /// Where an element is, as a row's byte span.
    fn span_at(&self, syntax: &MarkdownSyntax<'_>, at: Position) -> ByteSpan;

    /// An element as a row's node cell.
    fn node_cell(&self, syntax: &MarkdownSyntax<'_>, at: Position) -> NodeId;

    /// Interns `text` into the per-file dictionary as a row's symbol cell.
    fn word(&self, words: &mut Dictionary, text: NameText<'_>) -> Symbol;

    /// Records decoded text for the token over `start..end`.
    fn record(&self, decodings: &mut Decodings, start: Offset, end: Offset, text: NameText<'_>);

    /// Resolves `written` relative to `located` into `out`, reusing `joined` and `parts`.
    fn resolve_target(
        &self,
        located: SourcePath<'_>,
        written: NameText<'_>,
        out: &mut RowText,
        joined: &mut JoinedTarget,
        parts: &mut TextSlices,
    );
}

/// Opens one file with the worker and reusable buffers bound at construction.
pub(crate) trait FileViewReadServicePort<'f, I: Instruments> {
    /// Bind the completed syntax tree to the file's reusable side tables.
    fn open(self, table: &'f FileColumns, request: &WalkRequest<'f>) -> MarkdownFile<'f>;
}
