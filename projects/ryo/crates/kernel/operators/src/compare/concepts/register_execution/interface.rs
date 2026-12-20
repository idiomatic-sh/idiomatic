//! Execute scalar bytecode up to the next translated read or return.
use crate::compare::schema::{AnswerCache, ScalarCell};
use crate::compare::types::Function;
use crate::kernels::concepts::flat_eval::schema::{ColumnRequest, Register, ScalarProgram};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::types::{Count, RowNumber};
use std::ops::ControlFlow;

/// Register operations shared by the file evaluator and its row machine.
pub(crate) trait RegisterExecutionServicePort {
    /// Reset control flow before the first instruction.
    fn start_program(&mut self);
    /// Store the result of a completed instruction, including a translated read.
    fn store(&mut self, dst: Register, value: ScalarCell) -> Result<(), OperatorFault>;
    /// Resolve the next function before dispatching it.
    fn prepare_call(&mut self, function: Function, count: Count) -> Result<(), OperatorFault>;
    /// Consume the pending call and evaluate its register window.
    fn call(
        &mut self,
        function: Function,
        dst: Register,
        count: Count,
        cache: &mut AnswerCache<'_>,
    ) -> Result<ScalarCell, OperatorFault>;
    /// Run to completion or until the scan needs to supply a translated cell.
    fn run(
        &mut self,
        code: &ScalarProgram<'_>,
        rows: &[RowNumber],
        cache: AnswerCache<'_>,
    ) -> Result<ControlFlow<ScalarCell, ColumnRequest>, OperatorFault>;
}
