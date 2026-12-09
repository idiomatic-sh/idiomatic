//! Builds the `path_globs` port adapters by constructor injection.

use super::adapters::globset::adapter::PathGlobsGlobsetAdapter;
use super::interface::PathGlobsPort;
use instrumentation::Instruments;

/// Builds the fast literal, prefix, and `globset`-backed path glob adapter with measuring `kit`.
#[must_use = "use the returned globset adapter as a PathGlobsPort"]
pub fn globset<I>(kit: I) -> impl PathGlobsPort
where
    I: Instruments,
{
    PathGlobsGlobsetAdapter::new(kit)
}
