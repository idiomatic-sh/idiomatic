//! Bind the file reader for this worker.

use super::interface::ImportsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;

/// Keep the caller's traversal policy and measurements across files.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
    view: impl FileViewServicePort + Send + Sync,
    elements: impl ryo_language::ElementReads + Send + Sync,
    cells: impl ryo_language::Cells + Send + Sync,
    scopes: impl crate::domain::scopes::interface::Scopes + Send + Sync,
    references: impl crate::domain::references::interface::ReferencesServicePort + Send + Sync,
    spelling: super::types::ImportNames<
        impl ryo_language::Names + Send + Sync,
        impl ryo_language::SymbolTable + Send + Sync,
    >,
) -> impl ImportsServicePort + Send + Sync {
    super::service::ImportsService::new(
        instruments,
        view,
        elements,
        cells,
        scopes,
        references,
        spelling,
    )
}
