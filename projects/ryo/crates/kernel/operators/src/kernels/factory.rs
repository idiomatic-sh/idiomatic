//! Assemble a worker from independently chosen kernel policies.
use super::concepts::execution_policies::interface::ExecutionPoliciesServicePort;
use super::interface::KernelsServicePort;
use super::service::KernelsService;
use crate::compare::concepts::binding::interface::BindingServicePort;
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::compare::concepts::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort;
use crate::compare::interface::CompareServicePort;
use crate::kernels::concepts::select::interface::SelectServicePort;
use crate::kernels::concepts::select_uniqueness::interface::SelectUniquenessServicePort;
use crate::operator_catalog::collections::operators::interface::{
    OperatorBindings, OperatorSelection,
};
use crate::operator_catalog::types::OperatorCall;
use instrumentation::Instruments;

use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Select the worker's catalog, scalar implementation, dictionary and projection policies.
pub fn new<S, C, I, Binder, Select, Uniqueness, Ops, Fns, Catalog, Policies>(
    catalog: &Catalog,
    compare: C,
    binder: Binder,
    instruments: I,
    select: Select,
    uniqueness: Uniqueness,
    policies: Policies,
) -> impl KernelsServicePort<S, Selection = Fns>
+ use<S, C, I, Binder, Select, Uniqueness, Ops, Fns, Catalog, Policies>
where
    S: WorkerTablesServicePort,
    Policies: ExecutionPoliciesServicePort,
    Catalog: OperatorSelection<Items = Ops>,
    Select: SelectServicePort,
    Uniqueness: SelectUniquenessServicePort,
    C: CompareServicePort
        + EvaluationBindingServicePort
        + Clone
        + Send
        + Sync
        + ScalarBindingsServicePort<Selection = Fns>,
    I: Instruments,
    Binder: BindingServicePort,
    Ops: OperatorBindings<OperatorCall> + Clone + Send + Sync,
    Fns: ScalarSelectionServicePort + Clone + Send + Sync,
{
    KernelsService::new(
        catalog,
        compare,
        binder,
        instruments,
        select,
        uniqueness,
        policies,
    )
}
