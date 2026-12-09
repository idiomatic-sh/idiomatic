//! Disk-backed `CorpusPort` adapter using `ignore::WalkBuilder` and single-`fstat` reads.

use super::constants::{
    CANONICAL_SEPARATOR, CANONICAL_SEPARATOR_STR, EXACT_SKIP_PREFIX, GIT_DIRECTORY,
    OBSERVED_ENTRIES_CACHE,
};
use super::types::{DescentDecision, ObservedEntriesCache, ReadStability};
use crate::outbound::corpus::constants::{CANNOT_READ_FILE, ROOT_NOT_DIRECTORY};
use crate::outbound::corpus::errors::CorpusError;
use crate::outbound::corpus::interface::CorpusPort;
use crate::outbound::corpus::types::{
    CorpusCount, CorpusEntry, CorpusFile, CorpusInput, CorpusInventory, CorpusListing,
    CorpusOutcome, CorpusPoint, DeviceNumber, DiskMode, FileExecutable, FileIdentity, FileOrigin,
    FileSize, FileStat, FileVersion, InodeNumber, Nanoseconds, OriginatingRoot, OwnedCorpusEntry,
    OwnedFileBytes, ReadFailure, ReadOutcome, RootState, SkippedDirectories, Stamp, StampedEntry,
    StatOutcome,
};
use ignore::{WalkBuilder, WalkState};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use ryo_language::{FilePath, ObservedEntryState, RootPath};
use std::fs::{File, Metadata};
use std::io::{ErrorKind, Read as _};
use std::path::{MAIN_SEPARATOR, Path, PathBuf};
use std::sync::{PoisonError, mpsc};
use std::time::UNIX_EPOCH;

/// Disk-backed corpus adapter over one root, optional overlay files, and directory exclusions.
#[derive(Debug)]
pub(crate) struct CorpusIgnoreAdapter<I> {
    /// Repository root directory.
    root: RootPath,
    /// Overlay files served ahead of disk for reads, stats, and executable checks.
    beside: Vec<CorpusFile>,
    /// Directories skipped during walked discovery.
    skipped: SkippedDirectories,
    /// Bounded per-corpus memo of physical `observe_entry` disk probes.
    observed_cache: ObservedEntriesCache,
    /// Measuring kit injected at construction.
    instruments: I,
}

impl<I> CorpusIgnoreAdapter<I> {
    /// Builds a disk corpus adapter over `root`, `beside`, `skipped`, and `instruments`.
    #[must_use = "use the constructed disk corpus adapter as a CorpusPort"]
    pub(crate) fn new(
        root: RootPath,
        beside: Vec<CorpusFile>,
        skipped: SkippedDirectories,
        instruments: I,
    ) -> Self {
        Self {
            root,
            beside,
            skipped,
            observed_cache: ObservedEntriesCache::default(),
            instruments,
        }
    }
}

