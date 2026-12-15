//! Compile immutable kernel recipes using the supplied dictionary.
use crate::kernels::types::PreparedStep;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::types::PreparedProgram;
use crate::steps::types::PlanNodeId;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
/// Binds a logical operation into the record its worker will execute.
pub trait KernelPrepareServicePort:
    Clone + Send + Sync + OperatorShapeServicePort<OperatorCall>
{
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

/// Resolve an operator schema while preparing a logical graph.
pub trait OperatorShapeServicePort<Call> {
    /// Compute the output shape of the supplied call.
    ///
    /// # Errors
    /// Returns the shape fault from the selected kernel.
    fn shape_of(&self, call: &Call, inputs: &[&Shape]) -> Result<Shape, OperatorFault>;
}
