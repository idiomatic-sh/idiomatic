//! Narrow per-slot project observer and lazy-read bridge isolating `ryo_engine` sessions from the
//! full query pipeline environment.

use super::interface::{SlotObserverServicePort, SlotObserverSessionServicePort};
use super::types::ScannedDigests;
use super::types::WorkerReadFailures;
use super::types::{
    FinishedObservations, ReadMeasurement, SlotDisk, SlotProjectInit, SlotProjectPhase,
};
use crate::application::pipeline::constants::{
    CHANGED_WHILE_READING_MESSAGE, DISK_OBSERVATION_LOG,
};
use crate::application::pipeline::types::{
    DiskAccess, DiskObservationLog, HeldFile, HeldReadFailure, HeldSource, ObservationCompleteness,
    QueryPoint, ReadFailureKind, RecordedObservations, SelectedCorpus, StampMatch,
};
use crate::domain::answer_codec::interface::AnswerCodecServicePort;
use crate::domain::answer_codec::types::{ContentDigest, EncodedSlice};
use crate::domain::route::types::FileIndex;
use crate::outbound::corpus::errors::CorpusError;
use crate::outbound::corpus::interface::CorpusOutboundPort;
use crate::outbound::corpus::types::{
    CorpusEntry, FileVersion, OwnedCorpusEntry, RequestRoot, Stamp,
};
use instrumentation::{Instruments, PointName};
use ryo_engine::scan::types::InputReadFailure;
use ryo_engine::source_read::interface::SourceReadServicePort as CrossFileSource;
use ryo_engine::source_read::types::ProjectSource;
use ryo_language::author::types::{
    Bytes, EntryObservation, FilePath, GivenProjectInventory, ObservedEntries, ObservedEntryState,
    ProjectInventoryCompleteness, ProjectSearchScope, RootPath, SourcePath,
};
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

/// Narrow host owning shared handles to only the corpus and answer-codec ports so per-slot
/// [`SlotProjectObserverReader`] handles stay compact when passed into `ryo_engine`.
#[derive(Debug)]
pub(super) struct SlotObserverService<ObservationSources, I> {
    /// Observation sources.
    sources: ObservationSources,
    /// Measurement kit injected at composition.
    instruments: I,
}
/// Observation sources.
pub(super) struct ObservationSources<Source, AC> {
    /// Shared selected corpus adapter bundle for live physical probes and lazy reads.
    corpus: Arc<Source>,
    /// Shared answer-codec service for verifying scanned content digests on deferred reads.
    answer_codec: Arc<AC>,
}

impl<DC, MC, AC, I: Clone> Clone
    for SlotObserverService<ObservationSources<SelectedCorpus<DC, MC>, AC>, I>
{
    fn clone(&self) -> Self {
        Self {
            sources: ObservationSources {
                corpus: Arc::clone(&self.sources.corpus),
                answer_codec: Arc::clone(&self.sources.answer_codec),
            },
            instruments: self.instruments.clone(),
        }
    }
}

impl<DC, MC, AC, I> SlotObserverService<ObservationSources<SelectedCorpus<DC, MC>, AC>, I>
where
    DC: CorpusOutboundPort,
    MC: CorpusOutboundPort,
    AC: AnswerCodecServicePort,
    I: Instruments,
{
    /// Constructs one narrow observer host bound to `corpus`, `answer_codec`, and `instruments`.
    pub(super) const fn new(
        corpus: Arc<SelectedCorpus<DC, MC>>,
        answer_codec: Arc<AC>,
        instruments: I,
    ) -> Self {
        Self {
            sources: ObservationSources {
                corpus,
                answer_codec,
            },
            instruments,
        }
    }
}

impl<DC, MC, AC, I> SlotObserverServicePort
    for SlotObserverService<ObservationSources<SelectedCorpus<DC, MC>, AC>, I>
