//! Wire Rust visibilities.
use super::interface::VisibilitiesServicePort;
use super::service::VisibilitiesService;
use crate::domain::declarations::interface::DeclarationsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::navigation::interface::NavigationServicePort;
use ryo_language::CellsServicePort as Cells;
use ryo_language::Instruments;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as ElementReads;
use ryo_language::author::concepts::names::interface::NamesServicePort as Names;
/// Bind one worker's selected policy.
pub(crate) fn new<I, V, E, C, A, N, D>(
    instruments: I,
    view: V,
    elements: E,
    cells: C,
    navigation: A,
    names: N,
    declarations: D,
) -> impl VisibilitiesServicePort + Clone + Send + Sync + 'static
where
    I: Instruments,
    V: FileViewServicePort + Clone + Send + Sync + 'static,
    E: ElementReads + Clone + Send + Sync + 'static,
    C: Cells + Clone + Send + Sync + 'static,
    A: NavigationServicePort + Clone + Send + Sync + 'static,
    N: Names + Clone + Send + Sync + 'static,
    D: DeclarationsServicePort + Clone + Send + Sync + 'static,
{
    VisibilitiesService::new(
        instruments,
        view,
        elements,
        cells,
        navigation,
        names,
        declarations,
    )
}
