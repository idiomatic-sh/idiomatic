//! Borrow the binding policies selected for this worker.
use super::interface::RecipeBindingServicePort;
use super::service::RecipeBindingService;
use crate::compare::concepts::binding::interface::BindingServicePort;
use crate::compare::concepts::kernel_binding::interface::KernelBindingServicePort;
use crate::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort;
use crate::compare::interface::CompareServicePort;
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::kernels::concepts::execution_policies::interface::ExecutionPoliciesServicePort;
use crate::kernels::concepts::select_uniqueness::interface::SelectUniquenessServicePort;
use crate::kernels::concepts::selection_compiler::interface::SelectionCompilerServicePort;
use crate::kernels::service::KernelsService;
use crate::kernels::types::PreparedStep;
use crate::operator_catalog::collections::operators::interface::OperatorBindings;
use crate::operator_catalog::collections::operators::interface::OperatorRecipeServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::types::PreparedProgram;
use crate::steps::types::PlanNodeId;
use instrumentation::Instruments;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;

/// Bind with the worker's recorder and its original catalog, comparison and projection choices.
pub(crate) fn new<W>(worker: &W) -> impl RecipeBindingServicePort + '_
where
    W: KernelBindingServicePort
        + ObservationServicePort
        + SelectionCompilerServicePort
        + OperatorRecipeServicePort<OperatorCall>,
{
    RecipeBindingService::new(
        worker.operation_observer(),
        worker.select_resolver(),
        worker.comparison(),
        worker,
        worker,
    )
}

impl<
    Policies: ExecutionPoliciesServicePort,
    Select: Clone + Send + Sync,
    Uniqueness: SelectUniquenessServicePort,
    C: CompareServicePort + Clone + Send + Sync,
    I: Instruments,
    Ops: OperatorBindings<OperatorCall> + Clone + Send + Sync,
    Fns: ScalarSelectionServicePort + Clone + Send + Sync,
    Binder: BindingServicePort,
> KernelPrepareServicePort for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
where
    Self: SelectionCompilerServicePort,
{
    fn prepare(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &[&Shape],
        kind_words: &[CellWord],
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault> {
        new(self).bind(program, node, inputs, kind_words, symbols)
    }
}
