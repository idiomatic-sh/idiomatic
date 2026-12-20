//! Wire Rust references.
use super::interface::ReferencesServicePort;
use super::service::ReferencesService;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::navigation::interface::NavigationServicePort;
use crate::domain::rust_columns::interface::RustColumnsServicePort as Columns;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::spelling::interface::SpellingServicePort as Names;
use ryo_language::CellsServicePort as Cells;
use ryo_language::Instruments;
/// Bind one worker's selected policy.
pub(crate) fn new<I, V, E, C, N, S, A>(
    instruments: I,
    view: V,
    elements: E,
    cells: C,
    names: N,
    scopes: S,
    navigation: A,
) -> impl ReferencesServicePort + Clone + Send + Sync + 'static
where
    I: Instruments,
    V: FileViewServicePort + Clone + Send + Sync + 'static,
    E: Columns + Clone + Send + Sync + 'static,
    C: Cells + Clone + Send + Sync + 'static,
    N: Names + Clone + Send + Sync + 'static,
    S: ScopesServicePort + Clone + Send + Sync + 'static,
    A: NavigationServicePort + Clone + Send + Sync + 'static,
{
    ReferencesService::new(
        instruments,
        view,
        elements,
        cells,
        names,
        scopes,
        navigation,
    )
}
