//! Contract for narrow per-slot project observation and lazy source reads.

use super::types::{
    FinishedObservations, ReadMeasurement, ScannedDigests, SlotDisk, SlotProjectInit,
    SlotProjectPhase, WorkerReadFailures,
};
use crate::domain::answer_codec::types::{ContentDigest, EncodedSlice};
use crate::outbound::corpus::errors::CorpusError;
use crate::outbound::corpus::interface::CorpusOutboundPort;
use crate::outbound::corpus::types::{CorpusEntry, FileVersion};
use ryo_engine::source_read::interface::SourceReadServicePort;
use ryo_language::author::types::{ObservedEntryState, RootPath};
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort;
use std::path::Path;

/// Narrow host constructing per-slot project observers bound only to corpus and answer-codec ports.
pub(crate) trait SlotObserverServicePort: Send + Sync {
    /// Corpus rooted once per dynamic-disk request.
    type Disk: CorpusOutboundPort;
    /// Bind the dynamic disk adapter when a request supplies its own root.
    fn disk_for_root(&self, root: &RootPath) -> SlotDisk<Self::Disk>;
    /// Borrowed per-slot project and source observer passed into `ryo_engine`.
    type Observer<'a>: From<(&'a Self, SlotProjectInit<'a>)> + SlotObserverSessionServicePort
    where
        Self: 'a;

    /// Observes one filesystem entry on the bound corpus adapter rooted at `root`.
    fn observe_entry(&self, root: &RootPath, path: &Path) -> ObservedEntryState;

    /// Reads one file version from the bound corpus adapter rooted at `root`, optionally recording
    /// `query.query.read`.
    ///
    /// # Errors
    ///
    /// Returns [`CorpusError`] if the underlying entry is missing, unreadable, unstable, or too large.
    fn read_entry(
        &self,
        root: &RootPath,
        entry: CorpusEntry<'_>,
        measure: ReadMeasurement,
    ) -> Result<FileVersion, CorpusError>;

    /// Hashes one byte slice with the bound answer-codec digest function.
    fn digest_bytes(&self, bytes: EncodedSlice<'_>) -> ContentDigest;
}

/// Narrow per-slot observer bridge recording physical disk observations and lazy-read stability.
pub(crate) trait SlotObserverSessionServicePort:
    FileProjectServicePort + SourceReadServicePort + Send + Sync
{
    /// Switches between physical and overlay lookup phases.
    fn set_phase(&mut self, phase: SlotProjectPhase);

    /// Installs per-file scanned content digests for cross-file lazy-read verification.
    fn set_scanned_digests(&mut self, digests: ScannedDigests);

    /// Records one physical disk observation into this slot's bounded observation log.
    fn record_entry(&self, path: &Path, state: ObservedEntryState);

    /// Drains lazy read failures into `worker_failures` and returns recorded disk observations.
    fn finish_entries(&self, worker_failures: &mut WorkerReadFailures) -> FinishedObservations;
}
