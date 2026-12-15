//! Bind the file reader for this worker.
use super::interface::AttributePathsServicePort;
use super::service::AttributePathsService;
use crate::domain::file_view::interface::FileViewServicePort;
use ryo_language::{Cells, ElementReads, Instruments};

/// Keep the caller's traversal policy and measurements across files.
pub(crate) fn new(
    instruments: impl Instruments,
    view: impl FileViewServicePort + Send + Sync,
    elements: impl ElementReads + Send + Sync,
    cells: impl Cells + Send + Sync,
) -> impl AttributePathsServicePort + Send + Sync {
    AttributePathsService::new(instruments, view, elements, cells)
}
