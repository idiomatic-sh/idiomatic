//! Construct the literal facts component for one worker.
use super::interface::LiteralFactsServicePort;
use super::service::LiteralFactsService;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::node::interface::NodeServicePort;
use ryo_language::Instruments;
/// Select the literal projection for this grammar.
pub(crate) fn new(
    spelling: impl NameBatchServicePort,
    nodes: impl NodeServicePort + Clone + Send + Sync + 'static,
    instruments: impl Instruments,
) -> impl LiteralFactsServicePort + Clone + Send + Sync + 'static {
    LiteralFactsService::new(spelling, nodes, instruments)
}
