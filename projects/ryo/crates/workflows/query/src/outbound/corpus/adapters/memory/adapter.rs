//! In-memory `CorpusOutboundPort` adapter over caller-supplied files and `GivenProjectInventory`.

use super::constants::{CANONICAL_SEPARATOR, CANONICAL_SEPARATOR_STR};
use super::types::UnknownObservations;
use crate::outbound::corpus::constants::{
    CANNOT_READ_FILE, FILE_NOT_IN_CORPUS, MAX_READ_FILE_BYTES,
};
use crate::outbound::corpus::errors::CorpusError;
use crate::outbound::corpus::interface::CorpusOutboundPort;
use crate::outbound::corpus::types::{
    CorpusCount, CorpusEntry, CorpusFile, CorpusInput, CorpusInventory, CorpusListing,
    CorpusOutcome, CorpusPoint, EntryIndex, FileExecutable, FileObservation, FileOrigin, FileSize,
    FileStat, FileVersion, ObservationStatus, OriginatingRoot, OwnedCorpusEntry, ReadFailure,
    ReadOutcome, RootState, Stamp, StampedEntry, StatOutcome,
};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_language::author::types::{
    FilePath, GivenProjectInventory, ObservedEntryState, ProjectInventoryCompleteness,
};
use std::borrow::Borrow;
use std::path::{MAIN_SEPARATOR, Path};
use std::sync::PoisonError;

/// In-memory corpus adapter serving caller-supplied files without any filesystem I/O.
#[derive(Debug)]
pub(super) struct CorpusMemoryAdapter<I, C> {
    /// Supplied files in caller order (duplicates preserved for `inventory`).
    files: Vec<CorpusFile>,
    /// O(1) index mapping canonical file path to last-occurrence index in `files`
    /// (matching `CorpusInventory` last-wins overlay resolution).
    by_path: FxHashMap<FilePath, EntryIndex>,
    /// O(1) index of ancestor directory prefixes derived from `files`.
    file_dirs: FxHashSet<FilePath>,
    /// O(1) index of explicit `GivenProjectInventory` entries (first occurrence wins).
    inventory_entries: FxHashMap<FilePath, ObservedEntryState>,
    /// O(1) index of ancestor directory prefixes derived from present inventory entries.
    inventory_dirs: FxHashSet<FilePath>,
    /// Completeness policy of the supplied `GivenProjectInventory`.
    inventory_completeness: ProjectInventoryCompleteness,
    /// Bounded record of lookups answered `ObservedEntryState::Unknown`.
    unknown_observations: C,
    /// Measuring kit injected at construction.
    instruments: I,
}

/// Inserts every strict ancestor directory prefix of `path` into `dirs`.
fn insert_ancestor_dirs(path: &FilePath, dirs: &mut FxHashSet<FilePath>) {
    let raw = path.as_ref();
    if !raw.is_empty() {
        let _: bool = dirs.insert(FilePath::from(String::new()));
    }
    for (idx, _) in raw.match_indices(CANONICAL_SEPARATOR) {
        if let Some(prefix) = raw.get(..idx) {
            let _: bool = dirs.insert(FilePath::from(prefix.to_owned()));
        }
    }
}

