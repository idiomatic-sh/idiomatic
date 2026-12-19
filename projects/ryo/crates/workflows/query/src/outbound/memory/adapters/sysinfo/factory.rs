//! Construct the sysinfo adapter behind the memory port.

use super::adapter::MemorySysinfoAdapter;
use crate::outbound::memory::interface::MemoryOutboundPort;
use crate::outbound::memory::types::MemoryBudget;
use instrumentation::Instruments;

/// Bind the caller's inputs to the sysinfo adapter.
#[must_use = "use the constructed memory port"]
pub(crate) fn new<I>(budget: MemoryBudget, instruments: I) -> impl MemoryOutboundPort
where
    I: Instruments,
{
    MemorySysinfoAdapter::new(budget, instruments)
}
