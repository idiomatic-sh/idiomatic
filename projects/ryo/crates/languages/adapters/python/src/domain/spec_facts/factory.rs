//! Bind the worker's node reader and instrument kit to interpolation ownership.
use super::interface::SpecFactsServicePort;
use crate::domain::node::interface::NodeIndexServicePort;
/// Retain the selected node index for each file.
pub(crate) fn new(
    nodes: impl NodeIndexServicePort,
    instruments: impl ryo_language::Instruments,
) -> impl SpecFactsServicePort {
    super::service::SpecFactsService::new(nodes, instruments)
}
