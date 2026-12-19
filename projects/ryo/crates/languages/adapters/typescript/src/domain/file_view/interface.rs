//! Operations on the numbered TypeScript syntax view.
use super::types::{OpenedTree, TypeScriptFile};
use crate::domain::syntax::types::Kind;
use ryo_language::{
    ByteSpan, Dictionary, FileColumns, Instruments as InstrumentsPort, NameText, NodeId, Position,
    RowsServicePort, Symbol, SyntaxErrorRow,
};
/// Helper reads over a walked `TypeScriptFile`.
pub(crate) trait FileViewServicePort: Clone + Send + Sync + 'static {
    /// Recorder used by the tree writer.
    type Instruments: InstrumentsPort;
    /// Iterates elements whose kind is in `kinds`, in tree order per kind.
    fn of_kinds<'f>(
        &self,
        file: &'f TypeScriptFile<'_>,
        kinds: &'f [Kind],
    ) -> impl Iterator<Item = Position> + 'f;

    /// Source text spanned by `at`, or empty if the span is out of bounds or not UTF-8.
    fn written<'f>(&self, file: &TypeScriptFile<'f>, at: Position) -> NameText<'f>;

    /// Node cell encoding `(file.file, at)`.
    fn node_cell(&self, file: &TypeScriptFile<'_>, at: Position) -> NodeId;

    /// Byte span of element `at`.
    fn span_at(&self, file: &TypeScriptFile<'_>, at: Position) -> ByteSpan;

    /// Interns `text` in the per-file `words` dictionary as a `Symbol`.
    fn word(&self, words: &mut Dictionary, text: NameText<'_>) -> Symbol;

    /// Report the final size of the view.
    fn open<'f>(&self, table: &'f FileColumns) -> OpenedTree<'f>;

    /// Emit the file's syntax error rows in their original order.
    type SyntaxErrorRows<'a, Out: RowsServicePort<SyntaxErrorRow> + 'a>: From<(&'a Self, &'a mut Out)>
        + SyntaxErrorRowsServicePort
    where
        Self: 'a;
}

/// Borrow the destination for the current file.
pub(crate) trait SyntaxErrorRowsServicePort {
    /// Stream the selected rows without buffering a second copy.
    fn syntax_error_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary);
}
