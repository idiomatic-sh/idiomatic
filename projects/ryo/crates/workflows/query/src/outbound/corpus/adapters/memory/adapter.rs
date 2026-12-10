//! In-memory `CorpusPort` adapter over caller-supplied files and `GivenProjectInventory`.

use super::constants::{CANONICAL_SEPARATOR, CANONICAL_SEPARATOR_STR, UNKNOWN_OBSERVATIONS};
use super::types::{PrefixRelation, UnknownObservations};
use crate::outbound::corpus::constants::{CANNOT_READ_FILE, FILE_NOT_IN_CORPUS};
use crate::outbound::corpus::errors::CorpusError;
use crate::outbound::corpus::interface::CorpusPort;
use crate::outbound::corpus::types::{
    CorpusCount, CorpusEntry, CorpusFile, CorpusInput, CorpusInventory, CorpusListing,
    CorpusOutcome, CorpusPoint, FileExecutable, FileOrigin, FileSize, FileStat, FileVersion,
    OriginatingRoot, OwnedCorpusEntry, ReadFailure, ReadOutcome, RootState, Stamp, StampedEntry,
    StatOutcome,
};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use ryo_language::{
    FilePath, GivenProjectInventory, ObservedEntryState, ProjectInventoryCompleteness,
};
use std::path::{MAIN_SEPARATOR, Path, PathBuf};
use std::sync::PoisonError;

/// In-memory corpus adapter serving caller-supplied files without any filesystem I/O.
#[derive(Debug)]
pub(crate) struct CorpusMemoryAdapter<I> {
    /// Supplied files in caller order (duplicates preserved).
    files: Vec<CorpusFile>,
    /// Supplied project inventory governing `observe_entry`.
    project_inventory: GivenProjectInventory,
    /// Bounded record of lookups answered `ObservedEntryState::Unknown`.
    unknown_observations: UnknownObservations,
    /// Measuring kit injected at construction.
    instruments: I,
}

impl<I> CorpusMemoryAdapter<I> {
    /// Builds an in-memory corpus adapter with zero filesystem calls.
    #[must_use = "use the constructed memory corpus adapter as a CorpusPort"]
    pub(crate) fn new(
        files: Vec<CorpusFile>,
        project_inventory: GivenProjectInventory,
        instruments: I,
    ) -> Self {
        Self {
            files,
            project_inventory,
            unknown_observations: UnknownObservations::default(),
            instruments,
        }
    }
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

/// Returns whether `candidate` lies strictly beneath `dir_prefix`.
fn is_directory_prefix(dir_prefix: &FilePath, candidate: &FilePath) -> PrefixRelation {
    let prefix = dir_prefix.as_ref();
    let raw_candidate = candidate.as_ref();
    let inside = if prefix.is_empty() {
        !raw_candidate.is_empty()
    } else {
        raw_candidate
            .strip_prefix(prefix)
            .is_some_and(|tail| tail.starts_with(CANONICAL_SEPARATOR))
    };
    if inside {
        PrefixRelation::Inside
    } else {
        PrefixRelation::Outside
    }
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

/// Evaluates `observe_entry` against supplied files and `GivenProjectInventory` without disk I/O.
fn resolve_memory_observation(
    files: &[CorpusFile],
    inventory: &GivenProjectInventory,
    normalized: &FilePath,
) -> ObservedEntryState {
    let mut file_dir_prefix = false;
    for file in files {
        if &file.path == normalized {
            return ObservedEntryState::File;
        }
        if is_directory_prefix(normalized, &file.path) == PrefixRelation::Inside {
            file_dir_prefix = true;
        }
    }
    if file_dir_prefix {
        return ObservedEntryState::Directory;
    }

    let mut inv_dir_prefix = false;
    for entry in &inventory.entries {
        if &entry.path == normalized {
            return entry.state;
        }
        if matches!(
            entry.state,
            ObservedEntryState::File | ObservedEntryState::Directory | ObservedEntryState::Other
        ) && is_directory_prefix(normalized, &entry.path) == PrefixRelation::Inside
        {
            inv_dir_prefix = true;
        }
    }
    if inv_dir_prefix {
        return ObservedEntryState::Directory;
    }

    match inventory.completeness {
        ProjectInventoryCompleteness::CompleteWithinDeclaredScope => ObservedEntryState::Missing,
        ProjectInventoryCompleteness::Partial => ObservedEntryState::Unknown,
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

impl<I: Instruments> CorpusPort for CorpusMemoryAdapter<I> {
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
        let path = match entry {
            CorpusEntry::Listed(path) => path,
            CorpusEntry::Stamped(stamped) => &stamped.path,
        };
        let result = match self.files.iter().find(|file| file.path == *path) {
            Some(file) => Ok(FileVersion {
                bytes: file.bytes.clone(),
                stamp: given_stamp(file),
            }),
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

    fn missing_contribution(&self, _root: &OriginatingRoot, path: &FilePath) -> ReadFailure {
        let start = self
            .instruments
            .enter(CorpusPoint::MissingContribution.into());
        let (failure, outcome) = if self.files.iter().any(|file| file.path == *path) {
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
        let file_stat = match self.files.iter().find(|file| file.path == *path) {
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
        let result = match self.files.iter().find(|file| file.path == *path) {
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
            Some(normalized) => {
                resolve_memory_observation(&self.files, &self.project_inventory, &normalized)
            }
            None => ObservedEntryState::Unknown,
        };
        if state == ObservedEntryState::Unknown {
            let mut guard = self
                .unknown_observations
                .paths
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if guard.len() < UNKNOWN_OBSERVATIONS {
                let _: bool = guard.insert(path.to_path_buf());
            }
        }
        self.instruments.outcome(
            CorpusPoint::ObserveEntry.into(),
            observed_outcome(state).into(),
        );
        self.instruments.leave(start, &[]);
        state
    }

    fn observed(&self, mut visit: impl FnMut(&Path, ObservedEntryState)) {
        let start = self.instruments.enter(CorpusPoint::Observed.into());
        let count = {
            let guard = self
                .unknown_observations
                .paths
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let mut keys: Vec<&PathBuf> = guard.iter().collect();
            keys.sort_unstable();
            let total = u64::try_from(keys.len()).unwrap_or(u64::MAX);
            for key in keys {
                visit(key.as_path(), ObservedEntryState::Unknown);
            }
            total
        };
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CorpusCount::EntriesOut.into(),
                value: CountAmount::from(count),
            }],
        );
    }
}
