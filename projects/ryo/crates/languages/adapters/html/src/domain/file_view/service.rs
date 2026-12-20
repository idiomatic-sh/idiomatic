//! The `file_view` service: implementation of `FileViewServicePort` over a finished HTML `FileColumns`.
use super::interface::{FileViewReadServicePort, FileViewServicePort};
use super::types::{HtmlFile, HtmlScratch, ViewPorts};
use crate::domain::syntax::constants::{EMPTY, TARGET_PROPERTY};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Kind, Property};
use ryo_language::ByteSpan;
use ryo_language::Dictionary;
use ryo_language::Element;
use ryo_language::FileColumns;
use ryo_language::FileId;
use ryo_language::FileSummary;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NameText;
use ryo_language::NodeId;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::PropertyId;
use ryo_language::PropertyText;
use ryo_language::Symbol;
use ryo_language::TableOrdinal;
use ryo_language::TextBytes;
use ryo_language::TreeLookupServicePort as TreeLookup;
use ryo_language::connection::types::WalkRequest;

/// Reads the completed tree and converts node positions for a worker.
#[derive(Clone, Debug)]
pub(super) struct FileViewService<I, State> {
    /// Recorder for opening the completed tree.
    instruments: I,
    /// The worker owns its ports. A file reader borrows only that file's buffers.
    state: State,
}

impl<D: Dictionaries<Instruments = I>, I: Instruments, C, L>
    FileViewService<I, ViewPorts<C, D, L>>
{
    /// Bind the worker's recorder and cell codec.
    pub(super) const fn new(instruments: I, dictionaries: D, lookup: L, node_id: C) -> Self {
        Self {
            instruments,
            state: ViewPorts {
                lookup,
                dictionaries,
                node_id,
            },
        }
    }
}

impl<
    D: Dictionaries<Instruments = I>,
    I: Instruments,
    L: TreeLookup,
    C: Fn(FileId, Position) -> NodeId,
> FileViewServicePort<I> for FileViewService<I, ViewPorts<C, D, L>>
{
    type Reader<'worker, 'f>
        = FileViewService<&'worker I, &'f mut HtmlScratch>
    where
        Self: 'worker;

    fn kind(&self, tree: &FileColumns, at: Position) -> Kind {
        syntax_types::kind_of(Element::from((tree, at)).kind)
    }

    fn children<'t>(
        &self,
        tree: &'t FileColumns,
        at: Position,
    ) -> impl Iterator<Item = Position> + use<'t, I, C, D, L> {
        Element::from((tree, at)).children.iter().copied()
    }

    fn parent(&self, tree: &FileColumns, at: Position) -> Position {
        Element::from((tree, at)).parent
    }

    fn elements(&self, tree: &FileColumns) -> impl Iterator<Item = Position> {
        let count = TableOrdinal::from_index(usize::from(FileSummary::from(tree).elements)).0;
        (0_u32..count).map(Position::from)
    }

    fn property<'t>(
        &self,
        tree: &'t FileColumns,
        at: Position,
        property: Property,
    ) -> NameText<'t> {
        match self
            .state
            .lookup
            .property_of(tree, at, PropertyId::from(property))
        {
            PropertyText::Recorded(text) => text,
            PropertyText::Unrecorded => NameText::from(EMPTY),
        }
    }

    fn target<'t>(&self, tree: &'t FileColumns, at: Position) -> NameText<'t> {
        match self.state.lookup.property_of(tree, at, TARGET_PROPERTY) {
            PropertyText::Recorded(text) => text,
            PropertyText::Unrecorded => NameText::from(EMPTY),
        }
    }

    fn span_at(&self, tree: &FileColumns, at: Position) -> ByteSpan {
        Element::from((tree, at)).span
    }

    fn node_cell(&self, file: FileId, at: Position) -> NodeId {
        (self.state.node_id)(file, at)
    }

    fn word(&self, words: &mut Dictionary, text: NameText<'_>) -> Symbol {
        let id = self
            .state
            .dictionaries
            .intern(words, TextBytes::from(<&str>::from(text).as_bytes()));
        Symbol::from(u32::from(id))
    }
}

impl<'worker, 'f, I, D, C, L>
    From<(
        &'worker FileViewService<I, ViewPorts<C, D, L>>,
        &'f mut HtmlScratch,
    )> for FileViewService<&'worker I, &'f mut HtmlScratch>
{
    fn from(
        (worker, scratch): (
            &'worker FileViewService<I, ViewPorts<C, D, L>>,
            &'f mut HtmlScratch,
        ),
    ) -> Self {
        Self {
            instruments: &worker.instruments,
            state: scratch,
        }
    }
}

impl<'f, I: Instruments> FileViewReadServicePort<'f, I>
    for FileViewService<&I, &'f mut HtmlScratch>
{
    fn open(self, tree: &'f FileColumns, request: &WalkRequest<'f>) -> HtmlFile<'f> {
        let Self {
            instruments,
            state: scratch,
        } = self;
        let _open = instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(FileViewService.open)
        )));
        HtmlFile {
            tree,
            source: request.source,
            file: request.file,
            line_starts: &mut scratch.line_starts,
            text_scratch: &mut scratch.text_scratch,
        }
    }
}
