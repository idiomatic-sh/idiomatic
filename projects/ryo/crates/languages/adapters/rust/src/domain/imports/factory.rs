//! Wire Rust imports.
use super::interface::ImportsServicePort;
use super::service::ImportsService;
use super::types::ImportSpelling;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::navigation::interface::NavigationServicePort;
use crate::domain::references::interface::ReferencesServicePort;
use crate::domain::scopes::interface::ScopesServicePort;
use ryo_language::CellsServicePort as Cells;
use ryo_language::Instruments;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as ElementReads;
use ryo_language::author::concepts::names::interface::NamesServicePort as Names;
/// Bind one worker's selected policy.
pub(crate) fn new<I, V, E, C, S, P, N, A>(
    instruments: I,
    view: V,
    elements: E,
    cells: C,
    scopes: S,
    references: P,
    spelling: ImportSpelling<N, A>,
) -> impl ImportsServicePort + Clone + Send + Sync + 'static
where
    I: Instruments,
    V: FileViewServicePort + Clone + Send + Sync + 'static,
    E: ElementReads + Clone + Send + Sync + 'static,
    C: Cells + Clone + Send + Sync + 'static,
    S: ScopesServicePort + Clone + Send + Sync + 'static,
    P: ReferencesServicePort + Clone + Send + Sync + 'static,
    N: Names + Clone + Send + Sync + 'static,
    A: NavigationServicePort + Clone + Send + Sync + 'static,
{
    ImportsService::new(
        instruments,
        view,
        elements,
        cells,
        scopes,
        references,
        spelling,
    )
}
