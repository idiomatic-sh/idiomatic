//! Operations for population.
use super::types::{MaterializedTable, PieceSelection, Population};
use crate::tables::concepts::packed_table::types::PackedTable;

use ryo_table::table::errors::TableError;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::{KeyReach, PopulationEquality, RowBuffer, RowNumber};

/// Route lookups over a collection of packed files.
pub trait PackedPopulationServicePort {
    /// Validate shapes and link packed pieces without copying their cells.
    ///
    /// # Errors
    /// Rejects incompatible shapes or a total row count beyond the table limit.
    fn assemble(
        &self,
        prepared_shape: &Shape,
        pieces: &[&PackedTable],
    ) -> Result<Population, TableError>;
    /// Stream matching ordinals relative to the complete population.
    fn find_in_population<'a>(
        &'a self,
        pop: &'a Population,
        column: ColumnNumber,
        key: CellWord,
    ) -> impl Iterator<Item = RowNumber> + 'a;
    /// Replace the destination with all matching rows in source order.
    fn matching_rows(
        &self,
        pop: &Population,
        column: ColumnNumber,
        key: CellWord,
        into: &mut RowBuffer,
    );
    /// Build the complete column arrays once and lend them to the caller.
    fn materialize<'a>(&self, pop: &'a Population) -> &'a MaterializedTable;

    /// Determine if the selected column allows pruning by home file.
    fn reach(&self, pop: &Population, column: ColumnNumber) -> KeyReach;
    /// Select file pieces containing this key, preserving their original order.
    fn matching_piece_indices<'a>(
        &self,
        pop: &'a Population,
        column: ColumnNumber,
        key: CellWord,
    ) -> PieceSelection<'a>;
    /// Compare the ordered pieces and their packed values.
    fn same_population(&self, left: &Population, right: &Population) -> PopulationEquality;
    /// Borrow cached starting row ordinals of the file pieces.
    fn piece_offsets<'a>(&self, pop: &'a Population) -> &'a [RowNumber];
}
