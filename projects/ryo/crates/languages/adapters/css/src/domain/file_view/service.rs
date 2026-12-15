//! Implementation of `FileViewServicePort` over a walked CSS file's `FileColumns` and `Decodings`.

use super::interface::{FileViewReadServicePort, FileViewServicePort};
use super::types::ViewPorts;
use super::types::{CssFile, CssScratch, Decodings, Syntax, TextIndex, TextRange};
use crate::domain::syntax::service::kind_of;
use crate::domain::syntax::types::Kind;
use ryo_language::{
    ByteSpan, Dictionary, FileId, NameText, NodeId, Offset, Position, Symbol, TextBytes,
};

/// Read walked files using the worker's node codec and measuring kit.
#[derive(Clone, Debug)]
pub(super) struct FileViewService<I, State> {
    /// Measures file completion.
    instruments: I,
    /// The worker owns its ports. A file reader borrows only that file's buffers.
    state: State,
}

impl<D: ryo_language::Dictionaries<Instruments = I>, I: ryo_language::Instruments, C>
    FileViewService<I, ViewPorts<C, D>>
{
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
    D: ryo_language::Dictionaries<Instruments = I>,
    I: ryo_language::Instruments,
    C: Fn(FileId, Position) -> NodeId + Send + Sync + 'static,
> FileViewServicePort for FileViewService<I, ViewPorts<C, D>>
{
    type Instruments = I;
    type Reader<'worker, 'f>
        = FileViewService<&'worker I, &'f mut CssScratch>
    where
        Self: 'worker;

    fn kind(&self, syntax: &Syntax<'_>, at: Position) -> Kind {
        kind_of(ryo_language::Element::from((syntax.table, at)).kind)
    }

    fn children<'f>(&self, syntax: &Syntax<'f>, at: Position) -> &'f [Position] {
        ryo_language::Element::from((syntax.table, at)).children
    }

    fn parent(&self, syntax: &Syntax<'_>, at: Position) -> Position {
        ryo_language::Element::from((syntax.table, at)).parent
    }

    fn between<'f>(&self, syntax: &Syntax<'f>, start: Offset, end: Offset) -> NameText<'f> {
        syntax.text.row_text(start, end)
    }

    fn written<'f>(&self, syntax: &Syntax<'f>, at: Position) -> NameText<'f> {
        let span = ryo_language::Element::from((syntax.table, at)).span;
        self.between(syntax, span.start, span.end)
    }

    fn decoded<'f>(&self, syntax: &Syntax<'f>, at: Position) -> Option<NameText<'f>> {
        let span = ryo_language::Element::from((syntax.table, at)).span;
        let range = *syntax.decodings.places.get(&span)?;
        syntax
            .decodings
            .text
            .0
            .get(range.start.0..range.end.0)
            .map(NameText::from)
    }

    fn span_at(&self, syntax: &Syntax<'_>, at: Position) -> ByteSpan {
        ryo_language::Element::from((syntax.table, at)).span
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

impl<'f, I: ryo_language::Instruments> FileViewReadServicePort<'f, I>
    for FileViewService<&I, &'f mut CssScratch>
{
    fn open(
        self,
        table: &'f ryo_language::FileColumns,
        request: &ryo_language::WalkRequest<'f>,
    ) -> CssFile<'f> {
        let Self {
            instruments,
            state: scratch,
        } = self;
        let _open = instruments.span(ryo_language::PointName::from(concat!(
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
