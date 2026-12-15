//! Construct the named indentation reader for a worker.

/// Bind syntax access, indentation scanning and column encoding.
pub(crate) fn new(
    spelling: impl crate::domain::model_names::interface::NameBatchServicePort,
    nodes: impl crate::domain::node::interface::NodeServicePort,
    layout: impl crate::domain::layout_facts::interface::LayoutFactsServicePort,
    cells: impl ryo_language::Cells,
    instruments: impl ryo_language::Instruments,
) -> impl super::interface::IndentRegionServicePort {
    super::service::IndentRegionService::new(spelling, nodes, layout, cells, instruments)
}
