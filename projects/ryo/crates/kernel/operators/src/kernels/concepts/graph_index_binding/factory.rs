//! Bind physical graph reads before selecting a table.
use super::interface::GraphIndexBindingServicePort;
use super::service::GraphIndexBindingService;
use crate::kernels::concepts::graph_read_binding::interface::GraphReadBindingServicePort;
use instrumentation::Instruments;

/// Bind the index recorder independently of the injected physical reader.
pub fn new<I>(
    kit: I,
    reader: impl GraphReadBindingServicePort<Kit = I> + Clone + Send + Sync,
) -> impl GraphIndexBindingServicePort<State = (), Kit = I> + Clone + Send + Sync
where
    I: Instruments,
{
    GraphIndexBindingService::new(kit, reader)
}
