//! Wire Rust declarations.
use super::interface::DeclarationsServicePort;
use super::service::DeclarationsService;
use super::types::DeclarationReaders;
use crate::domain::bindings::interface::BindingsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::implementations::interface::ImplementationsServicePort;
use crate::domain::navigation::interface::NavigationServicePort;
use crate::domain::references::interface::ReferencesServicePort;
use crate::domain::refinements::interface::RefinementsServicePort;
use crate::domain::scopes::interface::ScopesServicePort;
use ryo_language::CellsServicePort as Cells;
use ryo_language::Instruments;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as ElementReads;
/// Bind one worker's selected policy.
pub(crate) fn new<I, V, E, C, X, B, P, A, S, R>(
    instruments: I,
    view: V,
    elements: E,
    cells: C,
    readers: DeclarationReaders<X, B, P, A>,
    scopes: S,
    refinements: R,
) -> impl DeclarationsServicePort + Clone + Send + Sync + 'static
where
    I: Instruments,
    V: FileViewServicePort + Clone + Send + Sync + 'static,
    E: ElementReads + Clone + Send + Sync + 'static,
    C: Cells + Clone + Send + Sync + 'static,
    X: ImplementationsServicePort + Clone + Send + Sync + 'static,
    B: BindingsServicePort + Clone + Send + Sync + 'static,
    P: ReferencesServicePort + Clone + Send + Sync + 'static,
    A: NavigationServicePort + Clone + Send + Sync + 'static,
    S: ScopesServicePort + Clone + Send + Sync + 'static,
    R: RefinementsServicePort<Instruments = I> + Clone + Send + Sync + 'static,
{
    DeclarationsService::new(
        instruments,
        view,
        elements,
        cells,
        readers,
        scopes,
        refinements,
    )
}
