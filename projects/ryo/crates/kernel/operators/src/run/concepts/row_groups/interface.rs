//! Retain the first row for each distinct projected key.
use super::schema::DistinctRows;
use ryo_table::{
    column_read::interface::ColumnReadServicePort as ColumnRead, table::types::RowNumber,
};

/// Stable duplicate removal over worker-local buffers.
pub(crate) trait RowGroupsServicePort {
    /// Replace the output with the original positions of the first occurrences.
    fn first_rows(
        &self,
        keys: &mut DistinctRows,
        columns: &[impl ColumnRead],
        input: impl Iterator<Item = RowNumber>,
        output: &mut Vec<RowNumber>,
    );
}
