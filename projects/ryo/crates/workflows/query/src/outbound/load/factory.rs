//! Constructor-injection factory for `load` port adapters.

use super::adapters::programs::adapter::LoadProgramsAdapter;
use super::adapters::programs::concepts::pack_key::service::PackKeyService;
use super::interface::LoadPort;
use super::types::PackCachePolicy;
use instrumentation::Instruments;
use ryo_programs::Load;
use ryo_relations::Catalog;

/// Wraps a `ryo_programs::Load` service as the `load` port without on-disk pack caching.
#[must_use = "use the constructed programs load adapter as a LoadPort"]
pub fn programs<L, I>(loader: L, kit: I) -> impl LoadPort
where
    L: Load + 'static,
    I: Instruments,
{
    LoadProgramsAdapter::new(loader, kit)
}

/// Wraps a `ryo_programs::Load` service with canonical BLAKE3 keys and a fail-closed on-disk `.ryopack` cache.
#[must_use = "use the constructed cached programs load adapter as a LoadPort"]
pub fn programs_with_blake3_cache<L, C, I>(
    loader: L,
    catalog: C,
    cache: PackCachePolicy,
    kit: I,
) -> impl LoadPort
where
    L: Load + 'static,
    C: Catalog + Send + Sync,
    I: Instruments,
{
    LoadProgramsAdapter::with_cache(
        loader,
        cache,
        PackKeyService::new(catalog, kit.clone()),
        kit,
    )
}
