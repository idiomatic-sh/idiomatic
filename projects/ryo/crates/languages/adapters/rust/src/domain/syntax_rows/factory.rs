//! Bind the file reader for this worker.
use super::interface::SyntaxRowsServicePort;
use super::service::SyntaxRowsService;
use super::types::SyntaxRowsPorts;
use crate::domain::file_view::interface::FileViewServicePort;
use ryo_language::CellsServicePort as Cells;
use ryo_language::Instruments;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as ElementReads;

/// Keep the caller's traversal policy and measurements across files.
pub(crate) fn new(
    instruments: impl Instruments,
    view: impl FileViewServicePort + Clone + Send + Sync,
    elements: impl ElementReads + Clone + Send + Sync,
    cells: impl Cells + Clone + Send + Sync,
) -> impl SyntaxRowsServicePort + Clone + Send + Sync {
    SyntaxRowsService::new(
        instruments,
        SyntaxRowsPorts {
            view,
            elements,
            cells,
        },
    )
}
