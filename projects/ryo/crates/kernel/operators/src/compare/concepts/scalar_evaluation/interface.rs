//! Evaluate a prepared row or file without selecting new collaborators.
use crate::compare::schema::FileDecision;
use crate::compare::schema::ScalarCell;
use crate::compare::types::{AnswerBank, Scalar};
use crate::operands::types::FileDomain;
use crate::operator_catalog::errors::OperatorFault;
use crate::scalar_match::interface::ScalarMatchServicePort;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::types::{CellWord, RowNumber};
/// Resolve, order and test values without passing the dictionary between operations.
pub trait ScalarEvaluationServicePort: ScalarMatchServicePort {
    /// Open one scan over the supplied column readers and reusable worker answers.
    fn row_evaluator<'a, C, T>(&'a mut self) -> impl RowConstructorServicePort<'a, C, T>
    where
        C: ColumnRead + 'a,
        T: AsRef<[C]> + 'a;
    /// Evaluate a file-constant term independently of row state.
    ///
    /// # Errors
    /// Returns the original binding or evaluation error for invalid operands.
    fn evaluate_file(&mut self, term: &Scalar, file: CellWord)
    -> Result<ScalarCell, OperatorFault>;
    /// Find the first conjunct that rejects this file without reading rows.
    fn file_rejection<'a>(
        &mut self,
        predicate: &'a Scalar,
        file: CellWord,
        file_domain: FileDomain,
    ) -> FileDecision<'a>;
}

/// Bind column readers once and supply only the expression and positions per row.
pub trait RowConstructorServicePort<'a, C: 'a, T: AsRef<[C]> + 'a = Vec<C>>:
    FnOnce(&'a [T], &'a mut AnswerBank) -> Self::Evaluate
{
    /// The evaluator owns the scan borrows until its final invocation.
    type Evaluate: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'a;
}
impl<'a, C: 'a, T: AsRef<[C]> + 'a, F, U> RowConstructorServicePort<'a, C, T> for F
where
    F: FnOnce(&'a [T], &'a mut AnswerBank) -> U,
    U: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'a,
{
    type Evaluate = U;
}
