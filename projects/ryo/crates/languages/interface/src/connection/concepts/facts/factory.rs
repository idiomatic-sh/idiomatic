//! Select the encoding and measurement policies before a worker is opened.
use super::interface::FactsFactoryServicePort;
use super::service::FactsService;
use instrumentation::Instruments;
use ryo_relations::cells::interface::CellsServicePort;
/// Keep the encoding policy and recorder across every model.
pub fn new<E: CellsServicePort + Send + Sync, I: Instruments>(
    cells: E,
    instruments: I,
) -> impl FactsFactoryServicePort<I> {
    FactsService::new(cells, instruments)
}
