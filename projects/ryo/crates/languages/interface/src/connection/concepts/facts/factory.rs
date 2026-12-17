//! Bind lazy relation evaluation to the caller's language worker.
use super::interface::FactsServicePort;
use super::service::FactsService;
use crate::connection::concepts::fillers::interface::FillersServicePort;
use instrumentation::Instruments;
use ryo_relations::cells::interface::CellsServicePort;

/// Keep the encoding policy and recorder across every model.
pub fn new<'a, W: FillersServicePort<Instruments = I>, E: CellsServicePort, I: Instruments>(
    worker: &'a W,
    cells: &'a E,
    instruments: &'a I,
) -> impl FactsServicePort<Worker = W> + 'a {
    FactsService::new(worker, cells, instruments)
}
