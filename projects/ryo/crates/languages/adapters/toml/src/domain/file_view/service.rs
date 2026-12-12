//! Implementation of `FileView`: reading a walked TOML file's syntax and decoded tokens.

use super::interface::{FileView, OpenFile};
use super::types::{
    DecodedSlice, Decodings, FileViews, Modelled, TextSlice, TomlFile, TomlScratch, TomlSyntax,
    WrittenSlice,
};
use crate::domain::syntax::service::kind_of;
use crate::domain::syntax::types::Kind;
use ryo_language::{
    ByteSpan, Cells as _, CellsService, Count, Dictionary, FileTree, Intern as _, NameText, NodeId,
    Offset, Position, Symbol, TextBytes, TreeRead as _,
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

    fn kind(&self, syntax: &TomlSyntax<'_>, at: Position) -> Kind {
        kind_of(syntax.table.kind_of(at))
    }

    fn children<'f>(
        &self,
        syntax: &TomlSyntax<'f>,
        at: Position,
    ) -> impl Iterator<Item = Position> + use<'f> {
        let table: &'f FileTree = syntax.table;
        table.children_of(at).iter().copied()
    }

    fn parent(&self, syntax: &TomlSyntax<'_>, at: Position) -> Position {
        syntax.table.parent_of(at)
    }

    fn between<'f>(&self, syntax: &TomlSyntax<'f>, start: Offset, end: Offset) -> WrittenSlice<'f> {
        let from = usize::try_from(u32::from(start)).unwrap_or(usize::MAX);
        let to = usize::try_from(u32::from(end)).unwrap_or(usize::MAX);
        let raw: &'f [u8] = syntax.text.into();
        // the bytes of an element that are not text have no text, which a row takes as an empty name: the row keeps its place either way
        WrittenSlice(
            raw.get(from..to)
                .map(|bytes| std::str::from_utf8(bytes).unwrap_or_default())
                .unwrap_or_default(),
        )
    }

    fn written<'f>(&self, syntax: &TomlSyntax<'f>, at: Position) -> WrittenSlice<'f> {
        let span = syntax.table.span_of(at);
        self.between(syntax, span.start, span.end)
    }

    fn decoded<'f>(&self, syntax: &TomlSyntax<'f>, at: Position) -> Option<DecodedSlice<'f>> {
        let span = syntax.table.span_of(at);
        let slice = *syntax.decodings.places.get(&span)?;
        syntax
            .decodings
            .text
            .0
            .get(usize::from(slice.start)..usize::from(slice.end))
            .map(DecodedSlice)
    }

    fn span_at(&self, syntax: &TomlSyntax<'_>, at: Position) -> ByteSpan {
        syntax.table.span_of(at)
    }

    fn node_cell(&self, syntax: &TomlSyntax<'_>, at: Position) -> NodeId {
        CellsService.node_id(syntax.file, at)
    }

    fn word(&self, words: &mut Dictionary, text: NameText<'_>) -> Symbol {
        let raw: &str = text.into();
        let id = words.intern(TextBytes::from(raw.as_bytes()));
        Symbol::from(u32::from(id))
    }

    fn record(
        &self,
        decodings: &mut Decodings,
        start: Offset,
        end: Offset,
        text: DecodedSlice<'_>,
    ) {
        let from = Count::from(decodings.text.0.len());
        decodings.text.0.push_str(text.0);
        let to = Count::from(decodings.text.0.len());
        let _: Option<TextSlice> = decodings.places.insert(
            ByteSpan { start, end },
            TextSlice {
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
        scratch: &'f mut TomlScratch,
    ) -> TomlFile<'f> {
        let start = self.instruments.enter(ryo_language::PointName::from(
            crate::types::TomlPoint::WalkFinished,
        ));
        let finished_tree = ryo_language::finished(writer);
        let view = TomlFile {
            syntax: TomlSyntax {
                table: finished_tree,
                text: request.source,
                file: request.file,
                decodings: &scratch.decodings,
            },
            model: &mut scratch.model,
            line_starts: &mut scratch.line_starts,
            modelled: Modelled::Waiting,
        };
        self.instruments.leave(start, &[]);
        view
    }
}
