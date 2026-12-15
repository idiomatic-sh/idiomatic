//! Bind syntax-based expression classification to the file worker.
use super::interface::TypeFactsServicePort;
use crate::domain::node::interface::NodeServicePort;
/// Retain the selected graph reader and recorder for each expression request.
pub(crate) fn new(
    nodes: impl NodeServicePort + Send + Sync + 'static,
    kit: impl ryo_language::Instruments,
) -> impl TypeFactsServicePort + Send + Sync + 'static {
    super::service::TypeFactsService::new(nodes, kit)
}
