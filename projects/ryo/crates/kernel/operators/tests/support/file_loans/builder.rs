//! Open the production file operations selected by the fixture's worker.
use ryo_operators::file_resources::interface::FileResourcesServicePort;
use ryo_operators::plan_inputs::interface::PlanInputsServicePort;
use ryo_operators::prefix::interface::PrefixSelectionServicePort;
use ryo_operators::run::types::{FileBuffers, NativeExtent};
use ryo_operators::steps::types::RelationInput;
use ryo_operators::stop_file::interface::StopFileServicePort;
use ryo_operators::stops::interface::StopsServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Bind the fixture's extent source to the scan selected by its worker.
pub(crate) fn prefix_pass<W, F>(selection: W, resolve: F) -> W::Pass<F>
where
    W: PrefixSelectionServicePort,
    F: FnMut(RelationInput) -> NativeExtent,
{
    W::Pass::from((selection, resolve))
}

/// Borrow the fixture's selected decision with the same prefix and file ports.
pub(crate) fn stop_file<'a, S, W, P, R>(
    owner: &'a W,
    buffers: &'a mut FileBuffers<S>,
    inputs: &'a P,
    resources: &'a mut R,
) -> <W::Decision as StopFileServicePort>::File<'a, W::Prefix, S, P, R>
where
    S: WorkerTablesServicePort + 'a,
    W: StopsServicePort<S>,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    <W::Decision as StopFileServicePort>::File::from((
        owner.decision(),
        owner.prefix(),
        buffers,
        inputs,
        resources,
    ))
}
