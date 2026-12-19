//! Wire Rust bindings.
use super::interface::BindingsServicePort;
use super::service::BindingsService;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::navigation::interface::NavigationServicePort;
use crate::domain::scopes::interface::ScopesServicePort;
use ryo_language::CellsServicePort as Cells;
use ryo_language::Instruments;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as ElementReads;
/// Bind one worker's selected policy.
pub(crate) fn new<I, V, E, C, A, S>(
    instruments: I,
    view: V,
    elements: E,
    cells: C,
    navigation: A,
    scopes: S,
) -> impl BindingsServicePort + Clone + Send + Sync + 'static
where
    I: Instruments,
    V: FileViewServicePort + Clone + Send + Sync + 'static,
    E: ElementReads + Clone + Send + Sync + 'static,
    C: Cells + Clone + Send + Sync + 'static,
    A: NavigationServicePort + Clone + Send + Sync + 'static,
    S: ScopesServicePort + Clone + Send + Sync + 'static,
{
    BindingsService::new(instruments, view, elements, cells, navigation, scopes)
}
