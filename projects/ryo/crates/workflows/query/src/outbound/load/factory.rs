//! Constructor-injection factory for `load` port adapters.

use super::adapters::programs::adapter::LoadProgramsAdapter;
use super::interface::LoadPort;
use super::types::PackCachePolicy;
use instrumentation::Instruments;
use ryo_programs::Load;

/// Wraps a `ryo_programs::Load` service as the `load` port without on-disk pack caching.
#[must_use = "use the constructed programs load adapter as a LoadPort"]
pub fn programs<L, I>(loader: L, kit: I) -> impl LoadPort
where
    L: Load + 'static,
    I: Instruments,
{
    LoadProgramsAdapter::new(loader, kit)
}

/// Wraps a `ryo_programs::Load` service with a configurable fail-closed on-disk `.ryopack` cache.
#[must_use = "use the constructed cached programs load adapter as a LoadPort"]
pub fn programs_with_cache<L, I>(loader: L, cache: PackCachePolicy, kit: I) -> impl LoadPort
where
    L: Load + 'static,
    I: Instruments,
{
    LoadProgramsAdapter::with_cache(loader, cache, kit)
}
