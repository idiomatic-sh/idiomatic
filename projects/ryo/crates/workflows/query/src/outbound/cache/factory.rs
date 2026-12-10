//! Constructor-injection factories for `cache` port adapters.

use super::adapters::discard::adapter::CacheDiscardAdapter;
use super::adapters::file::adapter::CacheFileAdapter;
use super::adapters::memory::adapter::CacheMemoryAdapter;
use super::interface::CachePort;
use super::types::CacheLocation;
use instrumentation::Instruments;

/// Builds the on-disk findings store at `.ryo_cache/findings.bin` inside `location`.
#[must_use = "use the constructed file cache adapter as a CachePort"]
pub fn file<I>(location: CacheLocation, kit: I) -> impl CachePort
where
    I: Instruments,
{
    CacheFileAdapter::new(location, kit)
}

/// Builds a bounded in-memory findings store for reuse within one process.
#[must_use = "use the constructed memory cache adapter as a CachePort"]
pub fn memory<I>(kit: I) -> impl CachePort
where
    I: Instruments,
{
    CacheMemoryAdapter::new(kit)
}

/// Builds a no-op findings store that always reads empty and discards all keeps.
#[must_use = "use the constructed discard cache adapter as a CachePort"]
pub fn discard<I>(kit: I) -> impl CachePort
where
    I: Instruments,
{
    CacheDiscardAdapter::new(kit)
}
