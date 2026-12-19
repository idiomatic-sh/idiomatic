//! Execute worklist arguments in their original source order.
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::WorklistArguments;
use crate::steps::types::SourceOrdinal;
use ryo_table::table::schema::Shape;

/// Resolve the three source roles from the prepared plan.
pub(crate) trait WorklistExecutionServicePort {
    /// Run the selected kernel after checking all source positions.
    fn run_worklist(
        &mut self,
        arguments: &WorklistArguments,
        shapes: &[Shape],
        positions: [SourceOrdinal; 3],
    ) -> Result<(), OperatorFault>;
}
