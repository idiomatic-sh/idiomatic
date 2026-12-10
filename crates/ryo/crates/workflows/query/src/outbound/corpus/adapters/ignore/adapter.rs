//! Disk-backed `CorpusPort` adapter using `ignore::WalkBuilder` and single-`fstat` reads.

use super::constants::{
    CANONICAL_SEPARATOR, CANONICAL_SEPARATOR_STR, EXACT_SKIP_PREFIX, GIT_DIRECTORY,
    MAX_READ_FILE_BYTES, NON_UTF8_PATH_MESSAGE, NOT_REGULAR_FILE_MESSAGE, OBSERVED_ENTRIES_CACHE,
    PATH_ESCAPES_ROOT_MESSAGE,
};
use super::types::{
    DescentDecision, ObservedEntriesCache, ReadStability, UnreadableWalkEntry, WalkItem, WalkedRoot,
};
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
use std::path::{Component, MAIN_SEPARATOR, Path, PathBuf};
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

/// Converts a platform-native relative path into canonical `/`-separated `FilePath` form,
/// returning `None` when the path is not valid UTF-8 (never lossily mangling filenames).
fn normalize_relative_path(relative: &Path) -> Option<FilePath> {
    let raw = relative.to_str()?;
    if MAIN_SEPARATOR == CANONICAL_SEPARATOR {
        Some(FilePath::from(raw.to_owned()))
    } else {
        Some(FilePath::from(
            raw.replace(MAIN_SEPARATOR, CANONICAL_SEPARATOR_STR),
        ))
    }
}

/// Validates that `relative` stays strictly within `root` (rejecting root, drive prefix, and `..`
/// traversal components) and returns the joined filesystem path.
fn resolve_within_root(root: &Path, relative: &Path) -> Option<PathBuf> {
    for component in relative.components() {
        match component {
            Component::Normal(_) | Component::CurDir => {}
            Component::Prefix(_) | Component::RootDir | Component::ParentDir => return None,
        }
    }
    Some(root.join(relative))
}

/// Formats a relative path for diagnostic unreadable records when UTF-8 conversion failed.
fn diagnostic_path(path: &Path, root: &Path) -> FilePath {
    let rel = path.strip_prefix(root).unwrap_or(path);
    normalize_relative_path(rel).unwrap_or_else(|| FilePath::from(format!("{}", rel.display())))
}

