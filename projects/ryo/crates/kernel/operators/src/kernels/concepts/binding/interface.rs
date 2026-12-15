//! Compile immutable kernel recipes using the supplied dictionary.
/// Binds a logical operation into the record its worker will execute.
pub trait KernelPrepare:
    Clone
    + Send
    + Sync
    + crate::operator_catalog::collections::operators::interface::OperatorShape<
        crate::operator_catalog::types::OperatorCall,
    >
{
    /// Bind a node’s input ordinals and literals for repeated execution.
    ///
    /// # Errors
    /// Returns the binding fault when the operation cannot resolve its arguments against these schemas.
    fn prepare(
        &self,
        program: &crate::prepare::types::PreparedProgram,
        node: crate::steps::types::PlanNodeId,
        inputs: &[&ryo_table::table::schema::Shape],
        kind_words: &[ryo_table::table::types::CellWord],
        symbols: &mut ryo_symbols::intern::types::Dictionary,
    ) -> Result<
        crate::kernels::concepts::recipe::types::PreparedStep,
        crate::operator_catalog::errors::OperatorFault,
    >;
}
