//! Borrow the complete worker selection for a single scan.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort;
use crate::kernels::concepts::selection_scan::interface::SelectionScanServicePort;
use crate::kernels::schema::SelectScratch;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

/// Bind the file-owned evaluator, reader set and projection state.
pub(crate) trait SelectionBindingServicePort {
    /// The returned scan borrows the selected writer until its last output.
    fn selection<'scan, S, W, R>(
        &'scan self,
        inputs: &'scan [S],
        resources: &'scan mut R,
        writer: &'scan mut W,
        scratch: SelectScratch<'scan>,
    ) -> impl SelectionScanServicePort<'scan> + 'scan
    where
        S: TableRead,
        W: ProjectionWriterServicePort,
        R: FileResourcesServicePort;
}
