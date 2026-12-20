//! Keep row positions and retained keys in the same projection.
use crate::run::concepts::row_groups::schema::{
    DistinctRows, GroupHash, GroupIndex, Groups, Occurrence,
};
use ryo_table::table::types::{CellWord, RowBuffer, RowHit, RowNumber};

/// Hash and compare rows using the cursor order fixed when this projection was opened.
pub trait GroupKeysServicePort {
    /// Replace the output with the original positions of the first occurrences.
    fn first_rows<'out>(
        &self,
        keys: &mut DistinctRows,
        input: impl Iterator<Item = RowNumber>,
        output: &'out mut RowBuffer,
    ) -> &'out [RowNumber];
    /// Hash each column exactly once, then compare collisions against the original first rows.
    fn position<T>(&self, groups: &mut Groups<T>, row: RowNumber) -> GroupIndex
    where
        T: Default;
    /// Find the first row that agrees on every column, even if two unequal rows have the same full hash.
    fn position_hashed<T>(
        &self,
        groups: &mut Groups<T>,
        row: RowNumber,
        hash: GroupHash,
    ) -> GroupIndex
    where
        T: Default;
    /// Hash the selected source columns in projection order.
    fn row_hash(&self, row: RowNumber) -> GroupHash;
    /// Test a projected key from another table against the original retained row for each hash.
    fn membership(
        &self,
        keys: &DistinctRows,
        probe: impl ExactSizeIterator<Item = CellWord> + Clone,
    ) -> RowHit;
    /// Keep only the first input row for each projected tuple (bijective 64-bit mixing for 1-column
    /// keys; full cell comparison on hash match for multi-column keys).
    fn first(&self, keys: &mut DistinctRows, row: RowNumber) -> Occurrence;
}
