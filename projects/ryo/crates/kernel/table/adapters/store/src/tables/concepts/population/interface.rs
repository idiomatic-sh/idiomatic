//! Operations for population.
use super::types::{MaterializedTable, Population};
use crate::tables::concepts::packed_table::types::PackedTable;

use ryo_table::table::errors::TableError;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::ColumnNumber;
use ryo_table::table::types::RowNumber;

/// Route lookups over a collection of packed files.
pub(crate) trait PopulationServicePort {
    /// Validate shapes and link packed pieces without copying their cells.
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
        into: &mut Vec<RowNumber>,
    );
    /// Build the complete column arrays once and lend them to the caller.
    fn materialize<'a>(&self, pop: &'a Population) -> &'a MaterializedTable;
}