/// Extracts per-entry unreadable records from an [`ignore::Error`], flattening soft `Partial`
/// ignore-file errors so one unreadable directory or malformed `.gitignore` never aborts the walk.
fn collect_walk_errors(
    error: &ignore::Error,
    root: &Path,
    inherited_path: Option<&Path>,
    out: &mut Vec<UnreadableWalkEntry>,
) {
    match error {
        ignore::Error::Partial(errors) => {
            for inner in errors {
                collect_walk_errors(inner, root, inherited_path, out);
            }
        }
        ignore::Error::WithPath { path, err } => {
            collect_walk_errors(err, root, Some(path.as_path()), out);
        }
        ignore::Error::WithDepth { err, .. } | ignore::Error::WithLineNumber { err, .. } => {
            collect_walk_errors(err, root, inherited_path, out);
        }
        ignore::Error::Loop { child, .. } => {
            out.push(UnreadableWalkEntry {
                path: diagnostic_path(child.as_path(), root),
                reason: ReadFailure::from(error.to_string()),
            });
        }
        ignore::Error::Io(_)
        | ignore::Error::Glob { .. }
        | ignore::Error::UnrecognizedFileType(_)
        | ignore::Error::InvalidDefinition => {
            let entry_path = inherited_path.map_or_else(
                || FilePath::from(root.to_str().unwrap_or_default().to_owned()),
                |path| diagnostic_path(path, root),
            );
            out.push(UnreadableWalkEntry {
                path: entry_path,
                reason: ReadFailure::from(error.to_string()),
            });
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

/// Sends every flattened per-entry error from `error` down `tx`.
fn send_walk_errors(error: &ignore::Error, root: &Path, tx: &mpsc::Sender<WalkItem>) -> WalkState {
    let mut collected = Vec::new();
    collect_walk_errors(error, root, None, &mut collected);
    for entry in collected {
        if tx.send(WalkItem::Unreadable(entry)).is_err() {
            return WalkState::Quit;
        }
    }
    WalkState::Continue
}

/// Walks `root` in parallel, skipping `.git`, `skipped`, and ancestor ignore files, returning
/// deterministically sorted readable entries and per-entry unreadable records.
fn walk_root(root: &RootPath, skipped: &SkippedDirectories) -> Result<WalkedRoot, CorpusError> {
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
                reason: ReadFailure::from(format!("{}: {error}", root.as_ref())),
            });
        }
    }

    let skipped_owned = skipped.clone();
    let base = PathBuf::from(root.as_ref());
    let (sender, receiver) = mpsc::channel::<WalkItem>();
    let mut builder = WalkBuilder::new(root_path);
    let _: &mut WalkBuilder = builder
        .hidden(false)
        .parents(false)
        .require_git(false)
        .git_global(false)
        .filter_entry(move |entry| {
            should_descend(entry, &base, &skipped_owned) == DescentDecision::Descend
        });

    builder.build_parallel().run(|| {
        let tx = sender.clone();
        let walk_root_path = PathBuf::from(root.as_ref());
        Box::new(move |result| {
            let entry = match result {
                Err(error) => return send_walk_errors(&error, &walk_root_path, &tx),
                Ok(entry) => entry,
            };
            if let Some(error) = entry.error()
                && send_walk_errors(error, &walk_root_path, &tx) == WalkState::Quit
            {
                return WalkState::Quit;
            }
            if entry
                .file_type()
                .is_some_and(|kind| kind.is_dir() || kind.is_symlink())
            {
                return WalkState::Continue;
            }
            let item = match entry.metadata() {
                Err(err) => WalkItem::Unreadable(UnreadableWalkEntry {
                    path: diagnostic_path(entry.path(), &walk_root_path),
                    reason: ReadFailure::from(err.to_string()),
                }),
                Ok(meta) if !meta.is_file() => return WalkState::Continue,
                Ok(meta) => {
                    let Ok(relative) = entry.path().strip_prefix(&walk_root_path) else {
                        return WalkState::Continue;
                    };
                    match normalize_relative_path(relative) {
                        Some(path) => WalkItem::Available(StampedEntry {
                            path,
                            stamp: disk_stamp(&meta),
                        }),
                        None => WalkItem::Unreadable(UnreadableWalkEntry {
                            path: diagnostic_path(entry.path(), &walk_root_path),
                            reason: ReadFailure::from(NON_UTF8_PATH_MESSAGE.to_owned()),
                        }),
                    }
                }
            };
            if tx.send(item).is_err() {
                WalkState::Quit
            } else {
                WalkState::Continue
            }
        })
    });
    drop(sender);

    let mut available = Vec::new();
    let mut unreadable = Vec::new();
    for item in receiver {
        match item {
            WalkItem::Available(entry) => available.push(entry),
            WalkItem::Unreadable(entry) => unreadable.push(entry),
        }
    }
    available.sort_by(|left, right| left.path.cmp(&right.path));
    unreadable.sort();
    unreadable.dedup();
    Ok(WalkedRoot {
        available,
        unreadable,
    })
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
    let Some(full) = path
        .to_str()
        .and_then(|_| resolve_within_root(Path::new(root.as_ref()), path))
    else {
        return ObservedEntryState::Unknown;
    };
    match std::fs::metadata(&full) {
        Ok(meta) if meta.is_file() => ObservedEntryState::File,
        Ok(meta) if meta.is_dir() => ObservedEntryState::Directory,
        Ok(_) => ObservedEntryState::Other,
        Err(error) if error.kind() == ErrorKind::NotFound => ObservedEntryState::Missing,
        Err(_) => ObservedEntryState::Unknown,
    }
}

/// Maps a filesystem `io::Error` on `path` into [`CorpusError::Missing`] or `Unreadable`.
fn io_path_error(path: &FilePath, error: &std::io::Error) -> CorpusError {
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
}

/// Constructs [`CorpusError::Unreadable`] for `path` with `reason`.
fn unreadable_error(path: &FilePath, reason: ReadFailure) -> CorpusError {
    CorpusError::Unreadable {
        path: path.clone(),
        reason,
    }
}

