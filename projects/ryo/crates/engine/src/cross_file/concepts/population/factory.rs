//! Bind the standard project builder to the cross-file coordinator's shared inputs.

use super::interface::PopulationFactory;
use super::service::ProjectPopulationService;
use super::types::PopulationParts;
use instrumentation::Instruments;
use ryo_language::{LanguagePort, SymbolTable};
use ryo_relations::{Catalog, Description};
use ryo_table::StoreFactory;

/// Creates the standard project population builder for the selected environment.
#[derive(Clone, Copy, Debug)]
pub struct ProjectPopulationFactory;

impl<L, F, Cat, Desc, Sym, I, P, D>
    PopulationFactory<PopulationParts<L, F, Cat, Desc, Sym, I, P, D>> for ProjectPopulationFactory
where
    L: LanguagePort<Instruments = I>,
    F: StoreFactory,
    Cat: Catalog,
    Desc: Description,
    Sym: SymbolTable + Send + Sync,
    P: ryo_relations::form::interface::ProjectRows + Send + Sync + Clone,
    D: ryo_symbols::Dictionaries<Instruments = I>,
    I: Instruments + Clone,
{
    type Builder = ProjectPopulationService<L, F, Cat, Desc, Sym, I, P, D>;

    fn create(self, inputs: PopulationParts<L, F, Cat, Desc, Sym, I, P, D>) -> Self::Builder {
        Self::Builder::new(inputs)
    }
}
