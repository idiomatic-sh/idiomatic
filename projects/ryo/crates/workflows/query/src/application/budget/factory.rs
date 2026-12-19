//! Bind the resident-memory probe, run limit and recorder.
use super::interface::BudgetServicePort;
use super::service::BudgetService;
use super::types::BudgetLimit;
use crate::outbound::memory::interface::MemoryOutboundPort;
use crate::outbound::memory::types::SelectedMemory;
use instrumentation::Instruments;

/// Construct a guard that reads fresh usage against a fixed or probed limit.
pub(crate) fn new<M>(
    memory: SelectedMemory<M>,
    limit: impl Into<BudgetLimit>,
    kit: impl Instruments,
) -> impl BudgetServicePort + Clone
where
    M: MemoryOutboundPort,
{
    BudgetService::new(memory, limit.into(), kit)
}
