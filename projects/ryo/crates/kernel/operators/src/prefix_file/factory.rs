//! Open the implementation selected by the prefix policy.
use super::interface::PrefixFileServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix::interface::PrefixServicePort;
use crate::run::types::FileBuffers;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Borrow the worker and file resources together until this shortcut completes.
pub fn new<'a, W, S, D, R>(
    worker: &'a W,
    buffers: &'a mut FileBuffers<S>,
    inputs: &'a D,
    resources: &'a mut R,
) -> impl PrefixFileServicePort<Table = S::Table> + 'a
where
    W: PrefixServicePort,
    S: WorkerTablesServicePort + 'a,
    D: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    W::File::from((worker, buffers, inputs, resources))
}
