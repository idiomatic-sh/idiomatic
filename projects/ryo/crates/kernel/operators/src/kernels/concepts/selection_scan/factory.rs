//! Construct an opened selection over the current worker.
use super::service::{SelectionPathsService, SelectionScanService};
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::band_binding::interface::{
    BandBindingServicePort, BandWorkerServicePort,
};
use crate::kernels::concepts::flat_eval::interface::FlatEvalServicePort;
use crate::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::selection_paths::interface::SelectionPathsServicePort;
use crate::kernels::concepts::selection_scan::interface::SelectionScanServicePort;
use crate::kernels::schema::SelectScratch;
use instrumentation::Instruments;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

/// Select paired-first dispatch and the nested band strategy for this worker.
pub fn new<I, B>(kit: I, bands: B) -> impl SelectionBindingServicePort + Clone + Send + Sync
where
    I: Instruments,
    B: BandBindingServicePort + Clone + Send + Sync,
{
    SelectionFactory { kit, bands }
}

/// A selection strategy shares its recorder and pair policy across requests.
#[derive(Clone)]
struct SelectionFactory<I, B> {
    /// Observer selected by the composition root.
    kit: I,
    /// Chosen dispatch for two source readers.
    bands: B,
}

impl<I: Instruments, B: BandBindingServicePort> SelectionBindingServicePort
    for SelectionFactory<I, B>
{
    type Band = B;
    fn bands(&self) -> &B {
        &self.bands
    }
    fn bind<'scan, P>(&'scan self, paths: P) -> impl SelectionScanServicePort<'scan> + 'scan
    where
        P: SelectionPathsServicePort + 'scan,
    {
        SelectionScanService::new(&self.kit, paths)
    }
}

/// Bind the worker supplying scalar evaluation and pair processing.
pub(crate) fn paths<'scan, O, S, W, R>(
    owner: &'scan O,
    inputs: &'scan [S],
    resources: &'scan mut R,
    writer: &'scan mut W,
    scratch: SelectScratch<'scan>,
) -> impl SelectionPathsServicePort + 'scan
where
    O: FlatEvalServicePort + EvaluationBindingServicePort + BandWorkerServicePort,
    S: TableRead,
    W: ProjectionWriterServicePort,
    R: FileResourcesServicePort,
{
    SelectionPathsService::new(owner, inputs, resources, writer, scratch)
}
