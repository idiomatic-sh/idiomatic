//! Construct the component behind its contract.
use super::concepts::carry::interface::CarryServicePort;
use super::concepts::evaluate::interface::EvaluateServicePort;
use super::concepts::framing::interface::FramingServicePort;
use super::concepts::last_reader::interface::LastReaderServicePort;
use super::concepts::population::interface::PopulationServicePort;
use super::concepts::project_collect::interface::ProjectCollectServicePort;

use super::interface::CrossFileServicePort;
use super::service::CrossFileService;
use super::types::CrossFileWorkers;
use crate::shard_spread::interface::ShardSpreadServicePort;
use core::ops::Deref;
use instrumentation::Instruments;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
/// Bind the configured coordinator and worker policies.
pub fn new<A, F, Population, Transfer, Collect, Frame, Shard, Readers, D, Spread, I>(
    population: Population,
    workers: CrossFileWorkers<A, Transfer, Collect, Frame, Shard, Readers>,
    dictionaries: D,
    spread: Spread,
    instruments: I,
) -> impl CrossFileServicePort<
    Population = Population::Population,
    Store = F::Store,
    Stores = F,
    Instruments = I,
    Dictionaries = D,
>
where
    A: Deref<Target = F> + Send + Sync,
    F: StoreFactory + Send + Sync,
    Population: PopulationServicePort<Instruments = I> + Send + Sync,
    Transfer: CarryServicePort<D>,
    Collect: ProjectCollectServicePort,
    Frame: FramingServicePort<I>,
    Shard: EvaluateServicePort<F>,
    Readers: LastReaderServicePort,
    D: InternServicePort<Instruments = I>,
    Spread: ShardSpreadServicePort<F::Store>,
    I: Instruments,
{
    CrossFileService::new(population, workers, dictionaries, spread, instruments)
}
