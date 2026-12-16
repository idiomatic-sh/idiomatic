//! Open the production file operations selected by the fixture's worker.
use ryo_operators::file_resources::interface::FileResourcesServicePort;
use ryo_operators::frame_owner::types::FrameLoan;
use ryo_operators::plan_inputs::interface::PlanInputsServicePort;
use ryo_operators::run::types::FileBuffers;
use ryo_operators::stops::interface::StopsServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Borrow the fixture's selected decision with the same prefix and file ports.
pub(crate) fn stop_file<'a, S, W, P, R>(
    owner: &'a W,
    frame: FrameLoan<&'a mut FileBuffers<S>>,
    inputs: &'a P,
    resources: &'a mut R,
) -> W::File<'a, P, R>
where
    S: WorkerTablesServicePort + 'a,
    W: StopsServicePort<S>,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    W::File::from((owner.decision(), owner.prefix(), frame, inputs, resources))
}
