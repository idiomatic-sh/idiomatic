//! Builds the `corpus` port adapters by constructor injection.

use super::adapters::ignore::adapter::CorpusIgnoreAdapter;
use super::adapters::memory::adapter::CorpusMemoryAdapter;
use super::interface::CorpusPort;
use super::types::{CorpusFile, SkippedDirectories};
use instrumentation::Instruments;
use ryo_language::{GivenProjectInventory, RootPath};

/// Builds the disk-backed corpus adapter over `root`, optional `beside` overlay files, `skipped`
/// directory exclusions, and the measuring `kit`.
#[must_use = "use the returned disk corpus adapter as a CorpusPort"]
pub fn ignore<I>(
    root: RootPath,
    beside: Vec<CorpusFile>,
    skipped: SkippedDirectories,
    kit: I,
) -> impl CorpusPort
where
    I: Instruments,
{
    CorpusIgnoreAdapter::new(root, beside, skipped, kit)
}

/// Builds the in-memory corpus adapter over caller-supplied `files`, `inventory`, and the
/// measuring `kit`. Construction makes no filesystem call.
#[must_use = "use the returned memory corpus adapter as a CorpusPort"]
pub fn memory<I>(
    files: Vec<CorpusFile>,
    inventory: GivenProjectInventory,
    kit: I,
) -> impl CorpusPort
where
    I: Instruments,
{
    CorpusMemoryAdapter::new(files, inventory, kit)
}
