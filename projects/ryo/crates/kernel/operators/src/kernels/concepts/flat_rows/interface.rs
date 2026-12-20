//! Evaluate an already compiled operation using its borrowed scalar policy.
use crate::kernels::concepts::flat_eval::schema::FlatVerdict;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::types::{CellWord, RowNumber};

/// Nominal output domain of a compiled row evaluator.
pub trait FlatRowOutputServicePort {}

impl FlatRowOutputServicePort for FlatVerdict {}
impl FlatRowOutputServicePort for CellWord {}
impl FlatRowOutputServicePort for RowNumber {}

/// A bound conjunction or projection shares the cursors chosen by the compiler.
pub trait FlatRowsServicePort {
    /// A conjunction returns a verdict and a projection returns one cell.
    type Output: FlatRowOutputServicePort;
    /// Evaluate at the source row ordinals, in authored order.
    ///
    /// # Errors
    /// Propagates missing input, column access and scalar evaluation failures.
    fn evaluate(&mut self, rows: &[RowNumber]) -> Result<Self::Output, OperatorFault>;
}

impl<E, Value> FlatRowsServicePort for E
where
    Value: FlatRowOutputServicePort,
    E: FnMut(&[RowNumber]) -> Result<Value, OperatorFault>,
{
    type Output = Value;
    #[inline]
    fn evaluate(&mut self, rows: &[RowNumber]) -> Result<Self::Output, OperatorFault> {
        self(rows)
    }
}
