//! Bind the file reader for this worker.
use super::interface::ImportsServicePort;
use super::service::ImportsService;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::references::interface::ReferencesServicePort;
use crate::domain::scopes::interface::ScopesServicePort;
use ryo_language::{Cells, ElementReads, Instruments, Names};

/// Keep the caller's traversal policy and measurements across files.
pub(crate) fn new(
    instruments: impl Instruments,
    view: impl FileViewServicePort + Send + Sync,
    elements: impl ElementReads + Send + Sync,
    cells: impl Cells + Send + Sync,
    scopes: impl ScopesServicePort + Send + Sync,
    references: impl ReferencesServicePort + Send + Sync,
    names: impl Names + Send + Sync,
) -> impl ImportsServicePort + Send + Sync {
    ImportsService::new(
        instruments,
        view,
        elements,
        cells,
        scopes,
        references,
        names,
    )
}
