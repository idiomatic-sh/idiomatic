//! Assemble a worker from independently chosen kernel policies.
use super::service::KernelsService;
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

/// Select the worker's catalog, scalar implementation, dictionary and projection policies.
pub fn new<C, I, Words, Select, Uniqueness, Ops, Fns>(
    catalog: &impl OperatorSelection<Items = Ops>,
    compare: C,
    dictionaries: Words,
    instruments: I,
    select: Select,
    uniqueness: Uniqueness,
) -> KernelsService<C, I, Words, Select, Uniqueness, Ops, Fns>
where
    Select: SelectServicePort,
    Uniqueness: SelectUniquenessServicePort,
    C: CompareServicePort + Clone + Send + Sync + ScalarBindingsServicePort<Selection = Fns>,
    I: Instruments,
    Words: InternServicePort,
    Ops: OperatorBindings<OperatorCall> + Clone + Send + Sync,
    Fns: ScalarSelectionServicePort + Clone + Send + Sync,
{
    let items = compare.selected_functions().clone();
    KernelsService {
        compare,
        dictionaries,
        operators: catalog.selected_operators().clone(),
        select,
        uniqueness,
        items,
        instruments,
    }
}
