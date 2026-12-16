//! Construct an opened selection over the current worker.
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::band_worker::interface::BandWorkerServicePort;
use crate::kernels::concepts::flat_eval::interface::FlatEvalServicePort;
use crate::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort;
use crate::kernels::schema::SelectScratch;
use instrumentation::Instruments;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

use super::interface::SelectionPathsServicePort;
use super::service::SelectionPathsService;

/// Bind the worker supplying scalar evaluation and pair processing.
pub(crate) fn new<'scan, I, O, S, W, R>(
    kit: &'scan I,
    owner: &'scan O,
    inputs: &'scan [S],
    resources: &'scan mut R,
    writer: &'scan mut W,
    scratch: SelectScratch<'scan>,
) -> impl SelectionPathsServicePort + 'scan
where
    I: Instruments,
    O: FlatEvalServicePort + EvaluationBindingServicePort + BandWorkerServicePort,
    S: TableRead,
    W: ProjectionWriterServicePort,
    R: FileResourcesServicePort,
{
    SelectionPathsService::new(kit, owner, inputs, resources, writer, scratch)
}
