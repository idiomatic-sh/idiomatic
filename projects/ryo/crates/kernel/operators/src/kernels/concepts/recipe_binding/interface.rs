//! Bind a node to a reusable worker recipe.
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::kernel_prepare::interface::OperatorShapeServicePort;
use crate::kernel_prepare::types::PreparedStep;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::types::PreparedProgram;
use crate::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::steps::types::PlanNodeId;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;

/// Resolve operation arguments with the selected catalog and predicate compiler.
pub trait RecipeBindingServicePort:
    Clone
    + Send
    + Sync
    + OperatorShapeServicePort<OperatorCall>
    + ScalarBindingsServicePort
    + EvaluationBindingServicePort
{
    /// Reuse worker state or compile a fresh recipe.
    ///
    /// # Errors
    /// Returns the binding fault for missing inputs or unresolved columns.
    fn bind(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &[&Shape],
        kind_words: &[CellWord],
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault>;
}
