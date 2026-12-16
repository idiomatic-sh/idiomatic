//! Bind physical graph reads before selecting a table.
use super::interface::GraphIndexBindingServicePort;
use super::service::GraphIndexBindingService;
use crate::kernels::concepts::graph_read_binding::interface::GraphReadBindingServicePort;

/// Reuse the physical reader and its recorder for every graph operation.
pub fn new(
    reader: impl GraphReadBindingServicePort + Clone + Send + Sync,
) -> impl GraphIndexBindingServicePort<State = ()> + Clone + Send + Sync {
    GraphIndexBindingService::new(reader.observer().clone(), reader)
}
