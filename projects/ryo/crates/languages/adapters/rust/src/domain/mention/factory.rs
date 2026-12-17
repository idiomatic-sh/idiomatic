//! Bind Rust macro mention readers.
use super::interface::MentionServicePort;
use super::service::MentionService;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::scopes::interface::ScopesServicePort;
use ryo_language::CellsServicePort as Cells;
use ryo_language::Instruments;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as ElementReads;

/// Use the same file view, scope and cell contracts as the rest of the worker.
pub(crate) fn new(
    instruments: impl Instruments,
    view: impl FileViewServicePort + Send + Sync,
    elements: impl ElementReads + Send + Sync,
    cells: impl Cells + Send + Sync,
    scopes: impl ScopesServicePort + Send + Sync,
) -> impl MentionServicePort + Send + Sync {
    MentionService::new(view, elements, cells, scopes, instruments)
}
