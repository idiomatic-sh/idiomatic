//! Construct an opened selection over the current worker.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::selection_worker::interface::SelectionWorkerServicePort;

use super::interface::SelectionPathsServicePort;
use crate::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort;
use crate::kernels::schema::SelectScratch;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

use super::service::SelectionPathsService;

/// Bind the worker supplying scalar evaluation and pair processing.
pub(crate) fn new<'scan, O, B, S, W, R>(
    owner: &'scan O,
    policies: &'scan B,
    inputs: &'scan [S],
    resources: &'scan mut R,
    writer: &'scan mut W,
    scratch: SelectScratch<'scan>,
) -> impl SelectionPathsServicePort + 'scan
where
    O: SelectionWorkerServicePort,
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
