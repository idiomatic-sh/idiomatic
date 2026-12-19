//! Bind syntax-based expression classification to the file worker.
use super::interface::TypeFactsServicePort;
use super::service::TypeFactsService;
use crate::domain::literal_facts::interface::LiteralFactsServicePort;
use crate::domain::node::interface::NodeServicePort;
use ryo_language::Instruments;

/// Retain the selected graph reader and recorder for each expression request.
pub(crate) fn new(
    nodes: impl NodeServicePort + Send + Sync + 'static,
    literals: impl LiteralFactsServicePort + Send + Sync + 'static,
    kit: impl Instruments,
) -> impl TypeFactsServicePort + Send + Sync + 'static {
    TypeFactsService::new(nodes, literals, kit)
}
