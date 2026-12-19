//! Select the spelling policy and recorder.
use super::interface::NamesServicePort;
use super::service::NamesService;
use crate::author::concepts::symbol_table::interface::SymbolTableServicePort;
use instrumentation::Instruments;
/// Bind composite name completion to this worker.
pub fn new(
    table: impl SymbolTableServicePort + Clone,
    instruments: impl Instruments,
) -> impl NamesServicePort + Clone {
    NamesService::new(table, instruments)
}
