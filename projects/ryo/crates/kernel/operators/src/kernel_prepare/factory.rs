//! Bind one replacement into the worker's kernel selection.
use super::service::KernelPrepareService;
use crate::kernels::interface::KernelsServicePort;
use crate::operator_catalog::types::OperatorName;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Keep the same scalar vocabulary in both branches of the selected kernel set.
pub fn new<S, K, X>(
    primary: K,
    name: OperatorName,
    replacement: X,
    kit: impl Instruments,
) -> impl KernelsServicePort<S, Selection = K::Selection>
where
    S: WorkerTablesServicePort,
    K: KernelsServicePort<S>,
    X: KernelsServicePort<S, Selection = K::Selection>,
{
    KernelPrepareService::new(primary, name, replacement, kit)
}
