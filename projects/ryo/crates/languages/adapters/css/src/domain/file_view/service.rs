//! Implementation of `FileViewServicePort` over a walked CSS file's `FileColumns` and `Decodings`.
use super::interface::{FileViewReadServicePort, FileViewServicePort};
use super::types::{
    CssFile, CssScratch, DecodedToken, Decodings, Syntax, TextIndex, TextRange, ViewPorts,
};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use ryo_language::ByteSpan;
use ryo_language::Dictionary;
use ryo_language::Element;
use ryo_language::FileColumns;
use ryo_language::FileId;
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

/// Read walked files using the worker's node codec and measuring kit.
#[derive(Clone, Debug)]
pub(super) struct FileViewService<I, State> {
    /// Measures file completion.
    instruments: I,
    /// The worker owns its ports. A file reader borrows only that file's buffers.
    state: State,
}

impl<D: Dictionaries<Instruments = I>, I: Instruments, C> FileViewService<I, ViewPorts<C, D>> {
    /// Keep the selected dependencies across files.
    pub(super) const fn new(instruments: I, dictionaries: D, node_id: C) -> Self {
        Self {
            instruments,
            state: ViewPorts {
                dictionaries,
                node_id,
            },
        }
    }
}

impl<
    D: Dictionaries<Instruments = I>,
    I: Instruments,
    C: Fn(FileId, Position) -> NodeId + Send + Sync + 'static,
> FileViewServicePort for FileViewService<I, ViewPorts<C, D>>
{
    type Instruments = I;
    type Reader<'worker, 'f>
        = FileViewService<&'worker I, &'f mut CssScratch>
    where
        Self: 'worker;

    fn kind(&self, syntax: &Syntax<'_>, at: Position) -> Kind {
        syntax_types::kind_of(Element::from((syntax.table, at)).kind)
    }

    fn children<'f>(&self, syntax: &Syntax<'f>, at: Position) -> &'f [Position] {
        Element::from((syntax.table, at)).children
    }

    fn parent(&self, syntax: &Syntax<'_>, at: Position) -> Position {
        Element::from((syntax.table, at)).parent
    }

    fn between<'f>(&self, syntax: &Syntax<'f>, start: Offset, end: Offset) -> NameText<'f> {
        NameText::from(SymbolText::from((syntax.text, start, end)))
    }

    fn written<'f>(&self, syntax: &Syntax<'f>, at: Position) -> NameText<'f> {
        let span = Element::from((syntax.table, at)).span;
        self.between(syntax, span.start, span.end)
    }

    fn decoded<'f>(&self, syntax: &Syntax<'f>, at: Position) -> DecodedToken<'f> {
        let span = Element::from((syntax.table, at)).span;
        let Some(&range) = syntax.decodings.places.get(&span) else {
            return DecodedToken::Unrecorded;
        };
        syntax
            .decodings
            .text
            .0
            .get(range.start.0..range.end.0)
            .map_or(DecodedToken::Unrecorded, |text| {
                DecodedToken::Recorded(NameText::from(text))
            })
    }

    fn span_at(&self, syntax: &Syntax<'_>, at: Position) -> ByteSpan {
        Element::from((syntax.table, at)).span
    }

    fn node_cell(&self, syntax: &Syntax<'_>, at: Position) -> NodeId {
        (self.state.node_id)(syntax.file, at)
    }

    fn word(&self, words: &mut Dictionary, text: NameText<'_>) -> Symbol {
        let raw: &str = text.into();
        Symbol::from(u32::from(
            self.state
                .dictionaries
                .intern(words, TextBytes::from(raw.as_bytes())),
        ))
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

impl<'worker, 'f, I, D, C>
    From<(
        &'worker FileViewService<I, ViewPorts<C, D>>,
        &'f mut CssScratch,
    )> for FileViewService<&'worker I, &'f mut CssScratch>
{
    fn from(
        (worker, scratch): (
            &'worker FileViewService<I, ViewPorts<C, D>>,
            &'f mut CssScratch,
        ),
    ) -> Self {
        Self {
            instruments: &worker.instruments,
            state: scratch,
        }
    }
}

impl<'f, I: Instruments> FileViewReadServicePort<'f, I>
    for FileViewService<&I, &'f mut CssScratch>
{
    fn open(
        self,
        table: &'f FileColumns,
        decodings: &'f Decodings,
        request: &WalkRequest<'f>,
    ) -> CssFile<'f> {
        let Self {
            instruments,
            state: scratch,
        } = self;
        let _open = instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(FileViewService.open)
        )));
        CssFile {
            syntax: Syntax {
                table,
                text: request.source,
                file: request.file,
                decodings,
            },
            line_starts: &mut scratch.line_starts,
        }
    }
}
