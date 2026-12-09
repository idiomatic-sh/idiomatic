//! Constructor-injection factories for `kept_run` port adapters.

use super::adapters::cached::adapter::KeptRunCachedAdapter;
use super::adapters::off::adapter::KeptRunOffAdapter;
use super::interface::KeptRunPort;
use crate::outbound::cache::interface::CachePort;
use instrumentation::Instruments;

/// Builds the disabled kept-run adapter performing zero hashing and zero store I/O.
#[must_use = "use the constructed off kept-run adapter as a KeptRunPort"]
pub fn off<I>(kit: I) -> impl KeptRunPort
where
    I: Instruments,
{
    KeptRunOffAdapter::new(kit)
}

/// Builds a kept-run adapter backed by `cache` for cross-run snapshot replay and publication.
#[must_use = "use the constructed cached kept-run adapter as a KeptRunPort"]
pub fn cached<C, I>(cache: C, kit: I) -> impl KeptRunPort
where
    C: CachePort + 'static,
    I: Instruments,
{
    KeptRunCachedAdapter::new(cache, kit)
}
