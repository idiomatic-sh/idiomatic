//! Contract for resolving plain type names and enclosing declaration holders in TypeScript trees.
use super::types::PlainTypeName;
use crate::domain::file_view::types::TypeScriptFile;
use ryo_language::Dictionary;
use ryo_language::Instruments as InstrumentsPort;
use ryo_language::NodeId;
use ryo_language::Position;
use ryo_language::ResolvesRow;
use ryo_language::RowsServicePort;

/// Operations for type-reference name extraction and holder lookup.
pub(crate) trait ResolutionsServicePort: Clone + Send + Sync + 'static {
    /// Recorder selected by the worker that owns this reader.
    type Instruments: InstrumentsPort;

    /// Stream the requested rows for one complete file.
    type ResolvesRows<'a, Out: RowsServicePort<ResolvesRow> + 'a>: From<(&'a Self, &'a mut Out)>
        + ResolvesRowsServicePort
    where
        Self: 'a;

    /// First unqualified identifier child of a `TSTypeReference` at `at`.
    fn plain_type_name(&self, tree: &TypeScriptFile<'_>, at: Position) -> PlainTypeName;

    /// Nearest enclosing class, interface, type alias, enum, function, method, or file root.
    fn holder(&self, tree: &TypeScriptFile<'_>, at: Position) -> NodeId;
}

/// Borrow the destination for the current file.
pub(crate) trait ResolvesRowsServicePort {
    /// Stream the selected rows without buffering a second copy.
    fn resolves_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary);
}
