//! Retain the first row for each distinct projected key.
use super::schema::{DistinctRows, GroupHash, GroupIndex, Groups, Occurrence};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellWord, RowHit};
use ryo_table::{
    column_read::interface::ColumnReadServicePort as ColumnRead, table::types::RowNumber,
};

/// Stable duplicate removal over worker-local buffers.
pub trait RowGroupsServicePort: ObservationServicePort {
    /// Replace the output with the original positions of the first occurrences.
    fn first_rows<'out>(
        &self,
        keys: &mut DistinctRows,
        columns: &[impl ColumnRead],
        input: impl Iterator<Item = RowNumber>,
        output: &'out mut Vec<RowNumber>,
    ) -> &'out [RowNumber];
    /// Borrow the accumulator for a previously resolved group.
    ///
    /// # Errors
    /// Returns a fault if the ordinal is outside the current group table.
    fn data<'a, T>(
        &self,
        groups: &'a mut Groups<T>,
        ordinal: GroupIndex,
    ) -> Result<&'a mut T, OperatorFault>;
    /// Hash each column exactly once, then compare collisions against the original first rows.
    fn position<T>(
        &self,
        groups: &mut Groups<T>,
        columns: &[impl ColumnRead],
        row: RowNumber,
    ) -> GroupIndex
    where
        T: Default;
    /// Find the first row that agrees on every column, even if two unequal rows have the same full hash.
    fn position_hashed<T>(
        &self,
        groups: &mut Groups<T>,
        columns: &[impl ColumnRead],
        row: RowNumber,
        hash: GroupHash,
    ) -> GroupIndex
    where
        T: Default;
    /// Hash the selected source columns in projection order.
    fn row_hash(&self, columns: &[impl ColumnRead], row: RowNumber) -> GroupHash;
    /// Test a projected key from another table against the original retained row for each hash.
    fn membership(
        &self,
        keys: &DistinctRows,
        stored: &[impl ColumnRead],
        probe: &[impl ColumnRead],
        row: RowNumber,
    ) -> RowHit;
    /// Keep only the first input row for each projected tuple (bijective 64-bit mixing for 1-column
    /// keys; full cell comparison on hash match for multi-column keys).
    fn first(
        &self,
        keys: &mut DistinctRows,
        columns: &[impl ColumnRead],
        row: RowNumber,
    ) -> Occurrence;
    /// Keep only the first row across selected output field slices (`active` column indices),
    /// using direct slice access and 1-column bijective hashing without closure overhead.
    fn first_output_fields<C>(
        &self,
        keys: &mut DistinctRows,
        fields: &[C],
        active: &[ColumnNumber],
        row: RowNumber,
    ) -> Occurrence
    where
        C: AsRef<[CellWord]>;
}
