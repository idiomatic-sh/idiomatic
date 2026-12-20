//! Wire Rust implementations.
use super::interface::ImplementationsServicePort;
use super::service::ImplementationsService;
use crate::domain::navigation::interface::NavigationServicePort;
use crate::domain::rust_columns::interface::RustColumnsServicePort as Columns;
use crate::domain::spelling::interface::SpellingServicePort as Names;
use ryo_language::Instruments;
/// Bind one worker's selected policy.
pub(crate) fn new<I, E, A, N>(
    instruments: I,
    elements: E,
    navigation: A,
    names: N,
) -> impl ImplementationsServicePort + Clone + Send + Sync + 'static
where
    I: Instruments,
    E: Columns + Clone + Send + Sync + 'static,
    A: NavigationServicePort + Clone + Send + Sync + 'static,
    N: Names + Clone + Send + Sync + 'static,
{
    ImplementationsService::new(instruments, elements, navigation, names)
}
