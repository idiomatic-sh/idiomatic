//! The `row_key` contract.

use crate::table::types::CellWord;
use crate::table::types::RowCount;
use crate::table::types::RowNumber;
/// Select the first source row of each distinct key.
pub trait RowKeyServicePort: Clone + Send + Sync {
    /// Retain the first row of each equal key in source order. Return the number of retained rows and reuse both output buffers.
    ///
    /// # Panics
    /// The row and column counts must fit their respective 32-bit addresses.
    fn first_rows(
        &self,
        columns: impl ExactSizeIterator<Item = impl Iterator<Item = CellWord> + Clone> + Clone,
        rows: RowCount,
        order: &mut Vec<RowNumber>,
        kept: &mut Vec<RowNumber>,
    ) -> RowCount;
}
