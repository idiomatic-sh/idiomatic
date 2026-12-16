//! Construct an opened selection over the current worker.
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::selection_worker::interface::SelectionWorkerServicePort;

use crate::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort;
use crate::kernels::schema::SelectScratch;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use instrumentation::Instruments;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

use super::service::SelectionPathsService;

/// Bind the worker supplying scalar evaluation and pair processing.
pub(crate) fn new<'scan, I, O, S, W, R>(
    kit: &'scan I,
    owner: &'scan O,
    inputs: &'scan [S],
    resources: &'scan mut R,
    writer: &'scan mut W,
    scratch: SelectScratch<'scan>,
) -> SelectionPathsService<'scan, I, O, S, W, R>
where
    I: Instruments,
    O: EvaluationBindingServicePort + SelectionWorkerServicePort + GroupWorkerServicePort,
    S: TableRead,
    W: ProjectionWriterServicePort,
    R: FileResourcesServicePort,
{
    SelectionPathsService::new(kit, owner, inputs, resources, writer, scratch)
}

impl<'a, O, S, W, R> From<(&'a O, &'a [S], &'a mut R, &'a mut W, SelectScratch<'a>)>
    for SelectionPathsService<'a, O::Kit, O, S, W, R>
where
    O: ObservationServicePort
        + EvaluationBindingServicePort
        + SelectionWorkerServicePort
        + GroupWorkerServicePort,
    S: TableRead,
    W: ProjectionWriterServicePort,
    R: FileResourcesServicePort,
{
    fn from(
        (owner, inputs, resources, writer, scratch): (
            &'a O,
            &'a [S],
            &'a mut R,
            &'a mut W,
            SelectScratch<'a>,
        ),
    ) -> Self {
        new(
            owner.operation_observer(),
            owner,
            inputs,
            resources,
            writer,
            scratch,
        )
    }
}
