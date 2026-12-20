//! Execute bound register programs with the caller's worker policy.
use crate::compare::schema::{FileDecision, ScalarCell};
use crate::compare::types::{AnswerBank, Scalar};
use crate::kernels::concepts::flat_eval::schema::ScalarProgram;
use crate::operands::types::FileDomain;
use crate::operator_catalog::errors::OperatorFault;
use crate::scalar_match::interface::ScalarMatchServicePort;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::types::{CellWord, RowNumber};

/// Bind the worker's cache once per scan.
pub trait ScalarVmServicePort: ScalarMatchServicePort {
    /// The worker's execution policy, borrowed for one scan.
    type Machine<'a>: RegisterMachineServicePort + 'a
    where
        Self: 'a;

    /// Reuse registers and match results across programs and rows.
    fn row_machine<'a>(&'a mut self, answers: &'a mut AnswerBank) -> Self::Machine<'a>;
    /// Compile with the file word in every column position.
    ///
    /// # Errors
    /// Returns the first fault on the executed path.
    fn run_file(&mut self, term: &Scalar, file: CellWord) -> Result<ScalarCell, OperatorFault>;
    /// Find the first rejecting file-constant conjunct.
    fn file_rejection<'a>(
        &mut self,
        predicate: &'a Scalar,
        file: CellWord,
        file_domain: FileDomain,
    ) -> FileDecision<'a>;
}

/// Execute only bytecode. All column readers are already bound.
pub trait RegisterMachineServicePort {
    /// Return register zero, or true for an empty conjunction.
    ///
    /// # Errors
    /// Propagates the first reached fault without evaluating skipped operands.
    fn execute_program<C>(
        &mut self,
        code: &ScalarProgram<'_, C>,
        rows: &[RowNumber],
    ) -> Result<ScalarCell, OperatorFault>
    where
        C: ColumnRead;
}
