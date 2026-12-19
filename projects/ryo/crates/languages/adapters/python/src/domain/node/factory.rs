//! Construct the syntax reader selected by the Python provider.
use super::interface::NodeServicePort;
use super::service::NodeService;
use ryo_language::{CellsServicePort, Instruments};

/// Bind reads and writes to the worker's node encoding.
pub(crate) fn new(
    cells: impl CellsServicePort + Clone + Send + Sync + 'static,
    instruments: impl Instruments,
) -> impl NodeServicePort + Clone + Send + Sync + 'static {
    NodeService::new(cells, instruments)
}
