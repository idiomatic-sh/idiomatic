//! Wire Rust resolutions.
use super::interface::ResolutionsServicePort;
use super::service::ResolutionsService;
use crate::domain::declarations::interface::DeclarationsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::navigation::interface::NavigationServicePort;
use crate::domain::references::interface::ReferencesServicePort;
use ryo_language::CellsServicePort as Cells;
use ryo_language::Instruments;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as ElementReads;
/// Bind one worker's selected policy.
pub(crate) fn new<I, V, E, C, P, D, A>(
    instruments: I,
    view: V,
    elements: E,
    cells: C,
    references: P,
    declarations: D,
    navigation: A,
) -> impl ResolutionsServicePort + Clone + Send + Sync + 'static
where
    I: Instruments,
    V: FileViewServicePort + Clone + Send + Sync + 'static,
    E: ElementReads + Clone + Send + Sync + 'static,
    C: Cells + Clone + Send + Sync + 'static,
    P: ReferencesServicePort + Clone + Send + Sync + 'static,
    D: DeclarationsServicePort + Clone + Send + Sync + 'static,
    A: NavigationServicePort + Clone + Send + Sync + 'static,
{
    ResolutionsService::new(
        instruments,
        view,
        elements,
        cells,
        references,
        declarations,
        navigation,
    )
}
