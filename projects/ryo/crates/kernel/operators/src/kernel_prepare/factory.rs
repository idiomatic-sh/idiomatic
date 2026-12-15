//! Bind one replacement into the worker's kernel selection.
use super::service::KernelPrepareService;
use crate::compare::collections::functions::interface::ScalarFamily;
use crate::kernels::interface::KernelsServicePort;
use crate::operator_catalog::types::OperatorName;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Keep the same scalar vocabulary in both branches of the selected kernel set.
pub(crate) fn new<S, K, X>(
    primary: K,
    name: OperatorName,
    replacement: X,
    kit: impl Instruments,
) -> impl KernelsServicePort<S> + ScalarFamily<Selection = K::Selection>
where
    S: WorkerTablesServicePort,
    K: KernelsServicePort<S> + ScalarFamily,
    X: KernelsServicePort<S> + ScalarFamily<Selection = K::Selection>,
{
    KernelPrepareService::new(primary, name, replacement, kit)
}
