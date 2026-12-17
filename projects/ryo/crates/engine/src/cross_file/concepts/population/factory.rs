//! Construct the component behind its contract.
use super::interface::PopulationServicePort;
use super::service::PopulationService;
use super::types::{PopulationParts, ProjectSourceParts};
use crate::cross_file::concepts::project_writing::interface::ProjectWritingServicePort;
use instrumentation::Instruments;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as SymbolTable;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort as LanguagePort;
use ryo_relations::catalog::interface::CatalogServicePort as Catalog;
use ryo_relations::description::interface::DescriptionServicePort as Description;
use ryo_relations::form::interface::FormServicePort;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;

/// Bind the shared catalog, writer and selected project reader.
pub fn new<L, F, Cat, Desc, Sym, I, P, D, R>(
    inputs: PopulationParts<L, F, Cat, Desc, Sym, P, D>,
    writers: impl FnOnce(&ProjectSourceParts<L, F, Cat, Sym, D>, I) -> R,
    instruments: I,
) -> impl PopulationServicePort<Instruments = I, Sources = ProjectSourceParts<L, F, Cat, Sym, D>>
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
    R: ProjectWritingServicePort<Kit = I>,
    I: Instruments + Clone,
{
    PopulationService::new(inputs, writers, instruments)
}
