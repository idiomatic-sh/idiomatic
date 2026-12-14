//! Implementation of `FileViewServicePort` over a walked CSS file's `FileTree` and `Decodings`.

use super::interface::{FileViewReadServicePort, FileViewServicePort};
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
    type Reader<'worker, 'f>
        = FileViewReadService<'worker, 'f, Self>
    where
        Self: 'worker;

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
}

/// A single borrow of the file view worker and its reusable buffers.
#[derive(Debug)]
pub(super) struct FileViewReadService<'worker, 'f, V> {
    /// Worker selected by the provider.
    worker: &'worker V,
    /// Storage for this file.
    scratch: &'f mut CssScratch,
}

impl<'worker, 'f, V> From<(&'worker V, &'f mut CssScratch)>
    for FileViewReadService<'worker, 'f, V>
{
    fn from((worker, scratch): (&'worker V, &'f mut CssScratch)) -> Self {
        Self { worker, scratch }
    }
}

impl<'f, I, C> FileViewReadServicePort<'f, I> for FileViewReadService<'_, 'f, FileViewService<I, C>>
where
    I: ryo_language::Instruments,
{
    fn open(
        self,
        table: &'f ryo_language::FileTree<I>,
        request: &ryo_language::WalkRequest<'f>,
    ) -> CssFile<'f, I> {
        let Self { worker, scratch } = self;
        let _open = worker
            .instruments
            .span(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(FileViewService.open)
            )));
        CssFile {
            syntax: Syntax {
                table,
                text: request.source,
                file: request.file,
                decodings: &scratch.parser.decodings,
            },
            line_starts: &mut scratch.line_starts,
        }
    }
}
