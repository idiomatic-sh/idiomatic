//! Select syntax and spelling for this worker.
use super::interface::NavigationServicePort;
use super::service::NavigationService;

use ryo_language::Instruments;

use crate::domain::rust_columns::interface::RustColumnsServicePort;

use crate::domain::spelling::interface::SpellingServicePort;

/// Keep worker operations independent of individual file visits.
pub(crate) fn new<I, E, N>(
    instruments: I,
    elements: E,
    names: N,
) -> impl NavigationServicePort + Clone
where
    I: Instruments,
    E: RustColumnsServicePort + Clone,
    N: SpellingServicePort + Clone,
{
    NavigationService::new(instruments, elements, names)
}
