//! Bind the resident-memory probe, run limit and recorder.
use super::interface::BudgetServicePort;
use super::service::BudgetService;
use crate::outbound::memory::interface::MemoryOutboundPort;
use crate::outbound::memory::types::MemoryBytes;
use instrumentation::Instruments;

/// Construct a guard that reads fresh usage against a fixed limit.
pub(crate) fn new(
    memory: impl MemoryOutboundPort,
    limit: MemoryBytes,
    kit: impl Instruments,
) -> impl BudgetServicePort {
    BudgetService::new(memory, limit, kit)
}
