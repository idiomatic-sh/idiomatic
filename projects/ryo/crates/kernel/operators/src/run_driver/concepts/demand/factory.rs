//! Borrow the recursive producer driver for this file.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run::types::FileBuffers;
use crate::run_driver::interface::RunDriverServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Use the driver's selected implementation for all requests on this frame.
pub fn new<'a, S, D, P, R>(
    driver: &'a D,
    buffers: &'a mut FileBuffers<S>,
    inputs: &'a mut P,
    resources: &'a mut R,
) -> D::Demand<'a, P, R>
where
    S: WorkerTablesServicePort,
    D: RunDriverServicePort<S>,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    D::Demand::from((driver, buffers, inputs, resources))
}
