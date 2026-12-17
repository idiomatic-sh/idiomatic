//! Compose the collector with the selected spelling policy.
use super::interface::TokenWordsServicePort;
use super::service::TokenWordsService;
use crate::author::concepts::symbol_table::interface::SymbolTableServicePort;
use instrumentation::Instruments;
/// Keep a collector for all batches on this worker.
pub fn new<S>(
    table: S,
    instruments: impl Instruments,
) -> impl TokenWordsServicePort<Table = S> + Clone
where
    S: SymbolTableServicePort + Clone,
{
    TokenWordsService::new(table, instruments)
}
