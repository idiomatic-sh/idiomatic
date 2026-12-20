//! Wire Rust attribute paths.
use super::interface::AttributePathsServicePort;
use super::service::AttributePathsService;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::navigation::interface::NavigationServicePort;
use crate::domain::rust_columns::interface::RustColumnsServicePort as Columns;
use crate::domain::spelling::interface::SpellingServicePort as Names;
use ryo_language::CellsServicePort as Cells;
use ryo_language::Instruments;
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
    E: Columns + Clone + Send + Sync + 'static,
    C: Cells + Clone + Send + Sync + 'static,
    A: NavigationServicePort + Clone + Send + Sync + 'static,
    N: Names + Clone + Send + Sync + 'static,
{
    AttributePathsService::new(instruments, view, elements, cells, navigation, names)
}
