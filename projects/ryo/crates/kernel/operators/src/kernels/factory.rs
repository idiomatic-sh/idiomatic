//! Assemble a worker from independently chosen kernel policies.
use super::interface::KernelsServicePort;
use super::service::KernelsService;
use crate::compare::collections::functions::interface::ScalarFamily;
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
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Select the worker's catalog, scalar implementation, dictionary and projection policies.
pub fn new<S, C, I, Words, Select, Uniqueness, Ops, Fns, Catalog>(
    catalog: &Catalog,
    compare: C,
    dictionaries: Words,
    instruments: I,
    select: Select,
    uniqueness: Uniqueness,
) -> impl KernelsServicePort<S>
+ ScalarFamily<Selection = Fns>
+ use<S, C, I, Words, Select, Uniqueness, Ops, Fns, Catalog>
where
    S: WorkerTablesServicePort,
    Catalog: OperatorSelection<Items = Ops>,
    Select: SelectServicePort,
    Uniqueness: SelectUniquenessServicePort,
    C: CompareServicePort + Clone + Send + Sync + ScalarBindingsServicePort<Selection = Fns>,
    I: Instruments,
    Words: InternServicePort,
    Ops: OperatorBindings<OperatorCall> + Clone + Send + Sync,
    Fns: ScalarSelectionServicePort + Clone + Send + Sync,
{
    KernelsService::new(
        catalog,
        compare,
        dictionaries,
        instruments,
        select,
        uniqueness,
    )
}