where
    DC: CorpusOutboundPort,
    MC: CorpusOutboundPort,
    AC: AnswerCodecServicePort,
    I: Instruments,
{
    type Disk = DC;
    fn disk_for_root(&self, root: &RootPath) -> SlotDisk<DC> {
        match self.sources.corpus.as_ref() {
            SelectedCorpus::DynamicDisk(port) => {
                SlotDisk::Dynamic(port.for_root(RequestRoot::from(root.clone())))
            }
            SelectedCorpus::Disk(_, _) | SelectedCorpus::Memory(_) => SlotDisk::Shared,
        }
    }
    type Observer<'a>
        = SlotProjectObserverReader<'a, Self>
    where
        Self: 'a;

    fn observe_entry(&self, root: &RootPath, path: &Path) -> ObservedEntryState {
        match self.sources.corpus.as_ref() {
            SelectedCorpus::Disk(port, _) => port.observe_entry(path),
            SelectedCorpus::DynamicDisk(port) => port
                .for_root(RequestRoot::from(root.clone()))
                .observe_entry(path),
            SelectedCorpus::Memory(port) => port.observe_entry(path),
        }
    }

    fn read_entry(
        &self,
        root: &RootPath,
        entry: CorpusEntry<'_>,
        measure: ReadMeasurement,
    ) -> Result<FileVersion, CorpusError> {
        match measure {
            ReadMeasurement::Measured => {
                let start = self.instruments.enter(PointName::from(QueryPoint::Read));
                let result = match self.sources.corpus.as_ref() {
                    SelectedCorpus::Disk(port, _) => port.read(entry),
                    SelectedCorpus::DynamicDisk(port) => {
                        port.for_root(RequestRoot::from(root.clone())).read(entry)
                    }
                    SelectedCorpus::Memory(port) => port.read(entry),
                };
                self.instruments.leave(start, &[]);
                result
            }
            ReadMeasurement::Unmeasured => match self.sources.corpus.as_ref() {
                SelectedCorpus::Disk(port, _) => port.read(entry),
                SelectedCorpus::DynamicDisk(port) => {
                    port.for_root(RequestRoot::from(root.clone())).read(entry)
                }
                SelectedCorpus::Memory(port) => port.read(entry),
            },
        }
    }

    fn digest_bytes(&self, bytes: EncodedSlice<'_>) -> ContentDigest {
        self.sources.answer_codec.digest_bytes(bytes)
    }
}

/// Narrow per-slot project and source observer carrying only a shared reference to the compact
/// [`SlotObserverService`] owner.
pub(super) struct SlotProjectObserverReader<'a, H: SlotObserverServicePort> {
    /// Owning narrow observer service supplying corpus and answer-codec operations.
    host: &'a H,
    /// Effective root path for this slot.
    root: &'a RootPath,
    /// Per-slot rooted disk corpus initialized once when `DynamicDisk` is active.
    slot_corpus: SlotDisk<H::Disk>,
    /// Paths supplied via `given_sources` or `beside` overlays.
    overlay_paths: &'a BTreeSet<FilePath>,
    /// Supplied entry inventory in input order.
    given_inventory: &'a GivenProjectInventory,
    /// Search scope declared on the request.
    search_scope: &'a ProjectSearchScope,
    /// Whether physical disk observation is permitted after overlay checks.
    disk_access: DiskAccess,
    /// Admitted slot files sorted by path for stamped lazy reads and digest checks.
    slot_files: &'a [HeldFile],
    /// Active phase (`Physical` or `Overlay`).
    phase: SlotProjectPhase,
    /// Per-file content digests computed during parallel scan for cross-file read verification.
    scanned_digests: BTreeMap<FileIndex, ContentDigest>,
    /// Thread-safe recorder capturing physical disk observations and lazy read failures.
    observations: DiskObservationLog,
}

impl<'a, H: SlotObserverServicePort> From<(&'a H, SlotProjectInit<'a>)>
    for SlotProjectObserverReader<'a, H>
{
    fn from((host, init): (&'a H, SlotProjectInit<'a>)) -> Self {
        let slot_corpus = host.disk_for_root(init.root);
        Self {
            host,
            root: init.root,
            slot_corpus,
            overlay_paths: init.overlay_paths,
            given_inventory: init.given_inventory,
            search_scope: init.search_scope,
            disk_access: init.disk_access,
            slot_files: init.slot_files,
            phase: SlotProjectPhase::Physical,
            scanned_digests: BTreeMap::new(),
            observations: DiskObservationLog {
                inner: Mutex::new(RecordedObservations::default()),
            },
        }
    }
}

