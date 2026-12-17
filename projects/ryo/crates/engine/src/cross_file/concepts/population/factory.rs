//! Construct the component behind its contract.
use super::interface::PopulationServicePort;
use super::service::PopulationService;
use super::types::{PopulationParts, ProjectSourceParts};
use instrumentation::Instruments;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as SymbolTable;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort as LanguagePort;
use ryo_relations::catalog::interface::CatalogServicePort as Catalog;
use ryo_relations::description::interface::DescriptionServicePort as Description;
use ryo_relations::form::interface::FormServicePort;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;

/// Bind the shared catalog, writer and selected project reader.
pub fn new<L, F, Cat, Desc, Sym, I, P, D>(
    inputs: PopulationParts<L, F, Cat, Desc, Sym, I, P, D>,
) -> impl PopulationServicePort<Instruments = I, Sources = ProjectSourceParts<L, F, Cat, Sym, I, D>>
+ Send
+ Sync
where
    L: LanguagePort<Instruments = I>,
    F: StoreFactory + Send + Sync,
    Cat: Catalog + Send + Sync,
    Desc: Description + Send + Sync,
    Sym: SymbolTable + Send + Sync,
    P: FormServicePort + Send + Sync + Clone,
    D: InternServicePort<Instruments = I>,
    I: Instruments + Clone,
{
    PopulationService::new(inputs)
}
