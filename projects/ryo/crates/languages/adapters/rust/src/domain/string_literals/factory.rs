//! Bind the file reader for this worker.

use super::interface::StringLiteralsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;

/// Keep the caller's traversal policy and measurements across files.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
    view: impl FileViewServicePort + Send + Sync,
    elements: impl ryo_language::ElementReads + Send + Sync,
    cells: impl ryo_language::Cells + Send + Sync,
    scopes: impl crate::domain::scopes::interface::ScopesServicePort + Send + Sync,
    decoded: impl ryo_language::Decoded + Send + Sync,
) -> impl StringLiteralsServicePort + Send + Sync {
    super::service::StringLiteralsService::new(instruments, view, elements, cells, scopes, decoded)
}
