//! The `file_view` service: implementation of `FileViewServicePort` over a finished HTML `FileTree`.

use super::interface::{FileViewReadServicePort, FileViewServicePort};
use super::types::{HtmlFile, HtmlScratch};
use crate::domain::syntax::constants::{EMPTY, TARGET_PROPERTY};
use crate::domain::syntax::service::{kind_of, property_id};
use crate::domain::syntax::types::{Kind, Property};
use ryo_language::{
    ByteSpan, Dictionary, FileId, FileTree, Intern as _, NameText, NodeId, Position, PropertyText,
    Symbol, TextBytes, TreeRead as _, TreeText as _,
};

/// Reads the completed tree and converts node positions for a worker.
#[derive(Clone, Debug)]
pub(super) struct FileViewService<I, C> {
    /// Recorder for opening the completed tree.
    instruments: I,
    /// Encode a file and position as a catalog node.
    node_id: C,
}

impl<I: ryo_language::Instruments, C> FileViewService<I, C> {
    /// Bind the worker's recorder and cell codec.
    pub(super) const fn new(instruments: I, node_id: C) -> Self {
        Self {
            instruments,
            node_id,
        }
    }
}

impl<I: ryo_language::Instruments, C: Fn(FileId, Position) -> NodeId> FileViewServicePort<I>
    for FileViewService<I, C>
{
    type Reader<'worker, 'f>
        = FileViewReadService<'worker, 'f, Self>
    where
        Self: 'worker;

    fn kind(&self, tree: &FileTree<I>, at: Position) -> Kind {
        kind_of(tree.kind_of(at))
    }

    fn children<'t>(
        &self,
        tree: &'t FileTree<I>,
        at: Position,
    ) -> impl Iterator<Item = Position> + use<'t, I, C> {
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
        (self.node_id)(file, at)
    }

    fn word(&self, words: &mut Dictionary<I>, text: NameText<'_>) -> Symbol {
        let id = words.intern(TextBytes::from(<&str>::from(text).as_bytes()));
        Symbol::from(u32::from(id))
    }
}

/// A single borrow of the file view worker and its reusable buffers.
#[derive(Debug)]
pub(super) struct FileViewReadService<'worker, 'f, V> {
    /// Worker selected by the provider.
    worker: &'worker V,
    /// Storage for this file.
    scratch: &'f mut HtmlScratch,
}

impl<'worker, 'f, V> From<(&'worker V, &'f mut HtmlScratch)>
    for FileViewReadService<'worker, 'f, V>
{
    fn from((worker, scratch): (&'worker V, &'f mut HtmlScratch)) -> Self {
        Self { worker, scratch }
    }
}

impl<'f, I, C> FileViewReadServicePort<'f, I> for FileViewReadService<'_, 'f, FileViewService<I, C>>
where
    I: ryo_language::Instruments,
{
    fn open(
        self,
        tree: &'f FileTree<I>,
        request: &ryo_language::WalkRequest<'f>,
    ) -> HtmlFile<'f, I> {
        let Self { worker, scratch } = self;
        let _open = worker
            .instruments
            .span(ryo_language::PointName::from(concat!(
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
