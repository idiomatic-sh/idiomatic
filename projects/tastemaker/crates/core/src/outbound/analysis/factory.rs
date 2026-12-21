//! Builds the analysis adapters, one function each. A factory builds nothing else, chooses nothing, and is called only by
//! an edge, which links the languages and hands them over.

/// The ryo adapter: ryo's SDK over the languages the edge linked, keeping nothing between its lint calls.
#[must_use]
pub fn ryo<L>(
    languages: L,
    settings: super::types::AnalysisSettings,
) -> impl crate::outbound::analysis::interface::AnalysisPort
where
    L: ryo::query::LanguageBundle,
{
    super::adapters::ryo::adapter::AnalysisRyoAdapter::with_cache(
        languages,
        settings,
        ryo::query::LinterCache::Off,
    )
}

/// The ryo adapter running inline on the caller's thread with no disk cache or extra worker pool.
#[must_use]
pub fn ryo_inline<L>(
    languages: L,
    memory: super::types::Memory,
) -> impl crate::outbound::analysis::interface::AnalysisPort
where
    L: ryo::query::LanguageBundle,
{
    super::adapters::ryo::adapter::AnalysisRyoAdapter::inline(languages, memory)
}

/// The ryo adapter as `ryo` builds it, keeping what a lint call leaves for the next in ryo's own directory of `store`,
/// under the build that runs; under `-n/--dry-run` it keeps nothing.
#[must_use]
pub fn ryo_kept<L>(
    languages: L,
    settings: super::types::AnalysisSettings,
    store: &tastemaker_values::domain::settings::types::Store,
) -> impl crate::outbound::analysis::interface::AnalysisPort + use<L>
where
    L: ryo::query::LanguageBundle,
{
    super::adapters::ryo::adapter::AnalysisRyoAdapter::kept(languages, settings, store)
}
