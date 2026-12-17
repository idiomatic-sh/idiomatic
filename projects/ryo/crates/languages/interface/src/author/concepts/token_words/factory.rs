//! Compose the collector with the selected spelling policy.
use super::interface::TokenWordsServicePort;
use super::service::TokenWordsService;
use crate::author::concepts::symbol_table::interface::SymbolTableServicePort;
use instrumentation::Instruments;
/// Keep a collector for all batches on this worker.
pub fn new(
    table: impl SymbolTableServicePort + Clone,
    instruments: impl Instruments,
) -> impl TokenWordsServicePort + Clone {
    TokenWordsService::new(table, instruments)
}
