//! Supply the vocabulary policy for closed terms.
use super::interface::SymbolTableServicePort;
use super::service::SymbolTableService;
use instrumentation::Instruments;
use ryo_relations::terms::interface::TermsServicePort;
/// Construct the symbol table on one worker.
pub fn new(
    terms: impl TermsServicePort + Clone + Send + Sync,
    instruments: impl Instruments,
) -> impl SymbolTableServicePort + Clone + Send + Sync {
    SymbolTableService::new(terms, instruments)
}
