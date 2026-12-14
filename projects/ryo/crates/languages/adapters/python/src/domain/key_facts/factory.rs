//! Bind the worker's `key_facts` service.

use super::interface::KeyFactsServicePort;
use crate::domain::constant_numbers::interface::ConstantNumbersServicePort;
use crate::domain::node::interface::NodeServicePort;

/// Bind the selected inputs for the lifetime of the reader.
pub(crate) fn new(
    nodes: impl NodeServicePort,
    numbers: impl ConstantNumbersServicePort,
    instruments: impl ryo_language::Instruments,
) -> impl KeyFactsServicePort {
    super::service::KeyFactsService::new(nodes, numbers, instruments)
}
