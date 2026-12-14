//! Bind the file reader for this worker.

use super::interface::AttributePathsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;

/// Keep the caller's traversal policy and measurements across files.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
    view: impl FileViewServicePort + Send + Sync,
    elements: impl ryo_language::ElementReads + Send + Sync,
    cells: impl ryo_language::Cells + Send + Sync,
) -> impl AttributePathsServicePort + Send + Sync {
    super::service::AttributePathsService::new(instruments, view, elements, cells)
}
