//! Contract for reading a walked HTML `FileTree`, properties, spans, and interned symbols.

use super::types::{HtmlFile, HtmlScratch};
use crate::domain::syntax::types::{Kind, Property};
use ryo_language::{ByteSpan, Dictionary, FileId, FileTree, NameText, NodeId, Position, Symbol};

/// Operations reading a walked HTML `FileTree` and converting cells for relation fills.
pub(crate) trait FileViewServicePort<I>
where
    I: ryo_language::Instruments,
{
    /// Commit the syntax tree and bind the file's reusable side tables.
    fn open<'f>(
        &self,
        writer: &'f mut ryo_language::FileTreeWriter<'_, I>,
        request: &ryo_language::WalkRequest<'f>,
        scratch: &'f mut HtmlScratch,
    ) -> HtmlFile<'f, I>;
    /// The kind of the element `at`.
    fn kind(&self, tree: &FileTree<I>, at: Position) -> Kind;

    /// The elements directly below `at`, in order.
    fn children<'t>(
        &self,
        tree: &'t FileTree<I>,
        at: Position,
    ) -> impl Iterator<Item = Position> + use<'t, I, Self>;

    /// The element `at` is in; the root is its own.
    fn parent(&self, tree: &FileTree<I>, at: Position) -> Position;

    /// Every element of the file, in order.
    fn elements(&self, tree: &FileTree<I>) -> impl Iterator<Item = Position>;

    /// A decoded DOM property of the element `at`: empty where it has none.
    fn property<'t>(&self, tree: &'t FileTree<I>, at: Position, property: Property)
    -> NameText<'t>;

    /// The path of the run a URL-valued attribute points at, as the adapter wrote it on the attribute.
    fn target<'t>(&self, tree: &'t FileTree<I>, at: Position) -> NameText<'t>;

    /// Where an element is, as a row's span.
    fn span_at(&self, tree: &FileTree<I>, at: Position) -> ByteSpan;

    /// An element as a row's node cell.
    fn node_cell(&self, file: FileId, at: Position) -> NodeId;

    /// A text as a row's text cell: a word interned in the file dictionary.
    fn word(&self, words: &mut Dictionary<I>, text: NameText<'_>) -> Symbol;
}
