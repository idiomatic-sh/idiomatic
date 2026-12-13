//! Read an ordered input in physical or semantic order.
use crate::operator_catalog::collections::operators::ordered_match::types::NumericKey;
use crate::operator_catalog::collections::operators::ordered_match::types::OrderedKey;
use crate::operator_catalog::collections::operators::ordered_match::types::OrderedRow;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{ColumnNumber, RowHit, RowNumber};

/// Read an ordered input in physical or semantic order.
pub(crate) trait OrderedScan {
    /// Visit matching rows in physical order, validating the order column first.
    fn visit(
        &mut self,
        includes: impl Fn(RowNumber) -> RowHit,
        accept: impl FnMut(OrderedRow) -> Result<(), OperatorFault>,
    ) -> Result<(), OperatorFault>;
    /// Retain one descriptor per row and sort by semantic key and signed order.
    fn ordered_rows<K>(
        &mut self,
        key: impl FnMut(RowNumber) -> Result<K, OperatorFault>,
    ) -> Result<Vec<OrderedKey<K>>, OperatorFault>
    where
        K: Ord;
    /// Pack the signed lexicographic order of two numeric columns into one sortable scalar.
    fn numeric_pair(
        &mut self,
        columns: [ColumnNumber; 2],
    ) -> Result<Vec<OrderedKey<NumericKey>>, OperatorFault>;
}
