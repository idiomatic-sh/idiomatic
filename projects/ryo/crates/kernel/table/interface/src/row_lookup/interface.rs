//! The `row_lookup` contract.

use super::types::{ColumnIndex, IndexKey, IndexSpare};
use crate::table::types::{CellWord, Count, MatchedRows};
/// Ordered postings and key generation for one worker.
pub trait RowLookupServicePort: Clone + Send + Sync {
    /// Build ordered postings, one key per input row.
    ///
    /// # Panics
    /// The input length must fit 32-bit posting offsets and agree with the iterator.
    fn build(&mut self, keys: impl ExactSizeIterator<Item = IndexKey>) -> ColumnIndex;
    /// Build ordered postings directly from a contiguous slice of cell words without copying into key scratch.
    ///
    /// # Panics
    /// The input length must fit 32-bit posting offsets.
    fn build_slice(&mut self, keys: &[CellWord]) -> ColumnIndex {
        self.build(keys.iter().map(|&word| IndexKey::from(u64::from(word))))
    }
    /// Bind this worker and an exclusive loan of one file's retained storage.
    type File<'a>: FilePostingsServicePort + From<(&'a Self, &'a mut IndexSpare)> + 'a
    where
        Self: 'a;
    /// Borrow matching zero-based row numbers in input order. Missing keys yield an empty slice.
    ///
    /// # Examples
    ///
    /// ```
    /// use instrumentation::Off;
    /// use ryo_table::row_lookup::{
    ///     interface::RowLookupServicePort as _,
    ///     types::{IndexKey, IndexSpare},
    /// };
    /// use ryo_table::table::types::RowNumber;
    ///
    /// let mut lookup = ryo_table::row_lookup::factory::new(Off, IndexSpare::default());
    /// let keys = [7, 3, 7, 5, 7].map(IndexKey::from);
    /// let index = lookup.build(keys.into_iter());
    ///
    /// assert_eq!(lookup.get(&index, 7.into()).0, [0, 2, 4].map(RowNumber::from));
    /// assert!(lookup.get(&index, 9.into()).0.is_empty());
    /// ```
    fn get<'a>(&self, index: &'a ColumnIndex, key: IndexKey) -> MatchedRows<'a>;
    /// Recycle an index's storage within the worker's capacity budget.
    /// Return the total number of retained row and offset cells.
    fn give_back(&mut self, index: ColumnIndex) -> Count;
    /// Combine a row's cells in column order.
    fn key_of(&self, cells: impl Iterator<Item = CellWord>) -> IndexKey;
}

/// A file's posting storage bound to the selected lookup worker.
pub trait FilePostingsServicePort {
    /// Build ordered postings in this file's storage.
    ///
    /// # Panics
    /// The input length must fit 32-bit posting offsets and agree with the iterator.
    fn build(&mut self, keys: impl ExactSizeIterator<Item = IndexKey>) -> ColumnIndex;
    /// Build ordered postings in this file's storage directly from a contiguous slice of cell words.
    ///
    /// # Panics
    /// The input length must fit 32-bit posting offsets.
    fn build_slice(&mut self, keys: &[CellWord]) -> ColumnIndex {
        self.build(keys.iter().map(|&word| IndexKey::from(u64::from(word))))
    }
    /// Retain a released index for the next build on this file.
    fn give_back(&mut self, index: ColumnIndex) -> Count;
}
