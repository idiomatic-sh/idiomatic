//! Wire Rust attribute paths.
use super::interface::AttributePathsServicePort;
use super::service::AttributePathsService;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::navigation::interface::NavigationServicePort;
use ryo_language::CellsServicePort as Cells;
use ryo_language::Instruments;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as ElementReads;
use ryo_language::author::concepts::names::interface::NamesServicePort as Names;
/// Bind one worker's selected policy.
pub(crate) fn new<I, V, E, C, A, N>(
    instruments: I,
    view: V,
    elements: E,
    cells: C,
    navigation: A,
    names: N,
) -> impl AttributePathsServicePort + Clone + Send + Sync + 'static
where
    I: Instruments,
    V: FileViewServicePort + Clone + Send + Sync + 'static,
    E: ElementReads + Clone + Send + Sync + 'static,
    C: Cells + Clone + Send + Sync + 'static,
    A: NavigationServicePort + Clone + Send + Sync + 'static,
    N: Names + Clone + Send + Sync + 'static,
{
    AttributePathsService::new(instruments, view, elements, cells, navigation, names)
}
