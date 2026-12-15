//! Builds the `path_globs` port adapters by constructor injection.

use super::interface::PathGlobsOutboundPort;
use instrumentation::Instruments;

/// Builds the fast literal, prefix, and `globset`-backed path glob adapter with measuring `kit`.
#[must_use = "use the returned globset adapter as a PathGlobsOutboundPort"]
pub fn globset<I>(kit: I) -> impl PathGlobsOutboundPort
where
    I: Instruments,
{
    super::adapters::globset::factory::new(kit)
}
