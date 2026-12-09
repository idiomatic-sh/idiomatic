//! Compile immutable kernel recipes using the supplied dictionary.
/// Binds a logical operation into the record its worker will execute.
pub trait KernelPrepare: Clone + Send + Sync {
    /// Bind a node’s input ordinals and literals for repeated execution.
    ///
    /// # Errors
    /// Returns the binding fault when the operation cannot resolve its arguments against these schemas.
    fn prepare(
        &self,
        program: &crate::prepare::types::PreparedProgram,
        node: crate::prepare::concepts::steps::types::PlanNodeId,
        inputs: &[&ryo_table::Shape],
        kind_words: &[ryo_table::CellWord],
        symbols: &mut impl ryo_symbols::Intern,
    ) -> Result<
        crate::kernels::concepts::recipe::types::PreparedStep,
        crate::operator_catalog::errors::OperatorFault,
    >;
}

/// Crate-internal kernel collaborator access implemented by `KernelsService`.
pub(crate) trait KernelOps: KernelPrepare {
    /// Scalar comparison binder used by select and antijoin kernels.
    type Compare: crate::compare::concepts::binding::interface::ScalarCompare;
    /// Measurement handle returned when entering a kernel point.
    type Span;
    /// Borrow the injected scalar comparison service.
    fn scalar_compare(&self) -> &Self::Compare;
    /// Enter a kernel-internal measurement point.
    fn enter_point(&self, point: crate::run::types::OperatorsPoint) -> Self::Span;
    /// Leave a kernel-internal measurement point.
    fn leave_point(&self, start: Self::Span);
}
