//! Contract for reading a walked HTML `FileTree`, properties, spans, and interned symbols.

use crate::domain::syntax::types::{Kind, Property};
use ryo_language::{ByteSpan, Dictionary, FileId, FileTree, NameText, NodeId, Position, Symbol};

/// Operations reading a walked HTML `FileTree` and converting cells for relation fills.
pub(crate) trait FileView {
    /// The kind of the element `at`.
    fn kind(&self, tree: &FileTree, at: Position) -> Kind;

    /// The elements directly below `at`, in order.
    fn children<'t>(
        &self,
        tree: &'t FileTree,
        at: Position,
    ) -> impl Iterator<Item = Position> + use<'t, Self>;

    /// The element `at` is in; the root is its own.
    fn parent(&self, tree: &FileTree, at: Position) -> Position;

    /// Every element of the file, in order.
    fn elements(&self, tree: &FileTree) -> impl Iterator<Item = Position>;

    /// A decoded DOM property of the element `at`: empty where it has none.
    fn property<'t>(&self, tree: &'t FileTree, at: Position, property: Property) -> NameText<'t>;

    /// The path of the run a URL-valued attribute points at, as the adapter wrote it on the attribute.
    fn target<'t>(&self, tree: &'t FileTree, at: Position) -> NameText<'t>;

    /// Where an element is, as a row's span.
    fn span_at(&self, tree: &FileTree, at: Position) -> ByteSpan;

    /// An element as a row's node cell.
    fn node_cell(&self, file: FileId, at: Position) -> NodeId;

    /// A text as a row's text cell: a word interned in the file dictionary.
    fn word(&self, words: &mut Dictionary, text: NameText<'_>) -> Symbol;
}
