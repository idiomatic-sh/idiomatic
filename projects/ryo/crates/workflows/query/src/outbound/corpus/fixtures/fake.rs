//! In-memory fake implementation of `CorpusOutboundPort` for unit tests.

use super::super::constants::{CANNOT_READ_FILE, FILE_NOT_IN_CORPUS, MAX_READ_FILE_BYTES};
use super::super::errors::CorpusError;
use super::super::interface::CorpusOutboundPort;
use super::super::types::{
    CorpusEntry, CorpusFile, CorpusInput, CorpusInventory, CorpusListing, FileExecutable,
    FileObservation, FileOrigin, FileSize, FileStat, FileVersion, OriginatingRoot,
    OwnedCorpusEntry, OwnedFileBytes, ReadFailure, RootState, Stamp, StampedEntry,
};
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use ryo_language::author::types::{FilePath, ObservedEntryState};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// Local zero-cost `Instruments` implementation for unit tests.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct NoopInstruments;

impl Instruments for NoopInstruments {
    type Start = ();

    fn enter(&self, _point: PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Genuine in-memory fake of [`CorpusOutboundPort`] backed by deterministic maps and observation tracking.
#[derive(Debug)]
pub(crate) struct CorpusFake {
    /// Files keyed by repository-relative path in sorted order.
    files: BTreeMap<FilePath, CorpusFile>,
    /// Root state reported by `root()`.
    root_state: RootState,
    /// Recorded `observe_entry` observations in sorted native-path order.
    observations: Mutex<BTreeMap<PathBuf, ObservedEntryState>>,
}

impl CorpusFake {
    /// Builds a fake pre-seeded with the standard contract files (`a/one.rs`, `b/two.rs`).
    pub(crate) fn contract_fixture() -> Self {
        Self::from_files(vec![
            CorpusFile {
                executable: FileExecutable::PosixNotExecutable,
                path: FilePath::from(String::from("a/one.rs")),
                bytes: OwnedFileBytes::from(b"fn one() {}\n".as_slice()),
            },
            CorpusFile {
                executable: FileExecutable::PosixNotExecutable,
                path: FilePath::from(String::from("b/two.rs")),
                bytes: OwnedFileBytes::from(b"fn two() {}\n".as_slice()),
            },
        ])
    }

    /// Builds a fake over `files` with `RootState::Usable`.
    pub(crate) fn from_files(files: Vec<CorpusFile>) -> Self {
        let mut map = BTreeMap::new();
        for file in files {
            drop(map.insert(file.path.clone(), file));
        }
        Self {
            files: map,
            root_state: RootState::Usable,
            observations: Mutex::new(BTreeMap::new()),
        }
    }

    /// Overrides the reported [`RootState`] for failure-path testing.
    pub(crate) fn with_root_state(mut self, root_state: RootState) -> Self {
        self.root_state = root_state;
        self
    }

    /// Builds a given-origin stamp for one stored fake file.
    fn stamp_for(file: &CorpusFile) -> Stamp {
        let size = u64::try_from(file.bytes.as_ref().len()).unwrap_or(u64::MAX);
        Stamp {
            origin: FileOrigin::Given,
            size: FileSize::from(size),
            executable: file.executable,
        }
    }
}

impl CorpusOutboundPort for CorpusFake {
    fn inventory(&self, listing: CorpusListing) -> Result<CorpusInventory, CorpusError> {
        let overlay: Vec<CorpusInput> = self
            .files
            .values()
            .map(|file| {
                CorpusInput::Available(OwnedCorpusEntry::Stamped(StampedEntry {
                    path: file.path.clone(),
                    stamp: Self::stamp_for(file),
                }))
            })
            .collect();
        match listing {
            CorpusListing::Listed(paths) => Ok(CorpusInventory::Listed { paths, overlay }),
            CorpusListing::Walked => Ok(CorpusInventory::Walked(overlay)),
        }
    }

    fn read(&self, entry: CorpusEntry<'_>) -> Result<FileVersion, CorpusError> {
        let (path, expected_stamp) = match entry {
            CorpusEntry::Listed(path) => (path, None),
            CorpusEntry::Stamped(stamped) => (&stamped.path, Some(&stamped.stamp)),
        };
        match self.files.get(path) {
            Some(file) => {
                let observed_len = u64::try_from(file.bytes.as_ref().len()).unwrap_or(u64::MAX);
                if observed_len > MAX_READ_FILE_BYTES {
                    return Err(CorpusError::TooLarge {
                        path: path.clone(),
                        size: FileSize::from(observed_len),
                    });
                }
                let stamp = Self::stamp_for(file);
                if expected_stamp.is_some_and(|expected| *expected != stamp) {
                    return Err(CorpusError::Unstable { path: path.clone() });
                }
                Ok(FileVersion {
                    bytes: file.bytes.clone(),
                    stamp,
                })
            }
            None => Err(CorpusError::Missing {
                path: path.clone(),
                reason: ReadFailure::from(FILE_NOT_IN_CORPUS.to_owned()),
            }),
        }
    }

    fn root(&self) -> RootState {
        self.root_state.clone()
    }

    fn missing_contribution(&self, _root: &OriginatingRoot, path: &FilePath) -> ReadFailure {
        if self.files.contains_key(path) {
            ReadFailure::from(CANNOT_READ_FILE.to_owned())
        } else {
            ReadFailure::from(FILE_NOT_IN_CORPUS.to_owned())
        }
    }

    fn stat(&self, path: &FilePath) -> Result<FileStat, CorpusError> {
        match self.files.get(path) {
            Some(file) => Ok(FileStat::Found(StampedEntry {
                path: file.path.clone(),
                stamp: Self::stamp_for(file),
            })),
            None => Ok(FileStat::Missing),
        }
    }

    fn executable(&self, path: &FilePath) -> Result<FileExecutable, ReadFailure> {
        match self.files.get(path) {
            Some(file) => Ok(file.executable),
            None => Err(ReadFailure::from(FILE_NOT_IN_CORPUS.to_owned())),
        }
    }

    fn observe_entry(&self, path: &Path) -> ObservedEntryState {
        let state = match path.to_str() {
            Some(text) => {
                let normalized = text.trim_end_matches('/');
                if self
                    .files
                    .contains_key(&FilePath::from(normalized.to_owned()))
                {
                    ObservedEntryState::File
                } else if self.files.keys().any(|candidate| {
                    candidate
                        .as_ref()
                        .strip_prefix(normalized)
                        .is_some_and(|rest| rest.starts_with('/'))
                }) {
                    ObservedEntryState::Directory
                } else {
                    ObservedEntryState::Missing
                }
            }
            None => ObservedEntryState::Unknown,
        };
        let _: Option<ObservedEntryState> = self
            .observations
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(path.to_path_buf(), state);
        state
    }

    fn observed(&self) -> Vec<FileObservation> {
        let guard = self
            .observations
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        guard
            .iter()
            .map(|(path, &state)| FileObservation {
                path: path.clone(),
                state,
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
