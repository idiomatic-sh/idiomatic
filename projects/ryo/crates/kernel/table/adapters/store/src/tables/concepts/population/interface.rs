//! Assemble, probe and materialize packed populations.

use super::types::{MaterializedTable, Population};
use crate::tables::concepts::packed_table::types::PackedTable;
use ryo_table::{CellWord, ColumnNumber, RowHit, RowNumber, Shape, TableError};

/// Assemble, probe and materialize packed populations.
pub(crate) trait Populations {
    /// Assembles a `Population` from ordered `PackedTable` pieces against `prepared_shape`.
    ///
    /// # Errors
    ///
    /// Returns `ProviderShapesDiffer` if any piece disagrees with the first piece (including empty pieces),
    /// `TooManyRows` if checked `usize` addition overflows, or `ShapesDiffer` if the established provider
    /// schema disagrees with `prepared_shape`.
    fn assemble(
        &self,
        prepared_shape: &Shape,
        pieces: &[&PackedTable],
    ) -> Result<Population, TableError>;
    /// Walks matching rows across the selected pieces in global row order, stopping at the first `Hit`.
    fn find_in_population(
        &self,
        pop: &Population,
        column: ColumnNumber,
        key: CellWord,
        hit: impl FnMut(RowNumber) -> RowHit,
    ) -> RowHit;
    /// Fills `into` with global matching row ordinals in file order through piece postings (clears `into` first).
    fn matching_rows(
        &self,
        pop: &Population,
        column: ColumnNumber,
        key: CellWord,
        into: &mut Vec<RowNumber>,
    );
    /// Lazily materializes the whole population into contiguous retained columns once.
    fn materialize<'a>(&self, pop: &'a Population) -> &'a MaterializedTable;
}
