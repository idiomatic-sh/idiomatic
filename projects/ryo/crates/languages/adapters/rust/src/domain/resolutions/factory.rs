//! Bind the file reader for this worker.

use super::interface::ResolutionsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;

/// Keep the caller's traversal policy and measurements across files.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
    view: impl FileViewServicePort + Send + Sync,
    elements: impl ryo_language::ElementReads + Send + Sync,
    cells: impl ryo_language::Cells + Send + Sync,
    references: impl crate::domain::references::interface::ReferencesServicePort + Send + Sync,
    declarations: impl crate::domain::declarations::interface::Declarations + Send + Sync,
) -> impl ResolutionsServicePort + Send + Sync {
    super::service::ResolutionsService::new(
        instruments,
        view,
        elements,
        cells,
        references,
        declarations,
    )
}
