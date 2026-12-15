//! The `file_view` service: implementation of `FileViewServicePort` over a finished HTML `FileTree`.

use super::interface::{FileViewReadServicePort, FileViewServicePort};
use super::types::ViewPorts;
use super::types::{HtmlFile, HtmlScratch};
use crate::domain::syntax::constants::{EMPTY, TARGET_PROPERTY};
use crate::domain::syntax::service::{kind_of, property_id};
use crate::domain::syntax::types::{Kind, Property};
use ryo_language::{
    ByteSpan, Dictionary, FileId, FileTree, NameText, NodeId, Position, PropertyText, Symbol,
    TextBytes, TreeRead as _, TreeText as _,
};

/// Reads the completed tree and converts node positions for a worker.
#[derive(Clone, Debug)]
pub(super) struct FileViewService<I, State> {
    /// Recorder for opening the completed tree.
    instruments: I,
    /// The worker owns its ports. A file reader borrows only that file's buffers.
    state: State,
}

impl<D: ryo_language::Dictionaries<Instruments = I>, I: ryo_language::Instruments, C>
    FileViewService<I, ViewPorts<C, D>>
{
    /// Bind the worker's recorder and cell codec.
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
    C: Fn(FileId, Position) -> NodeId,
> FileViewServicePort<I> for FileViewService<I, ViewPorts<C, D>>
{
    type Reader<'worker, 'f>
        = FileViewService<&'worker I, &'f mut HtmlScratch>
    where
        Self: 'worker;

    fn kind(&self, tree: &FileTree<I>, at: Position) -> Kind {
        kind_of(tree.kind_of(at))
    }

    fn children<'t>(
        &self,
        tree: &'t FileTree<I>,
        at: Position,
    ) -> impl Iterator<Item = Position> + use<'t, I, C, D> {
        tree.children_of(at).iter().copied()
    }

    fn parent(&self, tree: &FileTree<I>, at: Position) -> Position {
        tree.parent_of(at)
    }

    fn elements(&self, tree: &FileTree<I>) -> impl Iterator<Item = Position> {
        let count = u32::try_from(usize::from(tree.element_count())).unwrap_or(u32::MAX);
        (0_u32..count).map(Position::from)
    }

    fn property<'t>(
        &self,
        tree: &'t FileTree<I>,
        at: Position,
        property: Property,
    ) -> NameText<'t> {
        match tree.property_of(at, property_id(property)) {
            PropertyText::Recorded(text) => text,
            PropertyText::Unrecorded => NameText::from(EMPTY),
        }
    }

    fn target<'t>(&self, tree: &'t FileTree<I>, at: Position) -> NameText<'t> {
        match tree.property_of(at, TARGET_PROPERTY) {
            PropertyText::Recorded(text) => text,
            PropertyText::Unrecorded => NameText::from(EMPTY),
        }
    }

    fn span_at(&self, tree: &FileTree<I>, at: Position) -> ByteSpan {
        tree.span_of(at)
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

impl<'worker, 'f, I, D, C>
    From<(
        &'worker FileViewService<I, ViewPorts<C, D>>,
        &'f mut HtmlScratch,
    )> for FileViewService<&'worker I, &'f mut HtmlScratch>
{
    fn from(
        (worker, scratch): (
            &'worker FileViewService<I, ViewPorts<C, D>>,
            &'f mut HtmlScratch,
        ),
    ) -> Self {
        Self {
            instruments: &worker.instruments,
            state: scratch,
        }
    }
}

impl<'f, I: ryo_language::Instruments> FileViewReadServicePort<'f, I>
    for FileViewService<&I, &'f mut HtmlScratch>
{
    fn open(
        self,
        tree: &'f FileTree<I>,
        request: &ryo_language::WalkRequest<'f>,
    ) -> HtmlFile<'f, I> {
        let Self {
            instruments,
            state: scratch,
        } = self;
        let _open = instruments.span(ryo_language::PointName::from(concat!(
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
