//! Implementation of `FileView` over a walked CSS file's `FileTree` and `Decodings`.

use super::interface::{FileView, OpenFile};
use super::types::{CssFile, CssScratch, Decodings, FileViews, Syntax, TextIndex, TextRange};
use crate::domain::syntax::service::kind_of;
use crate::domain::syntax::types::Kind;
use ryo_language::{
    ByteSpan, Cells as _, CellsService, Dictionary, Intern as _, NameText, NodeId, Offset,
    Position, Symbol, TextBytes, TreeRead as _,
};

/// Stateless service implementing `FileView`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FileViewService;

impl FileView for FileViewService {
    type Opener<I: ryo_language::Instruments> = FileViews<I>;

    fn opener<I>(&self, instruments: I) -> Self::Opener<I>
    where
        I: ryo_language::Instruments,
    {
        FileViews { instruments }
    }

    fn kind(&self, syntax: &Syntax<'_>, at: Position) -> Kind {
        kind_of(syntax.table.kind_of(at))
    }

    fn children<'f>(
        &self,
        syntax: &Syntax<'f>,
        at: Position,
    ) -> impl Iterator<Item = Position> + use<'f> {
        syntax.table.children_of(at).iter().copied()
    }

    fn parent(&self, syntax: &Syntax<'_>, at: Position) -> Position {
        syntax.table.parent_of(at)
    }

    fn between<'f>(&self, syntax: &Syntax<'f>, start: Offset, end: Offset) -> NameText<'f> {
        let from = usize::try_from(u32::from(start)).unwrap_or(usize::MAX);
        let to = usize::try_from(u32::from(end)).unwrap_or(usize::MAX);
        let raw: &'f [u8] = syntax.text.into();
        let slice = raw
            .get(from..to)
            .map(|bytes| std::str::from_utf8(bytes).unwrap_or_default())
            .unwrap_or_default();
        NameText::from(slice)
    }

    fn written<'f>(&self, syntax: &Syntax<'f>, at: Position) -> NameText<'f> {
        let span = syntax.table.span_of(at);
        self.between(syntax, span.start, span.end)
    }

    fn decoded<'f>(&self, syntax: &Syntax<'f>, at: Position) -> Option<NameText<'f>> {
        let span = syntax.table.span_of(at);
        let range = *syntax.decodings.places.get(&span)?;
        syntax
            .decodings
            .text
            .0
            .get(range.start.0..range.end.0)
            .map(NameText::from)
    }

    fn span_at(&self, syntax: &Syntax<'_>, at: Position) -> ByteSpan {
        syntax.table.span_of(at)
    }

    fn node_cell(&self, syntax: &Syntax<'_>, at: Position) -> NodeId {
        CellsService.node_id(syntax.file, at)
    }

    fn word(&self, words: &mut Dictionary, text: NameText<'_>) -> Symbol {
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

impl<I: ryo_language::Instruments> OpenFile for FileViews<I> {
    fn open<'f>(
        &self,
        writer: &'f mut ryo_language::FileTreeWriter<'_>,
        request: &ryo_language::WalkRequest<'f>,
        scratch: &'f mut CssScratch,
    ) -> CssFile<'f> {
        let start = self.instruments.enter(ryo_language::PointName::from(
            crate::types::CssPoint::WalkFinished,
        ));
        let finished_tree = ryo_language::finished(writer);
        let view = CssFile {
            syntax: Syntax {
                table: finished_tree,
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
