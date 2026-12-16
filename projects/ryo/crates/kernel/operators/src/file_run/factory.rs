//! Borrow a worker and both file ports together.
use super::interface::FileRunServicePort;
use super::service::FileRunService;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run::interface::RunServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Open the file session chosen by this worker's composition root.
pub fn new<'a, S, W, P, R>(
    worker: &'a mut W,
    inputs: &'a mut P,
    resources: &'a mut R,
) -> impl FileRunServicePort<Table = S::Table> + 'a
where
    S: WorkerTablesServicePort + 'a,
    W: RunServicePort<S>,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    let loan = W::File::from((worker, inputs, resources)).into();
    FileRunService::new(loan.observer, loan.demand)
}
