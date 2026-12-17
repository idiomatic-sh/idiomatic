//! Bind the selected paths to an open projection scan.
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::selection_paths::interface::SelectionPathsServicePort;
use crate::kernels::types::SelectScratch;
use instrumentation::Instruments;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

/// Bind the selected recorder to a projection scan for the duration of its worker loan.
pub trait SelectionPathsBindingServicePort: Clone + Send + Sync {
    /// Instrumentation supplied by the composition root.
    type Kit: Instruments;
    /// Recorder shared by each borrowed session.
    fn observer(&self) -> &Self::Kit;
    /// Open a projection scan without choosing collaborators during the operation.
    type Session<'a, O, B, S, W, R>: SelectionPathsServicePort
        + From<(
            &'a Self,
            &'a O,
            &'a B,
            &'a [S],
            &'a mut R,
            &'a mut W,
            SelectScratch<'a>,
        )> + 'a
    where
        Self: 'a,
        O: EvaluationBindingServicePort + GroupWorkerServicePort + 'a,
        B: SelectionBindingServicePort + 'a,
        S: TableRead + 'a,
        W: ProjectionWriterServicePort + 'a,
        R: FileResourcesServicePort + 'a;
}