impl<H: SlotObserverServicePort> SlotProjectObserverReader<'_, H> {
    /// Resolves one path strictly from the in-memory `given_inventory` without probing disk.
    fn observe_given_only(&self, path: &Path) -> ObservedEntryState {
        if let Some(raw) = path.to_str() {
            for entry in &self.given_inventory.entries {
                if entry.path.as_ref() == raw {
                    return entry.state;
                }
            }
        }
        if self.given_inventory.completeness
            == ProjectInventoryCompleteness::CompleteWithinDeclaredScope
        {
            ObservedEntryState::Missing
        } else {
            ObservedEntryState::Unknown
        }
    }

    /// Looks up or probes one physical disk entry once per slot execution, never probing disk when
    /// `disk_access` is [`DiskAccess::GivenOnly`].
    fn observe_disk_in_slot(&self, path: &Path) -> ObservedEntryState {
        if self.disk_access == DiskAccess::GivenOnly {
            return self.observe_given_only(path);
        }
        if let Some(raw) = path.to_str() {
            let key = FilePath::from(raw.to_owned());
            let guard = self
                .observations
                .inner
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if let Some(&cached) = guard.entries.get(&key) {
                return cached;
            }
        }
        let state = match &self.slot_corpus {
            SlotDisk::Dynamic(port) => port.observe_entry(path),
            SlotDisk::Shared => self.host.observe_entry(self.root, path),
        };
        self.record_observation(path, state);
        state
    }

    /// Records one physical disk observation into this slot's bounded observation log, marking the
    /// slot unpublishable if two observations for the same path disagree.
    fn record_observation(&self, path: &Path, state: ObservedEntryState) {
        let mut guard = self
            .observations
            .inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(raw) = path.to_str() {
            let key = FilePath::from(raw.to_owned());
            if let Some(&existing) = guard.entries.get(&key) {
                if existing != state {
                    guard.completeness = ObservationCompleteness::UnrecordableSeen;
                }
            } else if guard.entries.len() < DISK_OBSERVATION_LOG {
                let _prev = guard.entries.insert(key, state);
            } else {
                guard.completeness = ObservationCompleteness::UnrecordableSeen;
            }
        } else {
            guard.completeness = ObservationCompleteness::UnrecordableSeen;
        }
    }

    /// Records one cross-file lazy on-disk read failure or digest mismatch under the bounded cap.
    fn record_read_failure(&self, file_index: FileIndex, failure: HeldReadFailure) {
        let mut guard = self
            .observations
            .inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if guard.read_failures.contains_key(&file_index)
            || guard.read_failures.len() < DISK_OBSERVATION_LOG
        {
            let _inserted = guard.read_failures.entry(file_index).or_insert(failure);
        } else {
            guard.completeness = ObservationCompleteness::UnrecordableSeen;
        }
    }
}

impl<DC, MC, AC, I> SlotObserverSessionServicePort
    for SlotProjectObserverReader<
        '_,
        SlotObserverService<ObservationSources<SelectedCorpus<DC, MC>, AC>, I>,
    >
where
    DC: CorpusOutboundPort,
    MC: CorpusOutboundPort,
    AC: AnswerCodecServicePort,
    I: Instruments,
{
    fn set_phase(&mut self, phase: SlotProjectPhase) {
        self.phase = phase;
    }

    fn set_scanned_digests(&mut self, digests: ScannedDigests) {
        self.scanned_digests = digests.0;
    }

    fn record_entry(&self, path: &Path, state: ObservedEntryState) {
        self.record_observation(path, state);
    }

    fn finish_entries(&self, worker_failures: &mut WorkerReadFailures) -> FinishedObservations {
        let mut guard = self
            .observations
            .inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        for (file_index, failure) in std::mem::take(&mut guard.read_failures) {
            let _inserted = worker_failures.entry(file_index).or_insert(failure);
        }
        let mut entries = Vec::with_capacity(guard.entries.len());
        for (path, &state) in &guard.entries {
            entries.push(EntryObservation {
                path: path.clone(),
                state,
            });
        }
        FinishedObservations {
            entries,
            completeness: guard.completeness,
        }
    }
}

impl<H: SlotObserverServicePort> FileProject for SlotProjectObserverReader<'_, H> {
    fn entry(&self, path: &Path) -> ObservedEntryState {
        if self.phase == SlotProjectPhase::Overlay {
            if let Some(raw) = path.to_str() {
                let file_path = FilePath::from(raw.to_owned());
                if self.overlay_paths.contains(&file_path) {
                    return ObservedEntryState::File;
                }
                let prefix = format!("{raw}/");
                for candidate in self.overlay_paths {
                    if candidate.as_ref().starts_with(prefix.as_str()) {
                        return ObservedEntryState::Directory;
                    }
                }
                for entry in &self.given_inventory.entries {
                    if entry.path == file_path {
                        return entry.state;
                    }
                }
            }
            if self.disk_access == DiskAccess::Permitted {
                self.observe_disk_in_slot(path)
            } else {
                self.observe_given_only(path)
            }
        } else {
            self.observe_disk_in_slot(path)
        }
    }

    fn entries(&self, paths: &[FilePath]) -> ObservedEntries {
        let mut entries = Vec::with_capacity(paths.len());
        for path in paths {
            entries.push(EntryObservation {
                path: path.clone(),
                state: self.entry(Path::new(path.as_ref())),
            });
        }
        ObservedEntries::from(entries)
    }

    fn search_scope(&self) -> &ProjectSearchScope {
        self.search_scope
    }
}

