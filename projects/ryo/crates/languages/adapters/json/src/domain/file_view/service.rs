//! Worker service implementing `FileViewServicePort` over a walked JSON file tree.
use super::interface::{FileViewReadServicePort, FileViewServicePort};
use super::types::{
    ByteBounds, DecodedString, DecodedToken, Decodings, ElementText, JsonFile, JsonScratch,
    JsonSyntax, Modelled, TextSliceBounds, ViewPorts,
};
use crate::domain::syntax::types::Kind;
use ryo_language::ByteSpan;
use ryo_language::Count;
use ryo_language::Dictionary;
use ryo_language::Element;
use ryo_language::FileColumns;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NameText;
use ryo_language::NodeId;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::Symbol;
use ryo_language::TextBytes;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax::interface::SyntaxServicePort;

/// Opens the finished syntax tree and resolves its source text and relation cells.
#[derive(Clone, Debug)]
pub(super) struct FileViewService<I, State> {
    /// Measurements for the worker.
    instruments: I,
    /// The worker owns its ports. A file reader borrows only that file's buffers.
    state: State,
}

impl<D: Dictionaries<Instruments = I>, I: Instruments, C> FileViewService<I, ViewPorts<C, D>> {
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

impl<D: Dictionaries<Instruments = I>, I, C> FileViewServicePort
    for FileViewService<I, ViewPorts<C, D>>
where
    I: Instruments,
    C: SyntaxServicePort + Clone + Send + Sync + 'static,
{
    type Instruments = I;
    type Reader<'worker, 'f>
        = FileViewService<&'worker I, &'f mut JsonScratch>
    where
        Self: 'worker;

    fn kind(&self, syntax: &JsonSyntax<'_>, at: Position) -> Kind {
        Kind::from(Element::from((syntax.table, at)).kind)
    }

    fn children<'f>(&self, syntax: &JsonSyntax<'f>, at: Position) -> &'f [Position] {
        Element::from((syntax.table, at)).children
    }

    fn parent(&self, syntax: &JsonSyntax<'_>, at: Position) -> Position {
        Element::from((syntax.table, at)).parent
    }

    fn between<'f>(&self, syntax: &JsonSyntax<'f>, start: Offset, end: Offset) -> ElementText<'f> {
        ElementText(<&str>::from(NameText::from(SymbolText::from((
            syntax.text,
            start,
            end,
        )))))
    }

    fn written<'f>(&self, syntax: &JsonSyntax<'f>, at: Position) -> ElementText<'f> {
        let span = Element::from((syntax.table, at)).span;
        self.between(syntax, span.start, span.end)
    }

    fn decoded<'f>(&self, syntax: &JsonSyntax<'f>, at: Position) -> DecodedToken<'f> {
        let span = Element::from((syntax.table, at)).span;
        let Some(&bounds) = syntax.decodings.places.get(&ByteBounds {
            start: span.start,
            end: span.end,
        }) else {
            return DecodedToken::Unrecorded;
        };
        syntax
            .decodings
            .text
            .0
            .get(usize::from(bounds.from)..usize::from(bounds.to))
            .map_or(DecodedToken::Unrecorded, |text| {
                DecodedToken::Recorded(DecodedString(text))
            })
    }

    fn span_at(&self, syntax: &JsonSyntax<'_>, at: Position) -> ByteSpan {
        Element::from((syntax.table, at)).span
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

impl<'f, I: Instruments> FileViewReadServicePort<'f, I>
    for FileViewService<&I, &'f mut JsonScratch>
{
    fn open(self, table: &'f FileColumns, request: &WalkRequest<'f>) -> JsonFile<'f> {
        let Self {
            instruments,
            state: scratch,
        } = self;
        let _open = instruments.span(PointName::from(concat!(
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
