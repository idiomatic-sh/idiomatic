//! Evaluate an already compiled operation using its borrowed scalar policy.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::types::RowNumber;

/// A bound conjunction or projection shares the cursors chosen by the compiler.
pub(crate) trait FlatRowsServicePort {
    /// A conjunction returns a verdict and a projection returns one cell.
    type Output;
    /// Evaluate at the source row ordinals, in authored order.
    fn evaluate(&mut self, rows: &[RowNumber]) -> Result<Self::Output, OperatorFault>;
}

impl<E, Value> FlatRowsServicePort for E
where
    E: FnMut(&[RowNumber]) -> Result<Value, OperatorFault>,
{
    type Output = Value;
    #[inline]
    fn evaluate(&mut self, rows: &[RowNumber]) -> Result<Self::Output, OperatorFault> {
        self(rows)
    }
}
