//! Retain the first row for each distinct projected key.
use super::schema::{DistinctRows, GroupIndex, Groups, Occurrence};
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::group_keys::interface::GroupKeysServicePort;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellWord;
use ryo_table::{
    column_read::interface::ColumnReadServicePort as ColumnRead, table::types::RowNumber,
};

/// Stable duplicate removal over worker-local buffers.
pub trait RowGroupsServicePort: ObservationServicePort {
    /// Retain the same source columns for all rows of a group or membership index.
    type Keys<'a, C>: GroupKeysServicePort + From<(&'a Self, &'a [C])> + 'a
    where
        Self: 'a,
        C: ColumnRead + 'a;
    /// Begin a fresh projection. Release the entire table if it exceeds the retention limit.
    fn reset_distinct(&self, keys: &mut DistinctRows);
    /// Borrow the accumulator for a previously resolved group.
    ///
    /// # Errors
    /// Returns a fault if the ordinal is outside the current group table.
    fn data<'a, T>(
        &self,
        groups: &'a mut Groups<T>,
        ordinal: GroupIndex,
    ) -> Result<&'a mut T, OperatorFault>;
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
    /// Keep only the first occurrence of a single `CellWord` using bijective hashing without reading output columns.
    fn first_word(&self, keys: &mut DistinctRows, word: CellWord, row: RowNumber) -> Occurrence;
}
