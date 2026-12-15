//! Construct the component behind its contract.
use super::interface::PopulationServicePort;
use super::service::{PopulationParts, PopulationService, ProjectPopulation, ProjectSourceParts};
use instrumentation::Instruments;
use ryo_language::{LanguagePort, SymbolTable};
use ryo_relations::catalog::interface::Catalog;
use ryo_relations::description::interface::Description;
use ryo_relations::form::interface::FormSessionsServicePort;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;

/// Bind the shared catalog, writer and selected project reader.
pub(crate) fn new<L, F, Cat, Desc, Sym, I, P, D>(
    inputs: PopulationParts<L, F, Cat, Desc, Sym, I, P, D>,
) -> impl PopulationServicePort<
    Instruments = I,
    Sources = ProjectSourceParts<L, F, Cat, Sym, I, D>,
    Population = ProjectPopulation<F, I, Sym, P, D>,
> + Send
+ Sync
where
    L: LanguagePort<Instruments = I>,
    F: StoreFactory + Send + Sync,
    Cat: Catalog + Send + Sync,
    Desc: Description + Send + Sync,
    Sym: SymbolTable + Send + Sync,
    P: FormSessionsServicePort + Send + Sync + Clone,
    D: InternServicePort<Instruments = I>,
    I: Instruments + Clone,
{
    PopulationService::new(inputs.sources, inputs.description, inputs.projector)
}
