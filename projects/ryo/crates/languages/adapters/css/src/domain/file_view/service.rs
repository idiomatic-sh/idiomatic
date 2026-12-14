//! Implementation of `FileViewServicePort` over a walked CSS file's `FileTree` and `Decodings`.

use super::interface::FileViewServicePort;
use super::types::{CssFile, CssScratch, Decodings, Syntax, TextIndex, TextRange};
use crate::domain::syntax::service::kind_of;
use crate::domain::syntax::types::Kind;
use ryo_language::{
    ByteSpan, Dictionary, FileId, Intern as _, NameText, NodeId, Offset, Position, Symbol,
    TextBytes, TreeRead as _,
};

/// Read walked files using the worker's node codec and measuring kit.
#[derive(Clone, Debug)]
pub(super) struct FileViewService<I, C> {
    /// Measures file completion.
    instruments: I,
    /// Encodes file-local positions as node identifiers.
    node_id: C,
}

impl<I: ryo_language::Instruments, C> FileViewService<I, C> {
    /// Keep the selected dependencies across files.
    pub(super) const fn new(instruments: I, node_id: C) -> Self {
        Self {
            instruments,
            node_id,
        }
    }
}

impl<I: ryo_language::Instruments, C: Fn(FileId, Position) -> NodeId + Send + Sync + 'static>
    FileViewServicePort<I> for FileViewService<I, C>
{
    fn kind(&self, syntax: &Syntax<'_, I>, at: Position) -> Kind {
        kind_of(syntax.table.kind_of(at))
    }

    fn children<'f>(&self, syntax: &Syntax<'f, I>, at: Position) -> &'f [Position] {
        syntax.table.children_of(at)
    }

    fn parent(&self, syntax: &Syntax<'_, I>, at: Position) -> Position {
        syntax.table.parent_of(at)
    }

    fn between<'f>(&self, syntax: &Syntax<'f, I>, start: Offset, end: Offset) -> NameText<'f> {
        syntax.text.row_text(start, end)
    }

    fn written<'f>(&self, syntax: &Syntax<'f, I>, at: Position) -> NameText<'f> {
        let span = syntax.table.span_of(at);
        self.between(syntax, span.start, span.end)
    }

    fn decoded<'f>(&self, syntax: &Syntax<'f, I>, at: Position) -> Option<NameText<'f>> {
        let span = syntax.table.span_of(at);
        let range = *syntax.decodings.places.get(&span)?;
        syntax
            .decodings
            .text
            .0
            .get(range.start.0..range.end.0)
            .map(NameText::from)
    }

    fn span_at(&self, syntax: &Syntax<'_, I>, at: Position) -> ByteSpan {
        syntax.table.span_of(at)
    }

    fn node_cell(&self, syntax: &Syntax<'_, I>, at: Position) -> NodeId {
        (self.node_id)(syntax.file, at)
    }

    fn word(&self, words: &mut Dictionary<I>, text: NameText<'_>) -> Symbol {
        let raw: &str = text.into();
        Symbol::from(u32::from(words.intern(TextBytes::from(raw.as_bytes()))))
    }

    fn record(&self, decodings: &mut Decodings, start: Offset, end: Offset, text: NameText<'_>) {
        let from = TextIndex(decodings.text.0.len());
        decodings.text.0.push_str(<&str>::from(text));
        let to = TextIndex(decodings.text.0.len());
        let _: Option<TextRange> = decodings.places.insert(
            ByteSpan { start, end },
            TextRange {
                start: from,
                end: to,
            },
        );
    }

    fn open<'f>(
        &self,
        table: &'f ryo_language::FileTree<I>,
        request: &ryo_language::WalkRequest<'f>,
        scratch: &'f mut CssScratch,
    ) -> CssFile<'f, I> {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(FileViewService.open)
            )));
        let view = CssFile {
            syntax: Syntax {
                table,
                text: request.source,
                file: request.file,
                decodings: &scratch.decodings,
            },
            line_starts: &mut scratch.line_starts,
        };
        self.instruments.leave(start, &[]);
        view
    }
}