impl<I, C: Borrow<UnknownObservations>> CorpusMemoryAdapter<I, C> {
    /// Builds an in-memory corpus adapter with zero filesystem calls and O(1) path indices.
    #[must_use = "use the constructed memory corpus adapter as a CorpusOutboundPort"]
    pub(super) fn new(
        files: Vec<CorpusFile>,
        project_inventory: GivenProjectInventory,
        unknown_observations: C,
        instruments: I,
    ) -> Self {
        let mut by_path = FxHashMap::with_capacity_and_hasher(files.len(), FxBuildHasher);
        let mut file_dirs = FxHashSet::default();
        for (idx, file) in files.iter().enumerate() {
            let _: Option<EntryIndex> = by_path.insert(file.path.clone(), EntryIndex(idx));
            insert_ancestor_dirs(&file.path, &mut file_dirs);
        }
        let mut inventory_entries =
            FxHashMap::with_capacity_and_hasher(project_inventory.entries.len(), FxBuildHasher);
        let mut inventory_dirs = FxHashSet::default();
        for entry in project_inventory.entries {
            if matches!(
                entry.state,
                ObservedEntryState::File
                    | ObservedEntryState::Directory
                    | ObservedEntryState::Other
            ) {
                insert_ancestor_dirs(&entry.path, &mut inventory_dirs);
            }
            let _: &mut ObservedEntryState =
                inventory_entries.entry(entry.path).or_insert(entry.state);
        }
        Self {
            files,
            by_path,
            file_dirs,
            inventory_entries,
            inventory_dirs,
            inventory_completeness: project_inventory.completeness,
            unknown_observations,
            instruments,
        }
    }

    /// Looks up the active supplied file matching `path` in O(1) time.
    fn lookup(&self, path: &FilePath) -> Option<&CorpusFile> {
        let &EntryIndex(idx) = self.by_path.get(path)?;
        self.files.get(idx)
    }

    /// Evaluates `observe_entry` against indexed supplied files and `GivenProjectInventory` in O(1).
    fn resolve_observation(&self, normalized: &FilePath) -> ObservedEntryState {
        if self.by_path.contains_key(normalized) {
            return ObservedEntryState::File;
        }
        if self.file_dirs.contains(normalized) {
            return ObservedEntryState::Directory;
        }
        if let Some(&state) = self.inventory_entries.get(normalized) {
            return state;
        }
        if self.inventory_dirs.contains(normalized) {
            return ObservedEntryState::Directory;
        }
        match self.inventory_completeness {
            ProjectInventoryCompleteness::CompleteWithinDeclaredScope => {
                ObservedEntryState::Missing
            }
            ProjectInventoryCompleteness::Partial => ObservedEntryState::Unknown,
        }
    }
}

/// Validates size-ceiling and stamp-stability invariants for an in-memory read identically to disk.
fn validate_memory_read(
    path: &FilePath,
    observed_len: FileSize,
    actual_stamp: &Stamp,
    expected_stamp: Option<&Stamp>,
    max_read_bytes: FileSize,
) -> Result<(), CorpusError> {
    if observed_len > max_read_bytes {
        return Err(CorpusError::TooLarge {
            path: path.clone(),
            size: observed_len,
        });
    }
    if expected_stamp.is_some_and(|expected| expected != actual_stamp) {
        return Err(CorpusError::Unstable { path: path.clone() });
    }
    Ok(())
}

/// Test-only access to the pure in-memory read validation check.
#[cfg(test)]
pub(super) fn validate_memory_read_for_test(
    path: &FilePath,
    observed_len: FileSize,
    actual_stamp: &Stamp,
    expected_stamp: Option<&Stamp>,
    max_read_bytes: FileSize,
) -> Result<(), CorpusError> {
    validate_memory_read(
        path,
        observed_len,
        actual_stamp,
        expected_stamp,
        max_read_bytes,
    )
}

/// Computes the given-file stamp without fabricating disk identity or timestamps.
fn given_stamp(file: &CorpusFile) -> Stamp {
    let size = u64::try_from(file.bytes.as_ref().len()).unwrap_or(u64::MAX);
    Stamp {
        origin: FileOrigin::Given,
        size: FileSize::from(size),
        executable: file.executable,
    }
}

/// Normalizes a UTF-8 relative path to canonical `/`-separated text without trailing slash.
fn normalize_lookup_path(raw: &Path) -> Option<FilePath> {
    let text = raw.to_str()?;
    let normalized = if MAIN_SEPARATOR == CANONICAL_SEPARATOR {
        text.to_owned()
    } else {
        text.replace(MAIN_SEPARATOR, CANONICAL_SEPARATOR_STR)
    };
    Some(FilePath::from(
        normalized.trim_end_matches(CANONICAL_SEPARATOR).to_owned(),
    ))
}

