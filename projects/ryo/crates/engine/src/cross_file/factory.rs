//! Construct the component behind its contract.
use super::concepts::carry::interface::CarryServicePort;
use super::concepts::evaluate::interface::EvaluateServicePort;
use super::concepts::framing::interface::FramingServicePort;
use super::concepts::last_reader::interface::LastReaderServicePort;
use super::concepts::population::interface::PopulationServicePort;
use super::concepts::population::service::ProjectPopulation;
use super::concepts::project_collect::interface::ProjectCollectServicePort;
use super::interface::CrossFileServicePort;
use super::service::{CrossFileEnv, CrossFileService};
use super::types::CrossFileWorkers;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
use std::sync::Arc;

/// Bind the configured coordinator and worker policies.
pub(crate) fn new<E, Population, Transfer, Collect, Frame, Shard, Readers>(
    stores: Arc<E::Stores>,
    population: Population,
    workers: CrossFileWorkers<Transfer, Collect, Frame, Shard, Readers>,
    dictionaries: E::Dictionaries,
    spread: E::Spread,
    instruments: E::Instruments,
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
    Population: PopulationServicePort<
            Instruments = E::Instruments,
            Population = ProjectPopulation<
                E::Stores,
                E::Instruments,
                E::Symbols,
                E::Projector,
                E::Dictionaries,
            >,
        > + Send
        + Sync,
    Transfer: CarryServicePort<E::Dictionaries>,
    Collect: ProjectCollectServicePort,
    Frame: FramingServicePort<E::Instruments>,
    Shard: EvaluateServicePort<E::Stores, E::Locate, E::Instruments>,
    Readers: LastReaderServicePort,
{
    CrossFileService::<E, _, _, _, _, _, _>::new(
        stores,
        population,
        workers,
        dictionaries,
        spread,
        instruments,
    )
}
