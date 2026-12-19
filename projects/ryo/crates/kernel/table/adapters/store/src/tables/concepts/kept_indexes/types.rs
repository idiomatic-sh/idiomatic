//! Lazy index slots returned to the worker when the final table handle is released.
use ryo_table::row_lookup::types::ColumnIndex;
use ryo_table::table::types::RowCount;
use std::cell::OnceCell;

/// Cached `ColumnIndex` paired with its indexed row count for share-scaled `IndexSpare` recycling.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct KeptIndexEntry {
    /// Built column index.
    pub(crate) index: ColumnIndex,
    /// Number of indexed rows (used to avoid returning giant outlier indexes to the worker's `IndexSpare`).
    pub(crate) rows: RowCount,
}

/// One posting cache per source column.
#[derive(Debug, PartialEq, Eq)]
pub struct KeptIndexes {
    /// Populated on first query only.
    pub(crate) slots: Vec<OnceCell<KeptIndexEntry>>,
}
