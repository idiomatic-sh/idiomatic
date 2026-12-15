//! Construct an opened selection over the current worker.
use super::service::SelectionScanService;
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort;
use crate::kernels::concepts::selection_scan::interface::SelectionScanServicePort;
use crate::kernels::schema::SelectScratch;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use instrumentation::Instruments;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

/// Bind the owner supplying both the scalar worker and the inherited recording scope.
pub(crate) fn new<'scan, I, O, S, W, R>(
    owner: &'scan O,
    inputs: &'scan [S],
    resources: &'scan mut R,
    writer: &'scan mut W,
    scratch: SelectScratch<'scan>,
) -> impl SelectionScanServicePort<'scan> + 'scan
where
    I: Instruments,
    O: ObservationServicePort<Kit = I> + EvaluationBindingServicePort,
    S: TableRead,
    W: ProjectionWriterServicePort,
    R: FileResourcesServicePort,
{
    SelectionScanService::new(
        owner.operation_observer(),
        owner,
        inputs,
        resources,
        writer,
        scratch,
    )
}
