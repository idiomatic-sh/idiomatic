//! Wire Rust string literals.
use super::interface::StringLiteralsServicePort;
use super::service::StringLiteralsService;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::navigation::interface::NavigationServicePort;
use crate::domain::rust_columns::interface::RustColumnsServicePort as Columns;
use crate::domain::scopes::interface::ScopesServicePort;
use ryo_language::CellsServicePort as Cells;
use ryo_language::Instruments;
/// Bind one worker's selected policy.
pub(crate) fn new<I, V, E, C, S, A>(
    instruments: I,
    view: V,
    elements: E,
    cells: C,
    scopes: S,
    navigation: A,
) -> impl StringLiteralsServicePort + Clone + Send + Sync + 'static
where
    I: Instruments,
    V: FileViewServicePort + Clone + Send + Sync + 'static,
    E: Columns + Clone + Send + Sync + 'static,
    C: Cells + Clone + Send + Sync + 'static,
    S: ScopesServicePort + Clone + Send + Sync + 'static,
    A: NavigationServicePort + Clone + Send + Sync + 'static,
{
    StringLiteralsService::new(instruments, view, elements, cells, scopes, navigation)
}
