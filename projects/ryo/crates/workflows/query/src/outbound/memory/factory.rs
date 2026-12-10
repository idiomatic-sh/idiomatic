//! Builds the `memory` port adapters by constructor injection.

use super::adapters::sysinfo::adapter::MemorySysinfoAdapter;
use super::interface::MemoryPort;
use super::types::MemoryBudget;
use instrumentation::Instruments;

/// Builds the host-backed `sysinfo` memory adapter held to `budget` with measuring `kit`.
#[must_use = "use the returned sysinfo memory adapter as a MemoryPort"]
pub fn sysinfo<I>(budget: MemoryBudget, kit: I) -> impl MemoryPort
where
    I: Instruments,
{
    MemorySysinfoAdapter::new(budget, kit)
}
