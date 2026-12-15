//! Static `FactAccess` view over `ryo_language::FactSource` and `NoFactSource`.

use ryo_language::{
    ByteSlice, Bytes, FactAnswer, FileCompleteness, FileRows, FillCompleteness, NamedRequest,
    WalkError,
};
use ryo_operators::{Demand, RenderOutcome, RenderRequest};
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_tree::tree_read::types::FileColumns;

/// Static engine-side view over `ryo_language::FactSource` and [`super::types::NoFactSource`].
///
/// Every table sink stays statically typed (`W: TableFill`) so `engine` never names `dyn TableFill`
/// or `dyn FactSource`.
pub trait FactAccess {
    /// Reports syntax and lexical completeness of the walked file.
    fn completeness(&self) -> FileCompleteness;

    /// Fills one catalog relation column-by-column into `out`.
    fn fill<W>(
        &mut self,
        relation: Relation,
        demand: &Demand,
        words: &mut Dictionary,
        out: &mut W,
    ) -> FactAnswer
    where
        W: TableFill;

    /// Reports whether every fill of this file was complete.
    fn fills_are_complete(&self) -> FillCompleteness;

    /// Writes each requested named relation into its matching typed filler.
    fn named<W>(
        &mut self,
        request: NamedRequest<'_, '_>,
        fillers: &mut [W],
    ) -> Vec<Result<FileRows, WalkError>>
    where
        W: TableFill;

    /// Writes per-file notes into `out`.
    fn notes(&mut self, tree: &FileColumns, bytes: ByteSlice<'_>, out: &mut Bytes);

    /// Renders one requested node into `words`.
    ///
    /// # Errors
    ///
    /// Propagates any [`WalkError`] from language rendering.
    fn render(
        &mut self,
        request: RenderRequest<'_>,
        words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError>;
}
