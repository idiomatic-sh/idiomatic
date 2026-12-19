//! Bind the worker's `key_facts` service.
use super::interface::KeyFactsServicePort;
use super::service::KeyFactsService;
use crate::domain::constant_numbers::interface::ConstantNumbersServicePort;
use crate::domain::model::interface::ModelServicePort;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::node::interface::NodeServicePort;
use ryo_language::Instruments;
use ryo_language::author::concepts::keys::interface::KeysServicePort;

/// Bind the selected inputs for the lifetime of the reader.
pub(crate) fn new(
    spelling: impl NameBatchServicePort,
    nodes: impl NodeServicePort,
    numbers: impl ConstantNumbersServicePort,
    keys: impl KeysServicePort,
    model: impl ModelServicePort,
    instruments: impl Instruments,
) -> impl KeyFactsServicePort {
    KeyFactsService::new(spelling, nodes, numbers, keys, model, instruments)
}
