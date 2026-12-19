//! Select the standard format reader and its interpolation sources.
use super::interface::StandardFormatSpecServicePort;
use super::service::StandardFormatSpecService;
use crate::domain::literal_facts::interface::LiteralFactsServicePort;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::spec_facts::interface::SpecFactsServicePort;
use ryo_language::Instruments;

/// Keep spelling, index access and field ownership on the same worker.
pub(crate) fn new(
    spelling: impl NameBatchServicePort,
    nodes: impl NodeServicePort + Send + Sync + 'static,
    facts: impl SpecFactsServicePort + Send + Sync + 'static,
    literals: impl LiteralFactsServicePort + Send + Sync + 'static,
    instruments: impl Instruments,
) -> impl StandardFormatSpecServicePort + Send + Sync + 'static {
    StandardFormatSpecService::new(spelling, nodes, facts, literals, instruments)
}
