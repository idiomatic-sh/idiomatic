//! Allocate and populate lazy column indexes.

use super::types::KeptIndexes;
use ryo_table::{CellWord, ColumnNumber, Count, IndexKey, MatchedRows};

/// Allocate and populate lazy column indexes.
pub(crate) trait Indexes {
    /// Cached index borrowed after first use.
    type Index: IndexRows;
    /// Allocates empty lazy index slots for `width` columns without building any index yet.
    #[must_use = "discarding the index table drops its lazy slots"]
    fn new_kept(&self, width: Count) -> KeptIndexes;
    /// Gets or lazily builds the `ColumnIndex` for `column` using the exact-size key iterator.
    fn get_or_build<'a, K>(
        &self,
        kept: &'a KeptIndexes,
        column: ColumnNumber,
        keys: impl FnOnce() -> K,
    ) -> Option<&'a Self::Index>
    where
        K: ExactSizeIterator<Item = IndexKey>;
}

/// Look up matching rows in an initialized index.
pub(crate) trait IndexRows {
    /// Borrows the matching row ordinals for `key` from an already-built `ColumnIndex`.
    #[must_use = "discarding matched rows drops the index lookup result"]
    fn rows_for(&self, key: CellWord) -> MatchedRows<'_>;
}
