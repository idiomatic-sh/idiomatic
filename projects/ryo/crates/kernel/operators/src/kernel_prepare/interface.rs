//! Compile immutable kernel recipes using the supplied dictionary.
use crate::kernels::concepts::recipe::types::PreparedStep;
use crate::operator_catalog::collections::operators::interface::OperatorShape;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::types::PreparedProgram;
use crate::steps::types::PlanNodeId;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
/// Binds a logical operation into the record its worker will execute.
pub trait KernelPrepareServicePort: Clone + Send + Sync + OperatorShape<OperatorCall> {
    /// Bind a node’s input ordinals and literals for repeated execution.
    ///
    /// # Errors
    /// Returns the binding fault when the operation cannot resolve its arguments against these schemas.
    fn prepare(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &[&Shape],
        kind_words: &[CellWord],
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault>;
}
