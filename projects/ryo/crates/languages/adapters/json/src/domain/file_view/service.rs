//! Worker service implementing `FileViewServicePort` over a walked JSON file tree.

use super::interface::{FileViewReadServicePort, FileViewServicePort};
use super::types::ViewPorts;
use super::types::{
    ByteBounds, DecodedString, Decodings, ElementText, JsonFile, JsonScratch, JsonSyntax, Modelled,
    TextSliceBounds,
};
use crate::domain::syntax::types::Kind;
use ryo_language::{ByteSpan, Count, Dictionary, NodeId, Offset, Position, Symbol, TextBytes};

/// Opens the finished syntax tree and resolves its source text and relation cells.
#[derive(Clone, Debug)]
pub(super) struct FileViewService<I, State> {
    /// Measurements for the worker.
    instruments: I,
    /// The worker owns its ports. A file reader borrows only that file's buffers.
    state: State,
}

impl<D: ryo_language::Dictionaries<Instruments = I>, I: ryo_language::Instruments, C>
    FileViewService<I, ViewPorts<C, D>>
{
    /// Bind the collaborators selected by the provider.
    pub(super) const fn new(instruments: I, dictionaries: D, grammar: C) -> Self {
        Self {
            instruments,
            state: ViewPorts {
                dictionaries,
                grammar,
            },
        }
    }
}

impl<D: ryo_language::Dictionaries<Instruments = I>, I, C> FileViewServicePort
    for FileViewService<I, ViewPorts<C, D>>
where
    I: ryo_language::Instruments,
    C: ryo_language::walk::interface::SyntaxServicePort + Clone + Send + Sync + 'static,
{
    type Instruments = I;
    type Reader<'worker, 'f>
        = FileViewService<&'worker I, &'f mut JsonScratch>
    where
        Self: 'worker;

    fn kind(&self, syntax: &JsonSyntax<'_>, at: Position) -> Kind {
        Kind::from(ryo_language::Element::from((syntax.table, at)).kind)
    }

    fn children<'f>(&self, syntax: &JsonSyntax<'f>, at: Position) -> &'f [Position] {
        ryo_language::Element::from((syntax.table, at)).children
    }

    fn parent(&self, syntax: &JsonSyntax<'_>, at: Position) -> Position {
        ryo_language::Element::from((syntax.table, at)).parent
    }

    fn between<'f>(&self, syntax: &JsonSyntax<'f>, start: Offset, end: Offset) -> ElementText<'f> {
        ElementText(<&str>::from(syntax.text.row_text(start, end)))
    }

    fn written<'f>(&self, syntax: &JsonSyntax<'f>, at: Position) -> ElementText<'f> {
        let span = ryo_language::Element::from((syntax.table, at)).span;
        self.between(syntax, span.start, span.end)
    }

    fn decoded<'f>(&self, syntax: &JsonSyntax<'f>, at: Position) -> Option<DecodedString<'f>> {
        let span = ryo_language::Element::from((syntax.table, at)).span;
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
        ryo_language::Element::from((syntax.table, at)).span
    }

    fn node_cell(&self, syntax: &JsonSyntax<'_>, at: Position) -> NodeId {
        self.state.grammar.node(syntax.file, at)
    }

    fn word(&self, words: &mut Dictionary, text: ElementText<'_>) -> Symbol {
        let id = self
            .state
            .dictionaries
            .intern(words, TextBytes::from(text.0.as_bytes()));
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

impl<'worker, 'f, I, D, C>
    From<(
        &'worker FileViewService<I, ViewPorts<C, D>>,
        &'f mut JsonScratch,
    )> for FileViewService<&'worker I, &'f mut JsonScratch>
{
    fn from(
        (worker, scratch): (
            &'worker FileViewService<I, ViewPorts<C, D>>,
            &'f mut JsonScratch,
        ),
    ) -> Self {
        Self {
            instruments: &worker.instruments,
            state: scratch,
        }
    }
}

impl<'f, I: ryo_language::Instruments> FileViewReadServicePort<'f, I>
    for FileViewService<&I, &'f mut JsonScratch>
{
    fn open(
        self,
        table: &'f ryo_language::FileColumns,
        request: &ryo_language::WalkRequest<'f>,
    ) -> JsonFile<'f> {
        let Self {
            instruments,
            state: scratch,
        } = self;
        let _open = instruments.span(ryo_language::PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(FileViewService.open)
        )));
        JsonFile {
            syntax: JsonSyntax {
                table,
                text: request.source,
                file: request.file,
                decodings: &scratch.parser.decodings,
            },
            model: &mut scratch.model,
            modelled: Modelled::Waiting,
        }
    }
}
