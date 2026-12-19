//! Append both endpoint columns for the selected span.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::ColumnNumber;

/// Append both endpoint columns for the selected span.
pub(crate) trait SpanEndpointsServicePort<'scan> {
    /// Validate the entire input before publishing the derived columns.
    fn append_endpoints(&mut self, column: ColumnNumber) -> Result<(), OperatorFault>;
}
