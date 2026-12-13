//! Validate operand addresses and span kinds before a scan.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::ColumnNumber;

/// Validate operand addresses and span kinds before a scan.
pub(crate) trait SpanOperands {
    /// Check all addresses before reading any cell kind, retaining the first missing ordinal.
    fn require_spans<const N: usize>(
        &self,
        operands: [ColumnNumber; N],
    ) -> Result<(), OperatorFault>;
}
