//! Append the interval between the selected endpoints in physical row order.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::Count;

/// Append the interval between the selected endpoints in physical row order.
pub(crate) trait SpanIntervalServicePort<'scan> {
    /// Validate the entire input before publishing the derived columns.
    fn append_interval(
        &mut self,
        operands: [ColumnNumber; 2],
        source_len: Count,
    ) -> Result<(), OperatorFault>;
}
