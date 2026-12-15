//! Builds the `corpus` port adapters by constructor injection.
use super::adapters::ignore::types::ObservedEntriesCache;
use super::adapters::memory::types::UnknownObservations;
use super::interface::CorpusOutboundPort;
use super::types::{CorpusFile, SkippedDirectories};
use instrumentation::Instruments;
use ryo_language::{GivenProjectInventory, RootPath};

/// Builds the disk-backed corpus adapter over `root`, optional `beside` overlay files, `skipped`
/// directory exclusions, and the measuring `kit`.
#[must_use = "use the returned disk corpus adapter as a CorpusOutboundPort"]
pub fn ignore<I>(
    root: RootPath,
    beside: Vec<CorpusFile>,
    skipped: SkippedDirectories,
    kit: I,
) -> impl CorpusOutboundPort
where
    I: Instruments,
{
    super::adapters::ignore::factory::new(
        root,
        beside,
        skipped,
        ObservedEntriesCache::default(),
        kit,
    )
}

/// Builds the in-memory corpus adapter over caller-supplied `files`, `inventory`, and the
/// measuring `kit`. Construction makes no filesystem call.
#[must_use = "use the returned memory corpus adapter as a CorpusOutboundPort"]
pub fn memory<I>(
    files: Vec<CorpusFile>,
    inventory: GivenProjectInventory,
    kit: I,
) -> impl CorpusOutboundPort
where
    I: Instruments,
{
    super::adapters::memory::factory::new(files, inventory, UnknownObservations::default(), kit)
}
