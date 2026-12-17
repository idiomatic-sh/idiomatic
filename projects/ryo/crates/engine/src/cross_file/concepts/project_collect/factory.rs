//! Construct the component behind its contract.
use super::interface::ProjectCollectServicePort;
use super::service::ProjectCollectService;
use crate::missing::interface::MissingServicePort;
use instrumentation::Instruments;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as SymbolTable;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort as LanguagePort;
use ryo_relations::catalog::interface::CatalogServicePort as Catalog;
use ryo_symbols::intern::interface::InternServicePort;
use std::sync::Arc;

/// Bind the selected collaborators for cross-file evaluation.
pub(crate) fn new<L, Cat, Sym, M, I, D>(
    language: Arc<L>,
    catalog: Arc<Cat>,
    symbols: Arc<Sym>,
    missing: M,
    instruments: I,
    dictionaries: D,
) -> impl ProjectCollectServicePort
where
    L: LanguagePort<Instruments = I>,
    Cat: Catalog + Send + Sync,
    Sym: SymbolTable + Send + Sync,
    M: MissingServicePort,
    D: InternServicePort<Instruments = I>,
    I: Instruments,
{
    ProjectCollectService::new(
        language,
        catalog,
        symbols,
        missing,
        instruments,
        dictionaries,
    )
}