/// Validates path containment, checks metadata before opening (rejecting non-regular files such as
/// FIFOs and enforcing [`MAX_READ_FILE_BYTES`]), and verifies stability with a post-read `fstat`.
fn read_disk_file(
    root: &RootPath,
    path: &FilePath,
    expected_stamp: Option<&Stamp>,
) -> Result<FileVersion, CorpusError> {
    let Some(full) = resolve_within_root(Path::new(root.as_ref()), Path::new(path.as_ref())) else {
        return Err(unreadable_error(
            path,
            ReadFailure::from(PATH_ESCAPES_ROOT_MESSAGE.to_owned()),
        ));
    };
    let pre_meta = std::fs::metadata(&full).map_err(|error| io_path_error(path, &error))?;
    if !pre_meta.is_file() {
        return Err(unreadable_error(
            path,
            ReadFailure::from(NOT_REGULAR_FILE_MESSAGE.to_owned()),
        ));
    }
    if pre_meta.len() > MAX_READ_FILE_BYTES {
        return Err(CorpusError::TooLarge {
            path: path.clone(),
            size: FileSize::from(pre_meta.len()),
        });
    }
    let file = File::open(&full).map_err(|error| io_path_error(path, &error))?;
    let mut bytes = Vec::new();
    let cap = MAX_READ_FILE_BYTES.saturating_add(1_u64);
    let _read_len: usize = std::io::Read::take(&file, cap)
        .read_to_end(&mut bytes)
        .map_err(|error| unreadable_error(path, ReadFailure::from(error.to_string())))?;
    let observed_len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if observed_len > MAX_READ_FILE_BYTES {
        return Err(CorpusError::TooLarge {
            path: path.clone(),
            size: FileSize::from(observed_len),
        });
    }
    let meta = file
        .metadata()
        .map_err(|error| unreadable_error(path, ReadFailure::from(error.to_string())))?;
    if !meta.is_file() {
        return Err(unreadable_error(
            path,
            ReadFailure::from(NOT_REGULAR_FILE_MESSAGE.to_owned()),
        ));
    }
    let stamp = disk_stamp(&meta);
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
                let walk_count = walked_res.as_ref().map_or(0_u64, |walked| {
                    u64::try_from(
                        walked
                            .available
                            .len()
                            .saturating_add(walked.unreadable.len()),
                    )
                    .unwrap_or(u64::MAX)
                });
                self.instruments.leave(
                    walk_start,
                    &[MeasurementCount {
                        name: CorpusCount::EntriesOut.into(),
                        value: CountAmount::from(walk_count),
                    }],
                );
                walked_res.map(|mut walked| {
                    if !self.beside.is_empty() {
                        walked.available.retain(|entry| {
                            self.beside.iter().all(|given| given.path != entry.path)
                        });
                    }
                    let mut inputs = Vec::<CorpusInput>::from(walked);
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
        let (failure, outcome) =
            match resolve_within_root(Path::new(root.0.as_ref()), Path::new(path.as_ref())) {
                Some(full) => match File::open(&full) {
                    Ok(_) => (
                        ReadFailure::from(CANNOT_READ_FILE.to_owned()),
                        CorpusOutcome::Opened,
                    ),
                    Err(error) => (
                        ReadFailure::from(error.to_string()),
                        CorpusOutcome::OpenError,
                    ),
                },
                None => (
                    ReadFailure::from(PATH_ESCAPES_ROOT_MESSAGE.to_owned()),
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
        } else if let Some(full) =
            resolve_within_root(Path::new(self.root.as_ref()), Path::new(path.as_ref()))
        {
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
        } else {
            Err(CorpusError::Unreadable {
                path: path.clone(),
                reason: ReadFailure::from(PATH_ESCAPES_ROOT_MESSAGE.to_owned()),
            })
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
        } else if let Some(full) =
            resolve_within_root(Path::new(self.root.as_ref()), Path::new(path.as_ref()))
        {
            std::fs::metadata(&full)
                .map(|meta| executable_permission(&meta))
                .map_err(|error| ReadFailure::from(error.to_string()))
        } else {
            Err(ReadFailure::from(PATH_ESCAPES_ROOT_MESSAGE.to_owned()))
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
        let cached = {
            let guard = self
                .observed_cache
                .entries
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            guard.get(path).copied()
        };
        let state = if let Some(hit) = cached {
            hit
        } else {
            // Probe filesystem outside the lock so cross-file workers do not serialize on metadata I/O.
            let probed = probe_disk_entry(&self.root, path);
            let mut guard = self
                .observed_cache
                .entries
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if guard.len() < OBSERVED_ENTRIES_CACHE {
                let _: Option<ObservedEntryState> = guard.insert(path.to_path_buf(), probed);
            }
            probed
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
