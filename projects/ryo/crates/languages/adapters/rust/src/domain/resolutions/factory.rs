//! Bind the file reader for this worker.
use super::interface::ResolutionsServicePort;
use super::service::ResolutionsService;
use crate::domain::declarations::interface::Declarations;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::references::interface::ReferencesServicePort;
use ryo_language::{Cells, ElementReads, Instruments};

/// Keep the caller's traversal policy and measurements across files.
pub(crate) fn new(
    instruments: impl Instruments,
    view: impl FileViewServicePort + Send + Sync,
    elements: impl ElementReads + Send + Sync,
    cells: impl Cells + Send + Sync,
    references: impl ReferencesServicePort + Send + Sync,
    declarations: impl Declarations + Send + Sync,
) -> impl ResolutionsServicePort + Send + Sync {
    ResolutionsService::new(instruments, view, elements, cells, references, declarations)
}
