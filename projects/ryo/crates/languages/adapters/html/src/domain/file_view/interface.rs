//! Contract for reading a walked HTML `FileColumns`, properties, spans, and interned symbols.
use super::types::{HtmlFile, HtmlScratch};
use crate::domain::syntax::types::{Kind, Property};
use ryo_language::ByteSpan;
use ryo_language::Dictionary;
use ryo_language::FileColumns;
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::NodeId;
use ryo_language::Position;
use ryo_language::Symbol;
use ryo_language::connection::types::WalkRequest;

/// Operations reading a walked HTML `FileColumns` and converting cells for relation fills.
pub(crate) trait FileViewServicePort<I>
where
    I: Instruments,
{
    /// Borrows the worker and its scratch for one file.
    type Reader<'worker, 'f>: FileViewReadServicePort<'f, I>
        + From<(&'worker Self, &'f mut HtmlScratch)>
    where
        Self: 'worker;

    /// The kind of the element `at`.
    fn kind(&self, tree: &FileColumns, at: Position) -> Kind;

    /// The elements directly below `at`, in order.
    fn children<'t>(
        &self,
        tree: &'t FileColumns,
        at: Position,
    ) -> impl Iterator<Item = Position> + use<'t, I, Self>;

    /// The element `at` is in; the root is its own.
    fn parent(&self, tree: &FileColumns, at: Position) -> Position;

    /// Every element of the file, in order.
    fn elements(&self, tree: &FileColumns) -> impl Iterator<Item = Position>;

    /// A decoded DOM property of the element `at`: empty where it has none.
    fn property<'t>(&self, tree: &'t FileColumns, at: Position, property: Property)
    -> NameText<'t>;

    /// The path of the run a URL-valued attribute points at, as the adapter wrote it on the attribute.
    fn target<'t>(&self, tree: &'t FileColumns, at: Position) -> NameText<'t>;

    /// Where an element is, as a row's span.
    fn span_at(&self, tree: &FileColumns, at: Position) -> ByteSpan;

    /// An element as a row's node cell.
    fn node_cell(&self, file: FileId, at: Position) -> NodeId;

    /// A text as a row's text cell: a word interned in the file dictionary.
    fn word(&self, words: &mut Dictionary, text: NameText<'_>) -> Symbol;
}

/// Opens one file with the worker and reusable buffers bound at construction.
pub(crate) trait FileViewReadServicePort<'f, I: Instruments> {
    /// Borrow the completed tree and bind the file's reusable side tables.
    fn open(self, tree: &'f FileColumns, request: &WalkRequest<'f>) -> HtmlFile<'f>;
}
