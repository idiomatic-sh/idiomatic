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
    /// Resolve a row against the worker's current columns and answer cache.
    ///
    /// # Errors
    /// Returns the original binding or evaluation error for invalid operands.
    fn evaluate_row<Col>(
        &mut self,
        term: &Scalar,
        columns: &[Vec<Col>],
        rows: &[RowNumber],
        answers: &mut AnswerBank,
    ) -> Result<ScalarCell, OperatorFault>
    where
        Col: ColumnRead;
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