/// Converts a platform-native relative path into canonical `/`-separated `FilePath` form.
fn normalize_relative_path(relative: &Path) -> FilePath {
    let raw = relative.to_string_lossy();
    if MAIN_SEPARATOR == CANONICAL_SEPARATOR {
        FilePath::from(raw.into_owned())
    } else {
        FilePath::from(raw.replace(MAIN_SEPARATOR, CANONICAL_SEPARATOR_STR))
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

/// Extracts modification time in nanoseconds since the Unix epoch, or zero when unavailable.
fn modified_nanos(meta: &Metadata) -> Nanoseconds {
    let Ok(written) = meta.modified() else {
        return Nanoseconds::from(0_u64);
    };
    let Ok(since) = written.duration_since(UNIX_EPOCH) else {
        return Nanoseconds::from(0_u64);
    };
    Nanoseconds::from(u64::try_from(since.as_nanos()).unwrap_or(u64::MAX))
}

/// Extracts status-change time in nanoseconds since the Unix epoch on Unix hosts.
#[cfg(unix)]
fn changed_nanos(meta: &Metadata) -> Nanoseconds {
    use super::constants::NANOS_PER_SECOND;
    use std::os::unix::fs::MetadataExt as _;

    let seconds = u64::try_from(meta.ctime()).unwrap_or(0_u64);
    let nanos = u64::try_from(meta.ctime_nsec()).unwrap_or(0_u64);
    Nanoseconds::from(
        seconds
            .saturating_mul(NANOS_PER_SECOND)
            .saturating_add(nanos),
    )
}

/// Returns zero status-change time on non-Unix hosts.
#[cfg(not(unix))]
fn changed_nanos(_meta: &Metadata) -> Nanoseconds {
    Nanoseconds::from(0_u64)
}

/// Extracts device and inode identity on Unix hosts.
#[cfg(unix)]
fn file_identity(meta: &Metadata) -> FileIdentity {
    use std::os::unix::fs::MetadataExt as _;

    FileIdentity {
        device: DeviceNumber::from(meta.dev()),
        inode: InodeNumber::from(meta.ino()),
    }
}

/// Returns zero device and inode identity on non-Unix hosts.
#[cfg(not(unix))]
fn file_identity(_meta: &Metadata) -> FileIdentity {
    FileIdentity {
        device: DeviceNumber::from(0_u64),
        inode: InodeNumber::from(0_u64),
    }
}

/// Extracts POSIX mode bits on Unix hosts.
#[cfg(unix)]
fn disk_mode(meta: &Metadata) -> DiskMode {
    use crate::outbound::corpus::types::PermissionBits;
    use std::os::unix::fs::PermissionsExt as _;

    DiskMode::Posix(PermissionBits::from(meta.permissions().mode()))
}

/// Reports unsupported POSIX mode bits on non-Unix hosts.
#[cfg(not(unix))]
fn disk_mode(_meta: &Metadata) -> DiskMode {
    DiskMode::Unsupported
}

/// Extracts POSIX executable permission state on Unix hosts.
#[cfg(unix)]
fn executable_permission(meta: &Metadata) -> FileExecutable {
    use super::constants::POSIX_EXEC_MASK;
    use std::os::unix::fs::PermissionsExt as _;

    if meta.permissions().mode() & POSIX_EXEC_MASK != 0_u32 {
        FileExecutable::PosixExecutable
    } else {
        FileExecutable::PosixNotExecutable
    }
}

/// Reports unsupported executable permission on non-Unix hosts.
#[cfg(not(unix))]
fn executable_permission(_meta: &Metadata) -> FileExecutable {
    FileExecutable::Unsupported
}

/// Builds a disk [`Stamp`] from one filesystem [`Metadata`] snapshot.
fn disk_stamp(meta: &Metadata) -> Stamp {
    Stamp {
        origin: FileOrigin::Disk {
            identity: file_identity(meta),
            modified: modified_nanos(meta),
            changed: changed_nanos(meta),
            mode: disk_mode(meta),
        },
        size: FileSize::from(meta.len()),
        executable: executable_permission(meta),
    }
}

/// Returns whether `entry` is excluded by the `.git` rule or `skipped`.
fn should_descend(
    entry: &ignore::DirEntry,
    base: &Path,
    skipped: &SkippedDirectories,
) -> DescentDecision {
    let name = entry.file_name();
    if name == GIT_DIRECTORY {
        return DescentDecision::Skip;
    }
    if !entry.file_type().is_some_and(|kind| kind.is_dir()) {
        return DescentDecision::Descend;
    }
    let below = entry.path().strip_prefix(base);
    let excluded = skipped.0.iter().any(|skip| {
        let raw = skip.as_ref();
        match raw.strip_prefix(EXACT_SKIP_PREFIX) {
            Some(exact) => below
                .as_ref()
                .is_ok_and(|relative| *relative == Path::new(exact)),
            None => name == raw,
        }
    });
    if excluded {
        DescentDecision::Skip
    } else {
        DescentDecision::Descend
    }
}

/// Walks `root` in parallel, skipping `.git` and `skipped`, returning deterministically sorted entries.
fn walk_root(
    root: &RootPath,
    skipped: &SkippedDirectories,
) -> Result<Vec<StampedEntry>, CorpusError> {
    let root_path = Path::new(root.as_ref());
    match std::fs::metadata(root_path) {
        Ok(meta) if !meta.is_dir() => {
            return Err(CorpusError::Unreadable {
                path: FilePath::from(root.as_ref().to_owned()),
                reason: ReadFailure::from(ROOT_NOT_DIRECTORY.to_owned()),
            });
        }
        Ok(_) => {}
        Err(error) => {
            return Err(CorpusError::Unreadable {
                path: FilePath::from(root.as_ref().to_owned()),
                reason: ReadFailure::from(error.to_string()),
            });
        }
    }

    let skipped_owned = skipped.clone();
    let base = PathBuf::from(root.as_ref());
    let (sender, receiver) = mpsc::channel::<Result<StampedEntry, String>>();
    let mut builder = WalkBuilder::new(root_path);
    let _: &mut WalkBuilder = builder
        .hidden(false)
        .require_git(false)
        .git_global(false)
        .filter_entry(move |entry| {
            should_descend(entry, &base, &skipped_owned) == DescentDecision::Descend
        });

    builder.build_parallel().run(|| {
        let tx = sender.clone();
        let walk_root_path = PathBuf::from(root.as_ref());
        Box::new(move |result| {
            let outcome = match result {
                Err(error) => tx.send(Err(error.to_string())),
                Ok(entry) => {
                    if entry
                        .file_type()
                        .is_some_and(|kind| kind.is_dir() || kind.is_symlink())
                    {
                        return WalkState::Continue;
                    }
                    let Ok(meta) = entry.metadata() else {
                        return WalkState::Continue;
                    };
                    if !meta.is_file() {
                        return WalkState::Continue;
                    }
                    let Ok(relative) = entry.path().strip_prefix(&walk_root_path) else {
                        return WalkState::Continue;
                    };
                    let file_path = normalize_relative_path(relative);
                    let stamp = disk_stamp(&meta);
                    tx.send(Ok(StampedEntry {
                        path: file_path,
                        stamp,
                    }))
                }
            };
            if outcome.is_err() {
                WalkState::Quit
            } else {
                WalkState::Continue
            }
        })
    });
    drop(sender);

    let mut entries = receiver
        .into_iter()
        .collect::<Result<Vec<_>, String>>()
        .map_err(|reason| CorpusError::Unreadable {
            path: FilePath::from(root.as_ref().to_owned()),
            reason: ReadFailure::from(reason),
        })?;
    entries.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(entries)
}

/// Checks whether an `fstat` stamp and observed byte length agree with the entry being read.
pub(super) fn read_is_stable(
    observed_bytes: FileSize,
    after_stamp: &Stamp,
    expected_stamp: Option<&Stamp>,
) -> ReadStability {
    if observed_bytes != after_stamp.size {
        return ReadStability::Changed;
    }
    match expected_stamp {
        Some(expected) if expected != after_stamp => ReadStability::Changed,
        Some(_) | None => ReadStability::Stable,
    }
}

/// Builds overlay `CorpusInput` entries from `beside` in their established order.
fn overlay_inputs(beside: &[CorpusFile]) -> Vec<CorpusInput> {
    beside
        .iter()
        .map(|given| {
            CorpusInput::Available(OwnedCorpusEntry::Stamped(StampedEntry {
                path: given.path.clone(),
                stamp: given_stamp(given),
            }))
        })
        .collect()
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

/// Probes the physical disk for one native path relative to `root`.
fn probe_disk_entry(root: &RootPath, path: &Path) -> ObservedEntryState {
    if path.to_str().is_none() {
        return ObservedEntryState::Unknown;
    }
    let full = Path::new(root.as_ref()).join(path);
    match std::fs::metadata(&full) {
        Ok(meta) if meta.is_file() => ObservedEntryState::File,
        Ok(meta) if meta.is_dir() => ObservedEntryState::Directory,
        Ok(_) => ObservedEntryState::Other,
        Err(error) if error.kind() == ErrorKind::NotFound => ObservedEntryState::Missing,
        Err(_) => ObservedEntryState::Unknown,
    }
}

/// Reads and checks stability of one disk file using a single `fstat`.
fn read_disk_file(
    root: &RootPath,
    path: &FilePath,
    expected_stamp: Option<&Stamp>,
) -> Result<FileVersion, CorpusError> {
    let full = Path::new(root.as_ref()).join(path.as_ref());
    let file = File::open(&full).map_err(|error| {
        let reason = ReadFailure::from(error.to_string());
        if error.kind() == ErrorKind::NotFound {
            CorpusError::Missing {
                path: path.clone(),
                reason,
            }
        } else {
            CorpusError::Unreadable {
                path: path.clone(),
                reason,
            }
        }
    })?;
    let mut bytes = Vec::new();
    let _read_len: usize = std::io::Read::take(&file, u64::MAX)
        .read_to_end(&mut bytes)
        .map_err(|error| CorpusError::Unreadable {
            path: path.clone(),
            reason: ReadFailure::from(error.to_string()),
        })?;
    let meta = file.metadata().map_err(|error| CorpusError::Unreadable {
        path: path.clone(),
        reason: ReadFailure::from(error.to_string()),
    })?;
    let stamp = disk_stamp(&meta);
    let observed_len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if read_is_stable(FileSize::from(observed_len), &stamp, expected_stamp) != ReadStability::Stable
    {
        return Err(CorpusError::Unstable { path: path.clone() });
    }
    Ok(FileVersion {
        bytes: OwnedFileBytes::from(bytes),
        stamp,
    })
}

impl<I: Instruments> CorpusPort for CorpusIgnoreAdapter<I> {
    fn inventory(&self, listing: CorpusListing) -> Result<CorpusInventory, CorpusError> {
        let start = self.instruments.enter(CorpusPoint::Inventory.into());
        let result = match listing {
            CorpusListing::Listed(paths) => {
                let overlay = overlay_inputs(&self.beside);
                let total = u64::try_from(paths.as_ref().len().saturating_add(overlay.len()))
                    .unwrap_or(u64::MAX);
                Ok((CorpusInventory::Listed { paths, overlay }, total))
            }
            CorpusListing::Walked => {
                let walk_start = self.instruments.enter(CorpusPoint::InventoryWalk.into());
                let walked_res = walk_root(&self.root, &self.skipped);
                let walk_count = walked_res.as_ref().map_or(0_u64, |entries| {
                    u64::try_from(entries.len()).unwrap_or(u64::MAX)
                });
                self.instruments.leave(
                    walk_start,
                    &[MeasurementCount {
                        name: CorpusCount::EntriesOut.into(),
                        value: CountAmount::from(walk_count),
                    }],
                );
                walked_res.map(|mut entries| {
                    if !self.beside.is_empty() {
                        entries.retain(|entry| {
                            self.beside.iter().all(|given| given.path != entry.path)
                        });
                    }
                    let mut inputs: Vec<CorpusInput> = entries
                        .into_iter()
                        .map(|entry| CorpusInput::Available(OwnedCorpusEntry::Stamped(entry)))
                        .collect();
                    inputs.extend(overlay_inputs(&self.beside));
                    let total = u64::try_from(inputs.len()).unwrap_or(u64::MAX);
                    (CorpusInventory::Walked(inputs), total)
                })
            }
        };
        match result {
            Ok((inventory, count)) => {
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
            Err(error) => {
                self.instruments
                    .outcome(CorpusPoint::Inventory.into(), CorpusOutcome::Error.into());
                self.instruments.leave(
                    start,
                    &[MeasurementCount {
                        name: CorpusCount::EntriesOut.into(),
                        value: CountAmount::from(0_u64),
                    }],
                );
                Err(error)
            }
        }
    }

    fn read(&self, entry: CorpusEntry<'_>) -> Result<FileVersion, CorpusError> {
        let start = self.instruments.enter(CorpusPoint::Read.into());
        let (path, expected_stamp) = match entry {
            CorpusEntry::Listed(path) => (path, None),
            CorpusEntry::Stamped(stamped) => (&stamped.path, Some(&stamped.stamp)),
        };
        let result = if let Some(given) = self.beside.iter().find(|given| given.path == *path) {
            Ok(FileVersion {
                bytes: given.bytes.clone(),
                stamp: given_stamp(given),
            })
        } else {
            read_disk_file(&self.root, path, expected_stamp)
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
        let state = match std::fs::metadata(Path::new(self.root.as_ref())) {
            Ok(meta) if meta.is_dir() => RootState::Usable,
            Ok(_) => RootState::NotADirectory,
            Err(error) => RootState::Unavailable(ReadFailure::from(error.to_string())),
        };
        let outcome = match &state {
            RootState::Usable => CorpusOutcome::Usable,
            RootState::NotADirectory => CorpusOutcome::NotADirectory,
            RootState::Unavailable(_) => CorpusOutcome::Unavailable,
        };
        self.instruments
            .outcome(CorpusPoint::Root.into(), outcome.into());
        self.instruments.leave(start, &[]);
        state
    }

    fn missing_contribution(&self, root: &OriginatingRoot, path: &FilePath) -> ReadFailure {
        let start = self
            .instruments
            .enter(CorpusPoint::MissingContribution.into());
        let full = Path::new(root.0.as_ref()).join(path.as_ref());
        let (failure, outcome) = match File::open(&full) {
            Ok(_) => (
                ReadFailure::from(CANNOT_READ_FILE.to_owned()),
                CorpusOutcome::Opened,
            ),
            Err(error) => (
                ReadFailure::from(error.to_string()),
                CorpusOutcome::OpenError,
            ),
        };
        self.instruments
            .outcome(CorpusPoint::MissingContribution.into(), outcome.into());
        self.instruments.leave(start, &[]);
        failure
    }

    fn stat(&self, path: &FilePath) -> Result<FileStat, CorpusError> {
        let start = self.instruments.enter(CorpusPoint::Stat.into());
        let result = if let Some(given) = self.beside.iter().find(|given| given.path == *path) {
            Ok(FileStat::Found(StampedEntry {
                path: given.path.clone(),
                stamp: given_stamp(given),
            }))
        } else {
            let full = Path::new(self.root.as_ref()).join(path.as_ref());
            match std::fs::metadata(&full) {
                Ok(meta) if meta.is_file() => Ok(FileStat::Found(StampedEntry {
                    path: path.clone(),
                    stamp: disk_stamp(&meta),
                })),
                Ok(meta) => Ok(FileStat::NotAFile(FileSize::from(meta.len()))),
                Err(error) if error.kind() == ErrorKind::NotFound => Ok(FileStat::Missing),
                Err(error) => Err(CorpusError::Unreadable {
                    path: path.clone(),
                    reason: ReadFailure::from(error.to_string()),
                }),
            }
        };
        let outcome = match &result {
            Ok(FileStat::Found(_)) => StatOutcome::Found,
            Ok(FileStat::Missing) => StatOutcome::Missing,
            Ok(FileStat::NotAFile(_)) => StatOutcome::NotAFile,
            Err(_) => StatOutcome::Error,
        };
        self.instruments
            .outcome(CorpusPoint::Stat.into(), outcome.into());
        self.instruments.leave(start, &[]);
        result
    }

    fn executable(&self, path: &FilePath) -> Result<FileExecutable, ReadFailure> {
        let start = self.instruments.enter(CorpusPoint::Executable.into());
        let result = if let Some(given) = self.beside.iter().find(|given| given.path == *path) {
            Ok(given.executable)
        } else {
            let full = Path::new(self.root.as_ref()).join(path.as_ref());
            std::fs::metadata(&full)
                .map(|meta| executable_permission(&meta))
                .map_err(|error| ReadFailure::from(error.to_string()))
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
        let state = {
            let mut guard = self
                .observed_cache
                .entries
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if let Some(&cached) = guard.get(path) {
                cached
            } else {
                let probed = probe_disk_entry(&self.root, path);
                if guard.len() < OBSERVED_ENTRIES_CACHE {
                    let _: Option<ObservedEntryState> = guard.insert(path.to_path_buf(), probed);
                }
                probed
            }
        };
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
                .observed_cache
                .entries
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let mut keys: Vec<&PathBuf> = guard.keys().collect();
            keys.sort_unstable();
            let total = u64::try_from(keys.len()).unwrap_or(u64::MAX);
            for key in keys {
                if let Some(&state) = guard.get(key) {
                    visit(key.as_path(), state);
                }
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
