//! Lazy index slots returned to the worker when the final table handle is released.
use ryo_table::row_lookup::types::ColumnIndex;
use std::cell::OnceCell;
/// One posting cache per source column.
#[derive(Debug, PartialEq, Eq)]
pub struct KeptIndexes {
    /// Populated on first query only.
    pub(crate) slots: Vec<OnceCell<ColumnIndex>>,
}
