//! Service implementing `FileView` over a walked JSON file tree.

use super::interface::FileView;
use super::types::{
    ByteBounds, DecodedString, Decodings, ElementText, JsonFile, JsonScratch, JsonSyntax, Modelled,
    TextSliceBounds,
};
use crate::domain::syntax::service::kind_of;
use crate::domain::syntax::types::Kind;
use ryo_language::{
    ByteSpan, Cells, Count, Dictionary, Intern as _, NodeId, Offset, Position, Symbol, TextBytes,
    TreeRead as _,
};

/// Opens files and reads syntax with the provider's cell encoding.
#[derive(Clone, Debug)]
pub(crate) struct FileViewService<C, I> {
    /// Node identifier encoding.
    cells: C,
    /// Measures file completion.
    instruments: I,
}

impl<C: Cells, I: ryo_language::Instruments> FileViewService<C, I> {
    /// Bind the provider's cells and kit before the first walk.
    pub(crate) const fn new(cells: C, instruments: I) -> Self {
        Self { cells, instruments }
    }
}

impl<C: Cells, I: ryo_language::Instruments> FileView for FileViewService<C, I> {
    type Instruments = I;
    fn kind(&self, syntax: &JsonSyntax<'_, impl ryo_language::Instruments>, at: Position) -> Kind {
        kind_of(syntax.table.kind_of(at))
    }

    fn children<'f>(
        &self,
        syntax: &JsonSyntax<'f, impl ryo_language::Instruments>,
        at: Position,
    ) -> &'f [Position] {
        syntax.table.children_of(at)
    }

    fn parent(
        &self,
        syntax: &JsonSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Position {
        syntax.table.parent_of(at)
    }

    fn between<'f>(
        &self,
        syntax: &JsonSyntax<'f, impl ryo_language::Instruments>,
        start: Offset,
        end: Offset,
    ) -> ElementText<'f> {
        ElementText(<&str>::from(syntax.text.row_text(start, end)))
    }

    fn written<'f>(
        &self,
        syntax: &JsonSyntax<'f, impl ryo_language::Instruments>,
        at: Position,
    ) -> ElementText<'f> {
        let span = syntax.table.span_of(at);
        self.between(syntax, span.start, span.end)
    }

    fn decoded<'f>(
        &self,
        syntax: &JsonSyntax<'f, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<DecodedString<'f>> {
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

    fn span_at(
        &self,
        syntax: &JsonSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> ByteSpan {
        syntax.table.span_of(at)
    }

    fn node_cell(
        &self,
        syntax: &JsonSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> NodeId {
        self.cells.node_id(syntax.file, at)
    }

    fn word(
        &self,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        text: ElementText<'_>,
    ) -> Symbol {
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

    fn open<'f>(
        &'f self,
        writer: &'f mut ryo_language::FileTreeWriter<'_, I>,
        request: &ryo_language::WalkRequest<'f>,
        scratch: &'f mut JsonScratch,
    ) -> JsonFile<'f, I> {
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
