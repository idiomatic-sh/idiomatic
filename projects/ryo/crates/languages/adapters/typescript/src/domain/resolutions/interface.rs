//! Contract for resolving plain type names and enclosing declaration holders in TypeScript trees.
use crate::domain::file_view::types::TypeScriptFile;
use ryo_language::{
    Dictionary, Instruments as InstrumentsPort, NodeId, Position, ResolvesRow, Rows,
};

/// Operations for type-reference name extraction and holder lookup.
pub(crate) trait ResolutionsServicePort: Clone + Send + Sync + 'static {
    /// Recorder selected by the worker that owns this reader.
    type Instruments: InstrumentsPort;

    /// Stream the requested rows for one complete file.
    fn resolves_rows(
        &self,
        file: &TypeScriptFile<'_>,
        words: &mut Dictionary,
        rows: &mut impl Rows<ResolvesRow>,
    );

    /// First unqualified identifier child of a `TSTypeReference` at `at`.
    fn plain_type_name(&self, tree: &TypeScriptFile<'_>, at: Position) -> Option<Position>;

    /// Nearest enclosing class, interface, type alias, enum, function, method, or file root.
    fn holder(&self, tree: &TypeScriptFile<'_>, at: Position) -> NodeId;
}
