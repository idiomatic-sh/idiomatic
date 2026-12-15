//! The `row_lookup` contract.

use super::types::{ColumnIndex, IndexKey, IndexSpare};
use crate::table::types::CellWord;
use crate::table::types::MatchedRows;
/// Ordered postings and key generation for one worker.
pub trait RowLookupServicePort: Clone + Send + Sync {
    /// Build ordered postings, one key per input row.
    ///
    /// # Panics
    /// The input length must fit 32-bit posting offsets and agree with the iterator.
    fn build(&mut self, keys: impl ExactSizeIterator<Item = IndexKey>) -> ColumnIndex;
    /// Build an index in a file's own posting buffers.
    ///
    /// # Panics
    /// The input length must fit 32-bit posting offsets and agree with the iterator.
    fn build_in(
        &self,
        buffers: &mut IndexSpare,
        keys: impl ExactSizeIterator<Item = IndexKey>,
    ) -> ColumnIndex;
    /// Return released posting arrays to the file that supplied their storage.
    fn recycle_in(
        &self,
        buffers: &mut IndexSpare,
        index: ColumnIndex,
    ) -> crate::table::types::Count;
    /// Borrow matching row ordinals in their original order.
    fn get<'a>(&self, index: &'a ColumnIndex, key: IndexKey) -> MatchedRows<'a>;
    /// Recycle an index's storage within the worker's capacity budget.
    /// Return the total number of retained row and offset cells.
    fn give_back(&mut self, index: ColumnIndex) -> crate::table::types::Count;
    /// Combine a row's cells in column order.
    fn key_of(&self, cells: impl Iterator<Item = CellWord>) -> IndexKey;
}
