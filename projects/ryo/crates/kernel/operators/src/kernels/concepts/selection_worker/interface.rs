//! Borrow the complete worker selection for a single scan.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::selection_paths::interface::SelectionPathsServicePort;
use crate::kernels::schema::SelectScratch;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

/// Bind the file-owned evaluator, reader set and projection state.
pub(crate) trait SelectionWorkerServicePort {
    /// Retained selection policy chosen at the edge.
    type Binding: SelectionBindingServicePort;
    /// Selection policy for all projections on this worker.
    fn selection(&self) -> &Self::Binding;
    /// Open paths with exclusive access to this projection's output and scratch.
    type Paths<'scan, S, W, R>: SelectionPathsServicePort
        + From<(
            &'scan Self,
            &'scan [S],
            &'scan mut R,
            &'scan mut W,
            SelectScratch<'scan>,
        )> + 'scan
    where
        Self: 'scan,
        S: TableRead + 'scan,
        W: ProjectionWriterServicePort + 'scan,
        R: FileResourcesServicePort + 'scan;
}
