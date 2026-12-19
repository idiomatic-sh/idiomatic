//! Select syntax and spelling for this worker.
use super::interface::NavigationServicePort;
use super::service::NavigationService;

use ryo_language::Instruments;

use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort;

use ryo_language::author::concepts::names::interface::NamesServicePort;

use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort;

/// Keep worker operations independent of individual file visits.
pub(crate) fn new<I, E, N, S>(
    instruments: I,
    elements: E,
    names: N,
    table: S,
) -> impl NavigationServicePort + Clone
where
    I: Instruments,
    E: ElementReadsServicePort + Clone,
    N: NamesServicePort + Clone,
    S: SymbolTableServicePort + Clone,
{
    NavigationService::new(instruments, elements, names, table)
}
