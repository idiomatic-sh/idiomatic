//! Evaluate an already compiled operation using its borrowed scalar policy.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::types::RowNumber;

/// A bound conjunction or projection shares the cursors chosen by the compiler.
pub trait FlatRowsServicePort<Output> {
    /// Evaluate at the source row ordinals, in authored order.
    ///
    /// # Errors
    /// Propagates missing input, column access and scalar evaluation failures.
    fn evaluate(&mut self, rows: &[RowNumber]) -> Result<Output, OperatorFault>;
}

impl<E, Value> FlatRowsServicePort<Value> for E
where
    E: FnMut(&[RowNumber]) -> Result<Value, OperatorFault>,
{
    #[inline]
    fn evaluate(&mut self, rows: &[RowNumber]) -> Result<Value, OperatorFault> {
        self(rows)
    }
}
