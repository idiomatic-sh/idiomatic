//! Construct the named indentation reader for a worker.
use super::interface::IndentRegionServicePort;
use super::service::IndentRegionService;
use crate::domain::layout_facts::interface::LayoutFactsServicePort;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::node::interface::NodeServicePort;
use ryo_language::CellsServicePort as Cells;
use ryo_language::Instruments;

/// Bind syntax access, indentation scanning and column encoding.
pub(crate) fn new(
    spelling: impl NameBatchServicePort,
    nodes: impl NodeServicePort,
    layout: impl LayoutFactsServicePort,
    cells: impl Cells,
    instruments: impl Instruments,
) -> impl IndentRegionServicePort {
    IndentRegionService::new(spelling, nodes, layout, cells, instruments)
}
