//! Bind shape equivalence to the selected worker dictionary and key index.
use super::interface::ShapeFactsServicePort;
use super::service::ShapeFactsService;
use crate::domain::model::interface::ModelServicePort;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::node::interface::NodeServicePort;
use ryo_language::Instruments;
use ryo_language::TreeLookupServicePort;
use ryo_language::author::concepts::keys::interface::KeysServicePort;

/// Share the key index policy selected at the provider edge.
pub(crate) fn new(
    lookup: impl TreeLookupServicePort,
    spelling: impl NameBatchServicePort,
    nodes: impl NodeServicePort,
    keys: impl KeysServicePort,
    model: impl ModelServicePort,
    instruments: impl Instruments,
) -> impl ShapeFactsServicePort {
    ShapeFactsService::new(lookup, spelling, nodes, keys, model, instruments)
}