impl<H: SlotObserverServicePort> CrossFileSource for SlotProjectObserverReader<'_, H> {
    fn read_bytes(&self, path: SourcePath<'_>) -> ProjectSource {
        if self.disk_access == DiskAccess::GivenOnly {
            return ProjectSource::Unavailable;
        }
        let Some(file_key) = find_held_file_index(self.slot_files, path) else {
            return ProjectSource::Unavailable;
        };
        let Some(held) = self.slot_files.get(usize::from(file_key)) else {
            return ProjectSource::Unavailable;
        };
        let (entry_ref, expected_entry) = match &held.source {
            HeldSource::Resident(bytes) => {
                return ProjectSource::Bytes(Bytes::from(bytes.0.clone()));
            }
            HeldSource::OnDisk { entry, .. } => (CorpusEntry::from(entry), entry),
            HeldSource::Unavailable => return ProjectSource::Unavailable,
        };
        let read_res = match &self.slot_corpus {
            SlotDisk::Dynamic(port) => port.read(entry_ref),
            SlotDisk::Shared => {
                self.host
                    .read_entry(self.root, entry_ref, ReadMeasurement::Unmeasured)
            }
        };
        match read_res {
            Ok(version) => {
                let stamp_changed =
                    stamp_matches(expected_entry, &version.stamp) == StampMatch::Changed;
                let digest_changed = match self.scanned_digests.get(&file_key) {
                    Some(&expected) => {
                        self.host.digest_bytes(EncodedSlice(version.bytes.as_ref())) != expected
                    }
                    None => false,
                };
                if stamp_changed || digest_changed {
                    let failure = HeldReadFailure {
                        kind: ReadFailureKind::Unstable,
                        reason: InputReadFailure::from(CHANGED_WHILE_READING_MESSAGE.to_owned()),
                    };
                    self.record_read_failure(file_key, failure);
                    return ProjectSource::Unavailable;
                }
                ProjectSource::Bytes(Bytes::from(version.bytes))
            }
            Err(err) => {
                self.record_read_failure(file_key, corpus_error_to_held_failure(err));
                ProjectSource::Unavailable
            }
        }
    }
}

/// Binary-searches sorted `slot_files` for `target`.
fn find_held_file_index(slot_files: &[HeldFile], target: SourcePath<'_>) -> Option<FileIndex> {
    match slot_files.binary_search_by(|held| held.path.as_ref().cmp(target.as_ref())) {
        Ok(idx) => Some(FileIndex::from(idx)),
        Err(_) => None,
    }
}

/// Checks whether a corpus entry's admission stamp still matches the post-read stamp.
fn stamp_matches(entry: &OwnedCorpusEntry, observed: &Stamp) -> StampMatch {
    match entry {
        OwnedCorpusEntry::Stamped(expected) if expected.stamp != *observed => StampMatch::Changed,
        OwnedCorpusEntry::Stamped(_) => StampMatch::Matched,
    }
}

/// Maps a corpus read error into a typed [`HeldReadFailure`].
fn corpus_error_to_held_failure(err: CorpusError) -> HeldReadFailure {
    let (kind, reason) = match err {
        CorpusError::Missing { reason, .. } => {
            (ReadFailureKind::Missing, InputReadFailure::from(reason))
        }
        err @ CorpusError::Unreadable { .. } => (
            ReadFailureKind::Unreadable,
            InputReadFailure::from(err.to_string()),
        ),
        err @ CorpusError::Unstable { .. } => (
            ReadFailureKind::Unstable,
            InputReadFailure::from(err.to_string()),
        ),
        err @ CorpusError::TooLarge { .. } => (
            ReadFailureKind::TooLarge,
            InputReadFailure::from(err.to_string()),
        ),
    };
    HeldReadFailure { kind, reason }
}
