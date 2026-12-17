//! Select the encoder and recorder for all relation fills.
use super::interface::FillerWriterServicePort;
use super::service::FillerWriterService;
use instrumentation::Instruments;
use ryo_relations::cells::interface::CellsServicePort;
/// Reuse one policy across the worker's file sessions.
pub fn new<E: CellsServicePort, I: Instruments>(
    cells: E,
    instruments: I,
) -> impl FillerWriterServicePort {
    FillerWriterService::new(cells, instruments)
}
