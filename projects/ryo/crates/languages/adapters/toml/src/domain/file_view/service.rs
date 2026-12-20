//! Implementation of `FileView`: reading a walked TOML file's syntax and decoded tokens.
use super::interface::{FileViewReadServicePort, FileViewServicePort};
use super::types::{
    DecodedSlice, DecodedToken, Decodings, Modelled, ParserScratch, TextSlice, TomlFile,
    TomlScratch, TomlSyntax, ViewPorts, WrittenSlice,
};
use crate::domain::key_slots::types::KeyText;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::ByteSpan;
use ryo_language::CellsServicePort as Cells;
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
    pub(super) const fn new(instruments: I, dictionaries: D, cells: C) -> Self {
        Self {
            instruments,
            state: ViewPorts {
                dictionaries,
                cells,
            },
        }
    }
}

impl<D: Dictionaries<Instruments = I>, I, C> FileViewServicePort
    for FileViewService<I, ViewPorts<C, D>>
where
    I: Instruments,
    C: Cells + Clone + Send + Sync + 'static,
{
    type Instruments = I;
    type Reader<'worker, 'f>
        = FileViewService<&'worker I, &'f mut TomlScratch>
    where
        Self: 'worker;

    fn key_text<'a>(&self, tree: &TomlSyntax<'a>, at: Position) -> KeyText<'a> {
        KeyText(if self.kind(tree, at) == Kind::Token(Token::UnquotedKey) {
            self.written(tree, at).0
        } else {
            match self.decoded(tree, at) {
                DecodedToken::Recorded(slice) => slice.0,
                DecodedToken::Unrecorded => self.written(tree, at).0,
            }
        })
    }

    fn kind(&self, syntax: &TomlSyntax<'_>, at: Position) -> Kind {
        syntax_types::kind_of(Element::from((syntax.table, at)).kind)
    }

    fn children<'f>(&self, syntax: &TomlSyntax<'f>, at: Position) -> &'f [Position] {
        Element::from((syntax.table, at)).children
    }

    fn parent(&self, syntax: &TomlSyntax<'_>, at: Position) -> Position {
        Element::from((syntax.table, at)).parent
    }

    fn between<'f>(&self, syntax: &TomlSyntax<'f>, start: Offset, end: Offset) -> WrittenSlice<'f> {
        WrittenSlice(<&str>::from(NameText::from(SymbolText::from((
            syntax.text,
            start,
            end,
        )))))
    }

    fn written<'f>(&self, syntax: &TomlSyntax<'f>, at: Position) -> WrittenSlice<'f> {
        let span = Element::from((syntax.table, at)).span;
        self.between(syntax, span.start, span.end)
    }

    fn decoded<'f>(&self, syntax: &TomlSyntax<'f>, at: Position) -> DecodedToken<'f> {
        let span = Element::from((syntax.table, at)).span;
        let Some(&slice) = syntax.decodings.places.get(&span) else {
            return DecodedToken::Unrecorded;
        };
        syntax
            .decodings
            .text
            .0
            .get(usize::from(slice.start)..usize::from(slice.end))
            .map_or(DecodedToken::Unrecorded, |text| {
                DecodedToken::Recorded(DecodedSlice(text))
            })
    }

    fn span_at(&self, syntax: &TomlSyntax<'_>, at: Position) -> ByteSpan {
        Element::from((syntax.table, at)).span
    }

    fn node_cell(&self, syntax: &TomlSyntax<'_>, at: Position) -> NodeId {
        self.state.cells.node_id(syntax.file, at)
    }

    fn word(&self, words: &mut Dictionary, text: NameText<'_>) -> Symbol {
        let raw: &str = text.into();
        let id = self
            .state
            .dictionaries
            .intern(words, TextBytes::from(raw.as_bytes()));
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

impl<'worker, 'f, I, D, C>
    From<(
        &'worker FileViewService<I, ViewPorts<C, D>>,
        &'f mut TomlScratch,
    )> for FileViewService<&'worker I, &'f mut TomlScratch>
{
    fn from(
        (worker, scratch): (
            &'worker FileViewService<I, ViewPorts<C, D>>,
            &'f mut TomlScratch,
        ),
    ) -> Self {
        Self {
            instruments: &worker.instruments,
            state: scratch,
        }
    }
}

impl<'f, I: Instruments> FileViewReadServicePort<'f, I>
    for FileViewService<&I, &'f mut TomlScratch>
{
    fn open(
        self,
        table: &'f FileColumns,
        decodings: &'f Decodings,
        request: &WalkRequest<'f>,
    ) -> TomlFile<'f> {
        let Self {
            instruments,
            state: scratch,
        } = self;
        let _open = instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(FileViewService.open)
        )));
        TomlFile {
            syntax: TomlSyntax {
                table,
                text: request.source,
                file: request.file,
                decodings,
            },
            model: &mut scratch.model,
            line_starts: &mut scratch.line_starts,
            modelled: Modelled::Waiting,
        }
    }
}

impl<P> AsRef<Decodings> for ParserScratch<P> {
    fn as_ref(&self) -> &Decodings {
        &self.decodings
    }
}
