//! Borrow the file through the policy chosen by the caller.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run::types::FileBuffers;
use crate::stops::interface::{StopDecisionServicePort, StopsServicePort};
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Bind the policy to inputs and state for the lifetime of one file.
pub fn new<'a, S, W, P, R>(
    owner: &'a W,
    buffers: &'a mut FileBuffers<S>,
    inputs: &'a P,
    resources: &'a mut R,
) -> impl StopDecisionServicePort + 'a
where
    S: WorkerTablesServicePort + 'a,
    W: StopsServicePort<S>,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    W::Decision::from((owner, buffers, inputs, resources))
}