/// Maps an [`ObservedEntryState`] to its closed [`CorpusOutcome`] label.
const fn observed_outcome(state: ObservedEntryState) -> CorpusOutcome {
    match state {
        ObservedEntryState::File => CorpusOutcome::RegularFile,
        ObservedEntryState::Directory => CorpusOutcome::Directory,
        ObservedEntryState::Other => CorpusOutcome::Other,
        ObservedEntryState::Missing => CorpusOutcome::Missing,
        ObservedEntryState::Unknown => CorpusOutcome::Unknown,
    }
}

/// Converts every supplied file into an ordered `CorpusInput::Available` entry.
fn all_supplied_inputs(files: &[CorpusFile]) -> Vec<CorpusInput> {
    files
        .iter()
        .map(|file| {
            CorpusInput::Available(OwnedCorpusEntry::Stamped(StampedEntry {
                path: file.path.clone(),
                stamp: given_stamp(file),
            }))
        })
        .collect()
}

impl<I: Instruments, C: Borrow<UnknownObservations> + Send + Sync> CorpusOutboundPort
    for CorpusMemoryAdapter<I, C>
{
    fn inventory(&self, listing: CorpusListing) -> Result<CorpusInventory, CorpusError> {
        let start = self.instruments.enter(CorpusPoint::Inventory.into());
        let (inventory, count) = match listing {
            CorpusListing::Listed(paths) => {
                let overlay = all_supplied_inputs(&self.files);
                let total = u64::try_from(paths.as_ref().len().saturating_add(overlay.len()))
                    .unwrap_or(u64::MAX);
                (CorpusInventory::Listed { paths, overlay }, total)
            }
            CorpusListing::Walked => {
                let inputs = all_supplied_inputs(&self.files);
                let total = u64::try_from(inputs.len()).unwrap_or(u64::MAX);
                (CorpusInventory::Walked(inputs), total)
            }
        };
        self.instruments
            .outcome(CorpusPoint::Inventory.into(), CorpusOutcome::Ok.into());
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CorpusCount::EntriesOut.into(),
                value: CountAmount::from(count),
            }],
        );
        Ok(inventory)
    }

    fn read(&self, entry: CorpusEntry<'_>) -> Result<FileVersion, CorpusError> {
        let start = self.instruments.enter(CorpusPoint::Read.into());
        let (path, expected_stamp) = match entry {
            CorpusEntry::Listed(path) => (path, None),
            CorpusEntry::Stamped(stamped) => (&stamped.path, Some(&stamped.stamp)),
        };
        let result = match self.lookup(path) {
            Some(file) => {
                let observed_len = u64::try_from(file.bytes.as_ref().len()).unwrap_or(u64::MAX);
                let stamp = given_stamp(file);
                validate_memory_read(
                    path,
                    FileSize::from(observed_len),
                    &stamp,
                    expected_stamp,
                    FileSize::from(MAX_READ_FILE_BYTES),
                )
                .map(|()| FileVersion {
                    bytes: file.bytes.clone(),
                    stamp,
                })
            }
            None => Err(CorpusError::Missing {
                path: path.clone(),
                reason: ReadFailure::from(FILE_NOT_IN_CORPUS.to_owned()),
            }),
        };
        let outcome = match &result {
            Ok(_) => ReadOutcome::Read,
            Err(CorpusError::Missing { .. }) => ReadOutcome::Missing,
            Err(CorpusError::Unreadable { .. } | CorpusError::TooLarge { .. }) => {
                ReadOutcome::Unreadable
            }
            Err(CorpusError::Unstable { .. }) => ReadOutcome::Unstable,
        };
        self.instruments
            .outcome(CorpusPoint::Read.into(), outcome.into());
        self.instruments.leave(start, &[]);
        result
    }

    fn root(&self) -> RootState {
        let start = self.instruments.enter(CorpusPoint::Root.into());
        self.instruments
            .outcome(CorpusPoint::Root.into(), CorpusOutcome::Usable.into());
        self.instruments.leave(start, &[]);
        RootState::Usable
    }

    fn missing_contribution(&self, root: &OriginatingRoot, path: &FilePath) -> ReadFailure {
        let _: &OriginatingRoot = root;
        let start = self
            .instruments
            .enter(CorpusPoint::MissingContribution.into());
        let (failure, outcome) = if self.by_path.contains_key(path) {
            (
                ReadFailure::from(CANNOT_READ_FILE.to_owned()),
                CorpusOutcome::Opened,
            )
        } else {
            (
                ReadFailure::from(FILE_NOT_IN_CORPUS.to_owned()),
                CorpusOutcome::OpenError,
            )
        };
        self.instruments
            .outcome(CorpusPoint::MissingContribution.into(), outcome.into());
        self.instruments.leave(start, &[]);
        failure
    }

    fn stat(&self, path: &FilePath) -> Result<FileStat, CorpusError> {
        let start = self.instruments.enter(CorpusPoint::Stat.into());
        let file_stat = match self.lookup(path) {
            Some(file) => FileStat::Found(StampedEntry {
                path: file.path.clone(),
                stamp: given_stamp(file),
            }),
            None => FileStat::Missing,
        };
        let outcome = match &file_stat {
            FileStat::Found(_) => StatOutcome::Found,
            FileStat::Missing => StatOutcome::Missing,
            FileStat::NotAFile(_) => StatOutcome::NotAFile,
        };
        self.instruments
            .outcome(CorpusPoint::Stat.into(), outcome.into());
        self.instruments.leave(start, &[]);
        Ok(file_stat)
    }

    fn executable(&self, path: &FilePath) -> Result<FileExecutable, ReadFailure> {
        let start = self.instruments.enter(CorpusPoint::Executable.into());
        let result = match self.lookup(path) {
            Some(file) => Ok(file.executable),
            None => Err(ReadFailure::from(FILE_NOT_IN_CORPUS.to_owned())),
        };
        let outcome = match &result {
            Ok(_) => CorpusOutcome::Ok,
            Err(_) => CorpusOutcome::Error,
        };
        self.instruments
            .outcome(CorpusPoint::Executable.into(), outcome.into());
        self.instruments.leave(start, &[]);
        result
    }

    fn observe_entry(&self, path: &Path) -> ObservedEntryState {
        let start = self.instruments.enter(CorpusPoint::ObserveEntry.into());
        let state = match normalize_lookup_path(path) {
            Some(normalized) => self.resolve_observation(&normalized),
            None => ObservedEntryState::Unknown,
        };
        if state == ObservedEntryState::Unknown {
            let mut guard = self
                .unknown_observations
                .borrow()
                .state
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if !guard.paths.contains(path) {
                if guard.paths.len() < self.unknown_observations.borrow().limit.0 {
                    let _: bool = guard.paths.insert(path.to_path_buf());
                } else {
                    guard.status = ObservationStatus::Capped;
                }
            }
        }
        self.instruments.outcome(
            CorpusPoint::ObserveEntry.into(),
            observed_outcome(state).into(),
        );
        self.instruments.leave(start, &[]);
        state
    }

    fn observed(&self) -> Vec<FileObservation> {
        let start = self.instruments.enter(CorpusPoint::Observed.into());
        let observations: Vec<FileObservation> = {
            let guard = self
                .unknown_observations
                .borrow()
                .state
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let mut entries: Vec<FileObservation> = guard
                .paths
                .iter()
                .map(|path| FileObservation {
                    path: path.clone(),
                    state: ObservedEntryState::Unknown,
                })
                .collect();
            entries.sort_unstable_by(|left, right| left.path.cmp(&right.path));
            entries
        };
        let count = u64::try_from(observations.len()).unwrap_or(u64::MAX);
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CorpusCount::EntriesOut.into(),
                value: CountAmount::from(count),
            }],
        );
        observations
    }
}
