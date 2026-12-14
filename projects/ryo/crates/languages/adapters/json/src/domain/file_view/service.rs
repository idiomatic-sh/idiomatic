//! Worker service implementing `FileViewServicePort` over a walked JSON file tree.

use super::interface::FileViewServicePort;
use super::types::{
    ByteBounds, DecodedString, Decodings, ElementText, JsonFile, JsonScratch, JsonSyntax, Modelled,
    TextSliceBounds,
};
use crate::domain::syntax::service::kind_of;
use crate::domain::syntax::types::Kind;
use ryo_language::{
    ByteSpan, Count, Dictionary, Intern as _, NodeId, Offset, Position, Symbol, TextBytes,
    TreeRead as _,
};

/// Opens the finished syntax tree and resolves its source text and relation cells.
#[derive(Clone, Debug)]
pub(super) struct FileViewService<I, C> {
    /// Measurements for the worker.
    instruments: I,
    /// Node identity encoding for relation rows.
    cells: C,
}

impl<I: ryo_language::Instruments, C> FileViewService<I, C> {
    /// Bind the collaborators selected by the provider.
    pub(super) const fn new(instruments: I, cells: C) -> Self {
        Self { instruments, cells }
    }
}

impl<I, C> FileViewServicePort<I> for FileViewService<I, C>
where
    I: ryo_language::Instruments,
    C: ryo_language::Cells + Clone + Send + Sync + 'static,
{
    fn kind(&self, syntax: &JsonSyntax<'_, I>, at: Position) -> Kind {
        kind_of(syntax.table.kind_of(at))
    }

    fn children<'f>(&self, syntax: &JsonSyntax<'f, I>, at: Position) -> &'f [Position] {
        syntax.table.children_of(at)
    }

    fn parent(&self, syntax: &JsonSyntax<'_, I>, at: Position) -> Position {
        syntax.table.parent_of(at)
    }

    fn between<'f>(
        &self,
        syntax: &JsonSyntax<'f, I>,
        start: Offset,
        end: Offset,
    ) -> ElementText<'f> {
        ElementText(<&str>::from(syntax.text.row_text(start, end)))
    }

    fn written<'f>(&self, syntax: &JsonSyntax<'f, I>, at: Position) -> ElementText<'f> {
        let span = syntax.table.span_of(at);
        self.between(syntax, span.start, span.end)
    }

    fn decoded<'f>(&self, syntax: &JsonSyntax<'f, I>, at: Position) -> Option<DecodedString<'f>> {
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

    fn span_at(&self, syntax: &JsonSyntax<'_, I>, at: Position) -> ByteSpan {
        syntax.table.span_of(at)
    }

    fn node_cell(&self, syntax: &JsonSyntax<'_, I>, at: Position) -> NodeId {
        self.cells.node_id(syntax.file, at)
    }

    fn word(&self, words: &mut Dictionary<I>, text: ElementText<'_>) -> Symbol {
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
        &self,
        table: &'f ryo_language::FileTree<I>,
        request: &ryo_language::WalkRequest<'f>,
        scratch: &'f mut JsonScratch,
    ) -> JsonFile<'f, I> {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(FileViewService.open)
            )));
        let view = JsonFile {
            syntax: JsonSyntax {
                table,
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
