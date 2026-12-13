//! Contract for inspecting a walked Markdown file view, resolving link targets, and interning cells.

use super::types::{
    Decodings, JoinedTarget, MarkdownFile, MarkdownScratch, MarkdownSyntax, RowText, TextSlice,
};
use crate::domain::syntax::types::{Kind, Level};
use ryo_language::{ByteSpan, Dictionary, NameText, NodeId, Offset, Position, SourcePath, Symbol};

/// Operations over a walked Markdown file view and its decoded token store.
pub(crate) trait FileView: RecordDecoded {
    /// Measuring kit used by the provider and its file tree.
    type Instruments: ryo_language::Instruments;

    /// The kind of the element at `at`.
    fn kind(
        &self,
        syntax: &MarkdownSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Kind;

    /// The elements directly below `at`, in order.
    fn children<'f>(
        &self,
        syntax: &MarkdownSyntax<'f, impl ryo_language::Instruments>,
        at: Position,
    ) -> std::iter::Copied<std::slice::Iter<'f, Position>>;

    /// The element `at` is in; the root is its own.
    fn parent(
        &self,
        syntax: &MarkdownSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Position;

    /// The text between two offsets of the file, as written; empty where invalid.
    fn between<'f>(
        &self,
        syntax: &MarkdownSyntax<'f, impl ryo_language::Instruments>,
        start: Offset,
        end: Offset,
    ) -> NameText<'f>;

    /// The text the element `at` spans, as written.
    fn written<'f>(
        &self,
        syntax: &MarkdownSyntax<'f, impl ryo_language::Instruments>,
        at: Position,
    ) -> NameText<'f>;

    /// What the library decoded of the element `at`.
    fn decoded<'f>(
        &self,
        syntax: &MarkdownSyntax<'f, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<NameText<'f>>;

    /// The text the first marker of the construct `at` carries.
    fn named_by<'f>(
        &self,
        syntax: &MarkdownSyntax<'f, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<NameText<'f>>;

    /// Heading depth of `at`, or `None` when not a heading with a valid depth marker.
    fn level_of(
        &self,
        syntax: &MarkdownSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Level>;

    /// Where an element is, as a row's byte span.
    fn span_at(
        &self,
        syntax: &MarkdownSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> ByteSpan;

    /// An element as a row's node cell.
    fn node_cell(
        &self,
        syntax: &MarkdownSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> NodeId;

    /// Interns `text` into the per-file dictionary as a row's symbol cell.
    fn word(
        &self,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        text: NameText<'_>,
    ) -> Symbol;

    /// Resolves `written` relative to `located` into `out`, reusing `joined` and `parts`.
    fn resolve_target(
        &self,
        located: SourcePath<'_>,
        written: NameText<'_>,
        out: &mut RowText,
        joined: &mut JoinedTarget,
        parts: &mut Vec<TextSlice>,
    );
    /// Commit the syntax tree and bind the file's reusable side tables.
    fn open<'f>(
        &self,
        writer: &'f mut ryo_language::FileTreeWriter<'_, Self::Instruments>,
        request: &ryo_language::WalkRequest<'f>,
        scratch: &'f mut MarkdownScratch,
    ) -> MarkdownFile<'f, Self::Instruments>;
}

/// Stores the decoded text attached to syntax tokens.
pub(crate) trait RecordDecoded {
    /// Records decoded text for the token over `start..end`.
    fn record(&self, decodings: &mut Decodings, start: Offset, end: Offset, text: NameText<'_>);
}
