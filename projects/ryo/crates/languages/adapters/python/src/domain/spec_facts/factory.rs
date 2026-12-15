//! Bind the worker's node reader and instrument kit to interpolation ownership.
use super::interface::SpecFactsServicePort;
use super::service::SpecFactsService;
use crate::domain::node::interface::NodeIndexServicePort;
use ryo_language::Instruments;

/// Retain the selected node index for each file.
pub(crate) fn new(
    nodes: impl NodeIndexServicePort,
    instruments: impl Instruments,
) -> impl SpecFactsServicePort {
    SpecFactsService::new(nodes, instruments)
}
