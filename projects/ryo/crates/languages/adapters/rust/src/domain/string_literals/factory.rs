//! Bind the file reader for this worker.
use super::interface::StringLiteralsServicePort;
use super::service::StringLiteralsService;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::scopes::interface::ScopesServicePort;
use ryo_language::{Cells, Decoded, ElementReads, Instruments};

/// Keep the caller's traversal policy and measurements across files.
pub(crate) fn new(
    instruments: impl Instruments,
    view: impl FileViewServicePort + Send + Sync,
    elements: impl ElementReads + Send + Sync,
    cells: impl Cells + Send + Sync,
    scopes: impl ScopesServicePort + Send + Sync,
    decoded: impl Decoded + Send + Sync,
) -> impl StringLiteralsServicePort + Send + Sync {
    StringLiteralsService::new(instruments, view, elements, cells, scopes, decoded)
}
