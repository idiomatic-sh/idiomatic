//! Construct the worker's Rust syntax vocabulary service.

use super::interface::SyntaxServicePort;
use super::service::SyntaxService;
use ryo_language::Instruments;
use ryo_language::connection::concepts::vocabulary::types::FieldNames;

/// Bind the instruments and field vocabulary callback for vocabulary publication.
pub(crate) fn new<I, K>(
    instruments: I,
    fields: K,
    names: fn(&K) -> FieldNames,
) -> impl SyntaxServicePort<Instruments = I> + Clone
where
    I: Instruments,
    K: Clone + Send + Sync + 'static,
{
    SyntaxService::new(instruments, move || names(&fields))
}
