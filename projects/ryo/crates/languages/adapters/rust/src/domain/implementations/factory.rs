//! Wire Rust implementations.
use super::interface::ImplementationsServicePort;
use super::service::ImplementationsService;
use crate::domain::navigation::interface::NavigationServicePort;
use ryo_language::Instruments;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as ElementReads;
use ryo_language::author::concepts::names::interface::NamesServicePort as Names;
use ryo_language::author::concepts::notes::interface::NotesServicePort as Notes;
/// Bind one worker's selected policy.
pub(crate) fn new<I, E, A, N, O>(
    instruments: I,
    elements: E,
    navigation: A,
    names: N,
    notes: O,
) -> impl ImplementationsServicePort + Clone + Send + Sync + 'static
where
    I: Instruments,
    E: ElementReads + Clone + Send + Sync + 'static,
    A: NavigationServicePort + Clone + Send + Sync + 'static,
    N: Names + Clone + Send + Sync + 'static,
    O: Notes + Clone + Send + Sync + 'static,
{
    ImplementationsService::new(instruments, elements, navigation, names, notes)
}
