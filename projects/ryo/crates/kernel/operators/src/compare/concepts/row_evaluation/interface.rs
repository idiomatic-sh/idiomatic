//! The `row_evaluation` contract.

use crate::compare::schema::ScalarCell;
use crate::compare::types::Scalar;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::types::RowNumber;

/// A scan with the column readers and answer bank bound for its whole lifetime.
pub(crate) trait RowEvaluationServicePort {
    /// Evaluate one expression at the current source positions.
    fn evaluate_row(
        &mut self,
        term: &Scalar,
        rows: &[RowNumber],
    ) -> Result<ScalarCell, OperatorFault>;
}
