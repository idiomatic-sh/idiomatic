//! The `file_view` service: stateless implementation of `FileView` over a finished HTML `FileTree`.

use super::interface::{FileView, OpenFile};
use super::types::{FileViews, HtmlFile, HtmlScratch};
use crate::domain::syntax::constants::{EMPTY, TARGET_PROPERTY};
use crate::domain::syntax::service::{kind_of, property_id};
use crate::domain::syntax::types::{Kind, Property};
use ryo_language::{
    ByteSpan, Cells as _, CellsService, Dictionary, FileId, FileTree, Intern as _, NameText,
    NodeId, Position, PropertyText, Symbol, TextBytes, TreeRead as _, TreeText as _,
};

/// Stateless unit service implementing `FileView`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FileViewService;

impl FileView for FileViewService {
    type Opener<I: ryo_language::Instruments> = FileViews<I>;

    fn opener<I>(&self, instruments: I) -> Self::Opener<I>
    where
        I: ryo_language::Instruments,
    {
        FileViews { instruments }
    }

    fn kind(&self, tree: &FileTree<impl ryo_language::Instruments>, at: Position) -> Kind {
        kind_of(tree.kind_of(at))
    }

    fn children<'t, K>(
        &self,
        tree: &'t FileTree<K>,
        at: Position,
    ) -> impl Iterator<Item = Position> + use<'t, K>
    where
        K: ryo_language::Instruments,
    {
        tree.children_of(at).iter().copied()
    }

    fn parent(&self, tree: &FileTree<impl ryo_language::Instruments>, at: Position) -> Position {
        tree.parent_of(at)
    }

    fn elements(
        &self,
        tree: &FileTree<impl ryo_language::Instruments>,
    ) -> impl Iterator<Item = Position> {
        let count = u32::try_from(usize::from(tree.element_count())).unwrap_or(u32::MAX);
        (0_u32..count).map(Position::from)
    }

    fn property<'t>(
        &self,
        tree: &'t FileTree<impl ryo_language::Instruments>,
        at: Position,
        property: Property,
    ) -> NameText<'t> {
        match tree.property_of(at, property_id(property)) {
            PropertyText::Recorded(text) => text,
            PropertyText::Unrecorded => NameText::from(EMPTY),
        }
    }

    fn target<'t>(
        &self,
        tree: &'t FileTree<impl ryo_language::Instruments>,
        at: Position,
    ) -> NameText<'t> {
        match tree.property_of(at, TARGET_PROPERTY) {
            PropertyText::Recorded(text) => text,
            PropertyText::Unrecorded => NameText::from(EMPTY),
        }
    }

    fn span_at(&self, tree: &FileTree<impl ryo_language::Instruments>, at: Position) -> ByteSpan {
        tree.span_of(at)
    }

    fn node_cell(&self, file: FileId, at: Position) -> NodeId {
        CellsService.node_id(file, at)
    }

    fn word(
        &self,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        text: NameText<'_>,
    ) -> Symbol {
        let id = words.intern(TextBytes::from(<&str>::from(text).as_bytes()));
        Symbol::from(u32::from(id))
    }
}

impl<I: ryo_language::Instruments> OpenFile<I> for FileViews<I> {
    fn open<'f>(
        &self,
        writer: &'f mut ryo_language::FileTreeWriter<'_, I>,
        request: &ryo_language::WalkRequest<'f>,
        scratch: &'f mut HtmlScratch,
    ) -> HtmlFile<'f, I> {
        let start = self.instruments.enter(ryo_language::PointName::from(
            crate::types::HtmlPoint::WalkFinished,
        ));
        let finished_tree = ryo_language::finished(writer);
        let view = HtmlFile {
            tree: finished_tree,
            source: request.source,
            file: request.file,
            line_starts: &mut scratch.line_starts,
            text_scratch: &mut scratch.text_scratch,
        };
        self.instruments.leave(start, &[]);
        view
    }
}
