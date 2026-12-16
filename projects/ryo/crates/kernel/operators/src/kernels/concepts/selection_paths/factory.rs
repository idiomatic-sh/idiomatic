//! Construct an opened selection over the current worker.
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;

use super::interface::SelectionPathsServicePort;
use crate::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::types::SelectScratch;
use crate::observation::interface::ObservationServicePort;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

use super::service::SelectionPathsService;

/// Borrow the worker's evaluator and grouping policy alongside the chosen scan binding.
/// Supply the same binding when opening the scan so both paths share its compiler.
pub fn new<'scan, O, B, S, W, R>(
    owner: &'scan O,
    policies: &'scan B,
    inputs: &'scan [S],
    resources: &'scan mut R,
    writer: &'scan mut W,
    scratch: SelectScratch<'scan>,
) -> impl SelectionPathsServicePort + 'scan
where
    O: EvaluationBindingServicePort + GroupWorkerServicePort + ObservationServicePort,
    B: SelectionBindingServicePort,
    S: TableRead,
    W: ProjectionWriterServicePort,
    R: FileResourcesServicePort,
{
    SelectionPathsService::new(
        owner.operation_observer(),
        owner,
        policies,
        inputs,
        resources,
        writer,
        scratch,
    )
}
