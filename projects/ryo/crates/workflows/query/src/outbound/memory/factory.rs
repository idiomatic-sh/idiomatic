//! Builds the `memory` port adapters by constructor injection.

use super::interface::MemoryOutboundPort;
use super::types::MemoryBudget;
use instrumentation::Instruments;

/// Builds the host-backed `sysinfo` memory adapter held to `budget` with measuring `kit`.
#[must_use = "use the returned sysinfo memory adapter as a MemoryOutboundPort"]
pub fn sysinfo<I>(budget: MemoryBudget, kit: I) -> impl MemoryOutboundPort
where
    I: Instruments,
{
    super::adapters::sysinfo::factory::new(budget, kit)
}
