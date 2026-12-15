//! Construct the component behind its contract.
use super::concepts::population::{interface::PopulationFactory as _, service::PopulationParts};
use super::interface::CrossFileServicePort;
use super::service::{CrossFileEnv, CrossFileParts, CrossFileService};
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
use std::sync::Arc;
/// Bind the configured coordinator and worker policies.
pub(crate) fn new<E>(
    parts: CrossFileParts<E>,
) -> impl CrossFileServicePort<
    Store = <E::Stores as StoreFactory>::Store,
    Stores = E::Stores,
    Host = E::Host,
    Instruments = E::Instruments,
    Dictionaries = E::Dictionaries,
    Symbols = E::Symbols,
    Projector = E::Projector,
>
where
    E: CrossFileEnv,
{
    let language = Arc::new(parts.language);
    let stores = Arc::new(parts.stores);
    let catalog = Arc::new(parts.catalog);
    let operators = Arc::new(parts.operators);
    let symbols = Arc::new(parts.symbols);
    let carry = crate::cross_file::concepts::carry::factory::new(
        parts.instruments.clone(),
        parts.dictionaries.clone(),
    );
    let population = parts.populations.create(PopulationParts {
        language: Arc::clone(&language),
        stores: Arc::clone(&stores),
        catalog: Arc::clone(&catalog),
        description: parts.description,
        symbols: Arc::clone(&symbols),
        projector: parts.projector,
        instruments: parts.instruments.clone(),
        dictionaries: parts.dictionaries.clone(),
    });
    let project_collect = crate::cross_file::concepts::project_collect::factory::new(
        language,
        Arc::clone(&catalog),
        symbols,
        parts.missing,
        parts.instruments.clone(),
        parts.dictionaries.clone(),
    );
    let framing = crate::cross_file::concepts::framing::factory::new(
        Arc::clone(&catalog),
        Arc::clone(&operators),
        parts.dictionaries.clone(),
        parts.instruments.clone(),
    );
    let evaluate = crate::cross_file::concepts::evaluate::factory::new(
        crate::cross_file::concepts::evaluate::types::EvaluationSources {
            stores: Arc::clone(&stores),
            catalog,
            operators,
        },
        parts.run,
        parts.locate,
        parts.budget,
        parts.instruments.clone(),
        parts.dictionaries.clone(),
        parts.trees,
    );
    let last_reader =
        crate::cross_file::concepts::last_reader::factory::new(parts.instruments.clone());
    CrossFileService::<E, _, _, _, _, _>::new(
        stores,
        population,
        super::types::CrossFileWorkers {
            carry,
            project_collect,
            framing,
            evaluate,
            last_reader,
        },
        parts.dictionaries,
        parts.spread,
        parts.instruments,
    )
}
