//! Readers and the answer cache remain bound for the entire scan.
use crate::compare::schema::ScalarCell;
use crate::compare::types::Scalar;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::types::RowNumber;

/// Evaluate expressions left to right at the supplied positions.
pub(crate) trait RowEvaluationServicePort {
    /// Preserve the first fault encountered while evaluating the expression.
    fn evaluate_row(
        &mut self,
        term: &Scalar,
        rows: &[RowNumber],
    ) -> Result<ScalarCell, OperatorFault>;
}
