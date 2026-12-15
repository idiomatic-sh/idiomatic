//! Construct the module context adapter for one worker.

use crate::domain::module_context::interface::{
    InventoryContextServicePort, ModuleContextServicePort,
};
use crate::outbound::module_context::interface::ModuleContextOutboundPort;

/// Bind the worker's instruments and selected policies.
pub(crate) fn new<I, C, V>(
    context: C,
    inventory: V,
    instruments: I,
) -> impl ModuleContextOutboundPort
where
    I: ryo_language::Instruments,
    C: ModuleContextServicePort + Send + Sync,
    V: InventoryContextServicePort + Send + Sync,
{
    super::adapter::ModuleContextFilesystemAdapter::new(context, inventory, instruments)
}
