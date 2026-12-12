//! Stateless service implementing `FileView` over a walked JSON file tree.

use super::interface::{FileView, OpenFile};
use super::types::{
    ByteBounds, DecodedString, Decodings, ElementText, FileViews, JsonFile, JsonScratch,
    JsonSyntax, Modelled, TextSliceBounds,
};
use crate::domain::syntax::service::kind_of;
use crate::domain::syntax::types::Kind;
use ryo_language::{
    ByteSpan, Cells as _, CellsService, Count, Dictionary, Intern as _, NodeId, Offset, Position,
    Symbol, TextBytes, TreeRead as _,
};

/// Stateless service providing syntax tree lookups, string decoding lookups, and dictionary interning.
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

    fn kind(&self, syntax: &JsonSyntax<'_>, at: Position) -> Kind {
        kind_of(syntax.table.kind_of(at))
    }

    fn children<'f>(&self, syntax: &JsonSyntax<'f>, at: Position) -> &'f [Position] {
        syntax.table.children_of(at)
    }

    fn parent(&self, syntax: &JsonSyntax<'_>, at: Position) -> Position {
        syntax.table.parent_of(at)
    }

    fn between<'f>(&self, syntax: &JsonSyntax<'f>, start: Offset, end: Offset) -> ElementText<'f> {
        let from = usize::try_from(u32::from(start)).unwrap_or(usize::MAX);
        let to = usize::try_from(u32::from(end)).unwrap_or(usize::MAX);
        let raw: &'f [u8] = syntax.text.into();
        // The bytes of an element that are not valid UTF-8 have no text, which a row takes as an empty name.
        ElementText(raw.get(from..to).map_or(Default::default(), |bytes| {
            std::str::from_utf8(bytes).unwrap_or_default()
        }))
    }

    fn written<'f>(&self, syntax: &JsonSyntax<'f>, at: Position) -> ElementText<'f> {
        let span = syntax.table.span_of(at);
        self.between(syntax, span.start, span.end)
    }

    fn decoded<'f>(&self, syntax: &JsonSyntax<'f>, at: Position) -> Option<DecodedString<'f>> {
        let span = syntax.table.span_of(at);
        let bounds = *syntax.decodings.places.get(&ByteBounds {
            start: span.start,
            end: span.end,
        })?;
        syntax
            .decodings
            .text
            .0
            .get(usize::from(bounds.from)..usize::from(bounds.to))
            .map(DecodedString)
    }

    fn span_at(&self, syntax: &JsonSyntax<'_>, at: Position) -> ByteSpan {
        syntax.table.span_of(at)
    }

    fn node_cell(&self, syntax: &JsonSyntax<'_>, at: Position) -> NodeId {
        CellsService.node_id(syntax.file, at)
    }

    fn word(&self, words: &mut Dictionary, text: ElementText<'_>) -> Symbol {
        let id = words.intern(TextBytes::from(text.0.as_bytes()));
        Symbol::from(u32::from(id))
    }

    fn record(
        &self,
        decodings: &mut Decodings,
        start: Offset,
        end: Offset,
        text: DecodedString<'_>,
    ) {
        let from = Count::from(decodings.text.0.len());
        decodings.text.0.push_str(text.0);
        let to = Count::from(decodings.text.0.len());
        let _: Option<TextSliceBounds> = decodings
            .places
            .insert(ByteBounds { start, end }, TextSliceBounds { from, to });
    }
}

impl<I: ryo_language::Instruments> OpenFile for FileViews<I> {
    fn open<'f>(
        &self,
        writer: &'f mut ryo_language::FileTreeWriter<'_>,
        request: &ryo_language::WalkRequest<'f>,
        scratch: &'f mut JsonScratch,
    ) -> JsonFile<'f> {
        let start = self.instruments.enter(ryo_language::PointName::from(
            crate::types::JsonPoint::WalkFinished,
        ));
        let finished_tree = ryo_language::finished(writer);
        let view = JsonFile {
            syntax: JsonSyntax {
                table: finished_tree,
                text: request.source,
                file: request.file,
                decodings: &scratch.decodings,
            },
            model: &mut scratch.model,
            modelled: Modelled::Waiting,
        };
        self.instruments.leave(start, &[]);
        view
    }
}
