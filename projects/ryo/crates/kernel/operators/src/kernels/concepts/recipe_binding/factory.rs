//! Retain the selected binding dependencies for every worker recipe.
use super::interface::RecipeBindingServicePort;
use super::service::RecipeBindingService;
use crate::compare::concepts::binding::interface::BindingServicePort;
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::compare::interface::CompareServicePort;
use crate::kernels::types::SelectionPolicies;
use crate::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::scalar_selection::interface::ScalarSelectionServicePort;

use crate::kernels::concepts::select_uniqueness::interface::SelectUniquenessServicePort;
use crate::kernels::concepts::selection_access::interface::SelectionAccessServicePort;
use crate::operator_catalog::concepts::operator_bindings::interface::OperatorBindingsServicePort;
use crate::operator_catalog::concepts::operator_selection::interface::OperatorSelectionServicePort;
use crate::operator_catalog::concepts::select_execution::interface::SelectExecutionServicePort;
use instrumentation::Instruments;

/// Select the worker's catalog, scalar implementation, dictionary and projection policies.
pub fn new<C, I, Binder, Select, Uniqueness, Ops, Fns, Catalog, Planner>(
    catalog: &Catalog,
    compare: C,
    binder: Binder,
    instruments: I,
    select: SelectionPolicies<Planner, Select>,
    uniqueness: Uniqueness,
) -> impl RecipeBindingServicePort<Selection = Fns>
+ use<C, I, Binder, Select, Uniqueness, Ops, Fns, Catalog, Planner>
where
    Catalog: OperatorSelectionServicePort<Items = Ops>,
    Planner: SelectExecutionServicePort,
    Select: SelectionAccessServicePort,
    Uniqueness: SelectUniquenessServicePort,
    C: CompareServicePort
        + EvaluationBindingServicePort
        + Clone
        + Send
        + Sync
        + ScalarBindingsServicePort<Selection = Fns>,
    I: Instruments,
    Binder: BindingServicePort,
    Ops: OperatorBindingsServicePort + Clone + Send + Sync,
    Fns: ScalarSelectionServicePort + Clone + Send + Sync,
{
    RecipeBindingService::new(catalog, compare, binder, instruments, select, uniqueness)
}
