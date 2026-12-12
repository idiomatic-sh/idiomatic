//! The `file_view` service: implements `FileView` over a walked file's `FileTree`.

use super::interface::{FileView, OpenFile};
use super::types::{FileViews, OpenedTree, TypeScriptFile};
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use ryo_language::{
    ByteSpan, Cells as _, CellsService, Dictionary, Intern as _, NameText, NodeId, Position,
    Symbol, TextBytes, TreeRead as _,
};

/// Stateless service implementing `FileView`.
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

    fn of_kinds<'f>(
        &self,
        file: &'f TypeScriptFile<'_>,
        kinds: &'f [Kind],
    ) -> impl Iterator<Item = Position> + 'f {
        kinds
            .iter()
            .flat_map(move |kind| file.table.ids_of_kind(kind_bits(*kind)).iter().copied())
    }

    fn written<'f>(&self, file: &TypeScriptFile<'f>, at: Position) -> NameText<'f> {
        let span = file.table.span_of(at);
        let from = usize::try_from(u32::from(span.start)).unwrap_or(usize::MAX);
        let to = usize::try_from(u32::from(span.end)).unwrap_or(usize::MAX);
        let bytes = <&[u8]>::from(file.source);
        NameText::from(bytes.get(from..to).map_or(Default::default(), |slice| {
            std::str::from_utf8(slice).unwrap_or_default()
        }))
    }

    fn node_cell(&self, file: &TypeScriptFile<'_>, at: Position) -> NodeId {
        CellsService.node_id(file.file, at)
    }

    fn span_at(&self, file: &TypeScriptFile<'_>, at: Position) -> ByteSpan {
        file.table.span_of(at)
    }

    fn word(&self, words: &mut Dictionary, text: NameText<'_>) -> Symbol {
        let id = words.intern(TextBytes::from(<&str>::from(text).as_bytes()));
        Symbol::from(u32::from(id))
    }
}

impl<I: ryo_language::Instruments> OpenFile for FileViews<I> {
    fn open<'f>(&self, writer: &'f mut ryo_language::FileTreeWriter<'_>) -> OpenedTree<'f> {
        let start = self.instruments.enter(ryo_language::PointName::from(
            crate::types::TypescriptPoint::WalkFinished,
        ));
        let table = ryo_language::finished(writer);
        let view = OpenedTree {
            table,
            elements: table.element_count(),
        };
        self.instruments.leave(start, &[]);
        view
    }
}
