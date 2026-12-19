//! Operations for kept indexes.
use super::types::KeptIndexes;
use ryo_table::row_lookup::types::ColumnIndex;
use ryo_table::row_lookup::types::IndexKey;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::Count;
use ryo_table::table::types::MatchedRows;

/// Build and reuse per-column row indexes.
pub trait KeptIndexesServicePort {
    /// Reserve one lazy index slot per column.
    fn new_kept(&self, width: Count) -> KeptIndexes;
    /// Borrow the existing index or build it from the supplied keys once.
    ///
    /// # Errors
    /// Returns the requested column number when it lies outside the table.
    fn get_or_build<'a, K>(
        &self,
        kept: &'a KeptIndexes,
        column: ColumnNumber,
        keys: K,
    ) -> Result<&'a ColumnIndex, ColumnNumber>
    where
        K: ExactSizeIterator<Item = IndexKey>;
    /// Borrow the existing index or build it directly from a contiguous word slice once.
    ///
    /// # Errors
    /// Returns the requested column number when it lies outside the table.
    fn get_or_build_slice<'a>(
        &self,
        kept: &'a KeptIndexes,
        column: ColumnNumber,
        keys: &[CellWord],
    ) -> Result<&'a ColumnIndex, ColumnNumber> {
        self.get_or_build(
            kept,
            column,
            keys.iter().map(|&word| IndexKey::from(u64::from(word))),
        )
    }
    /// Read row ordinals matching a key in index order.
    fn rows_for<'a>(&self, index: &'a ColumnIndex, key: CellWord) -> MatchedRows<'a>;
    /// Return populated slots to the worker’s spare index budget.
    fn recycle(&self, kept: &mut KeptIndexes);
}
