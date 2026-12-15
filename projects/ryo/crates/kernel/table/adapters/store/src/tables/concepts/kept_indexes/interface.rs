//! Operations for kept indexes.
use super::types::KeptIndexes;
use ryo_table::row_lookup::types::ColumnIndex;
use ryo_table::row_lookup::types::IndexKey;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::Count;
use ryo_table::table::types::MatchedRows;

/// Build and reuse per-column row indexes.
pub(crate) trait KeptIndexesServicePort {
    /// Reserve one lazy index slot per column.
    fn new_kept(&self, width: Count) -> KeptIndexes;
    /// Borrow the existing index or build it from the supplied keys once.
    fn get_or_build<'a, K>(
        &self,
        kept: &'a KeptIndexes,
        column: ColumnNumber,
        keys: K,
    ) -> Option<&'a ColumnIndex>
    where
        K: ExactSizeIterator<Item = IndexKey>;
    /// Read row ordinals matching a key in index order.
    fn rows_for<'a>(&self, index: &'a ColumnIndex, key: CellWord) -> MatchedRows<'a>;
    /// Return populated slots to the worker’s spare index budget.
    fn recycle(&self, kept: &mut KeptIndexes);
}
