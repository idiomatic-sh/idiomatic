//! Bind numeric projection once for the worker.
use super::interface::NumericLiteralsServicePort;
use super::service::NumericLiteralsService;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::node::interface::NodeServicePort;
use ryo_language::Instruments;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;

/// Use the selected node reader, symbol writer, decoder and measurement kit.
pub(crate) fn new(
    spelling: impl NameBatchServicePort,
    nodes: impl NodeServicePort + Send + Sync + 'static,
    decoded: impl Decoded + Send + Sync + 'static,
    instruments: impl Instruments,
) -> impl NumericLiteralsServicePort + Send + Sync + 'static {
    NumericLiteralsService::new(spelling, nodes, decoded, instruments)
}
