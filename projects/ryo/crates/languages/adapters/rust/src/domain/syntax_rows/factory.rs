//! Bind the file reader for this worker.

use super::interface::SyntaxRowsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;

/// Keep the caller's traversal policy and measurements across files.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
    view: impl FileViewServicePort + Clone + Send + Sync,
    elements: impl ryo_language::ElementReads + Clone + Send + Sync,
    cells: impl ryo_language::Cells + Clone + Send + Sync,
) -> impl SyntaxRowsServicePort + Clone + Send + Sync {
    super::service::SyntaxRowsService::new(
        instruments,
        super::types::SyntaxRowsPorts {
            view,
            elements,
            cells,
        },
    )
}
