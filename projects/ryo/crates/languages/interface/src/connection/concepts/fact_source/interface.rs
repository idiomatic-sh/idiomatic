//! Per-file fact access used by both typed and erased readers.

use crate::author::types::{ByteSlice, Bytes};
use crate::connection::errors::WalkError;
use crate::connection::types::{
    FactAnswer, FileCompleteness, FileRows, FillCompleteness, NamedRequest,
};
use instrumentation::Instruments;
use ryo_operators::{Demand, RenderOutcome, RenderRequest};
use ryo_relations::Relation;
use ryo_symbols::Dictionary;
use ryo_table::TableFill;
use ryo_tree::FileTree;

/// Lent per-file view through which the engine fills relations, renders findings, and reads notes.
pub trait FactSource {
    /// Instruments selected for the worker’s tree and dictionary layers.
    type Instruments: Instruments;
    /// Reports syntax and lexical completeness of the walked file.
    fn completeness(&self) -> FileCompleteness;

    /// Fills one catalog relation column-by-column into `out`.
    fn fill(
        &mut self,
        relation: Relation,
        demand: &Demand,
        words: &mut Dictionary<Self::Instruments>,
        // ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary (boxed/erased provider objects)
        out: &mut dyn TableFill,
    ) -> FactAnswer;

    /// Reports whether file-wide fills are complete without eagerly building deferred semantic models.
    ///
    /// Per-relation partiality is reported lazily via `FactAnswer::Partial` when that relation is filled.
    fn fills_are_complete(&self) -> FillCompleteness;

    /// Writes each requested named relation into its matching sink.
    fn named(
        &mut self,
        request: NamedRequest<'_, '_, Self::Instruments>,
        // ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary (boxed/erased provider objects)
        out: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>>;

    /// Writes per-file notes into `out`.
    fn notes(&mut self, tree: &FileTree<Self::Instruments>, bytes: ByteSlice<'_>, out: &mut Bytes);

    /// Renders one requested node into `words`.
    ///
    /// # Errors
    ///
    /// Returns `WalkError` if rendering fails due to a language error.
    fn render(
        &mut self,
        request: RenderRequest<'_>,
        words: &mut Dictionary<Self::Instruments>,
    ) -> Result<RenderOutcome, WalkError>;
}
