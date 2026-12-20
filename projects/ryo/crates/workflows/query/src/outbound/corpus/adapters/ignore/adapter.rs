//! Disk-backed `CorpusOutboundPort` adapter using `ignore::WalkBuilder` and single-`fstat` reads.
use super::constants::{
    ANCESTOR_HASH_BUFFER_BYTES, BACKSLASH_CHAR, CANONICAL_SEPARATOR, CANONICAL_SEPARATOR_STR,
    COLON_CHAR, CURRENT_SEGMENT, EXACT_SKIP_PREFIX, FNV1A_OFFSET_BASIS, FNV1A_PRIME, GIT_DIRECTORY,
    NON_UTF8_PATH_MESSAGE, NOT_REGULAR_FILE_MESSAGE, NUL_CHAR, PARENT_SEGMENT,
    PATH_ESCAPES_ROOT_MESSAGE,
};
#[cfg(unix)]
use super::constants::{NANOS_PER_SECOND, POSIX_EXEC_MASK};
use super::types::{
    AncestorTarget, DescentDecision, IgnoreCorpusShared, ReadStability, UnreadableWalkEntry,
    WalkItem, WalkedRoot,
};
use crate::outbound::corpus::constants::{MAX_READ_FILE_BYTES, ROOT_NOT_DIRECTORY};
use crate::outbound::corpus::errors::CorpusError;
use crate::outbound::corpus::interface::CorpusOutboundPort;
#[cfg(unix)]
use crate::outbound::corpus::types::PermissionBits;
use crate::outbound::corpus::types::{
    ConsultedAncestor, CorpusCount, CorpusEntry, CorpusFile, CorpusInput, CorpusInventory,
    CorpusListing, CorpusOutcome, CorpusPoint, DeviceNumber, DiskMode, EntryIndex, FileExecutable,
    FileIdentity, FileOrigin, FileSize, FileStat, FileVersion, InodeNumber, Nanoseconds,
    OwnedCorpusEntry, OwnedFileBytes, ReadFailure, ReadOutcome, RequestRoot, RootState,
    SkippedDirectories, Stamp, StampedEntry, StatOutcome,
};
use ignore::{DirEntry, Error, WalkBuilder, WalkState};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::author::types::{DependencyFingerprint, FilePath, ObservedEntryState, RootPath};
use std::fs::{File, Metadata};
use std::io::{Error as IoError, ErrorKind, Read};
#[cfg(unix)]
use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
use std::path::{Component, MAIN_SEPARATOR, Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use std::time::UNIX_EPOCH;

/// Disk-backed corpus adapter over one root, optional overlay files, and directory exclusions.
#[derive(Debug)]
pub(super) struct CorpusIgnoreAdapter<I> {
    /// Repository root directory.
    root: RootPath,
    /// Shared immutable overlays and skipped directories reused across dynamic roots.
    shared: Arc<IgnoreCorpusShared>,
    /// Measuring kit injected at construction.
    instruments: I,
}

impl<I> CorpusIgnoreAdapter<I> {
    /// Builds a disk corpus adapter over `root`, `beside`, `skipped`, and `instruments`.
    #[must_use = "use the constructed disk corpus adapter as a CorpusOutboundPort"]
    pub(super) fn new(
        root: RootPath,
        beside: Vec<CorpusFile>,
        skipped: SkippedDirectories,
        instruments: I,
    ) -> Self {
        let mut beside_by_path = FxHashMap::with_capacity_and_hasher(beside.len(), FxBuildHasher);
        for (idx, file) in beside.iter().enumerate() {
            let _: Option<EntryIndex> = beside_by_path.insert(file.path.clone(), EntryIndex(idx));
        }
        Self {
            root,
            shared: Arc::new(IgnoreCorpusShared {
                beside,
                beside_by_path,
                skipped,
            }),
            instruments,
        }
    }

    /// Looks up the active overlay file matching `path` in O(1) time.
    fn lookup_beside(&self, path: &FilePath) -> Option<&CorpusFile> {
        let &EntryIndex(idx) = self.shared.beside_by_path.get(path)?;
        self.shared.beside.get(idx)
    }
}

/// Builds a single `EntriesOut` instrumentation measurement count.
fn entries_out(value: CountAmount) -> [MeasurementCount; 1] {
    [MeasurementCount {
        name: CorpusCount::EntriesOut.into(),
        value,
    }]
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
    let rel = match path.strip_prefix(root) {
        Ok(relative) => relative,
        Err(_) => path,
    };
    normalize_relative_path(rel).unwrap_or_else(|| FilePath::from(format!("{}", rel.display())))
}

/// Extracts per-entry unreadable records from an [`ignore::Error`], flattening soft `Partial`
/// ignore-file errors so one unreadable directory or malformed `.gitignore` never aborts the walk.
fn collect_walk_errors(
    error: &Error,
    root: &Path,
    inherited_path: Option<&Path>,
    out: &mut Vec<UnreadableWalkEntry>,
) {
    match error {
        Error::Partial(errors) => {
            for inner in errors {
                collect_walk_errors(inner, root, inherited_path, out);
            }
        }
        Error::WithPath { path, err } => {
            collect_walk_errors(err, root, Some(path.as_path()), out);
        }
        Error::WithDepth { err, .. } | Error::WithLineNumber { err, .. } => {
            collect_walk_errors(err, root, inherited_path, out);
        }
        Error::Loop { child, .. } => {
            out.push(UnreadableWalkEntry {
                path: diagnostic_path(child.as_path(), root),
                reason: ReadFailure::from(error.to_string()),
            });
        }
        Error::Io(_)
        | Error::Glob { .. }
        | Error::UnrecognizedFileType(_)
        | Error::InvalidDefinition => {
            let entry_path = inherited_path.map_or_else(
                || FilePath::from(root.to_str().map_or_else(String::new, str::to_owned)),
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
    Nanoseconds::from(
        since
            .as_secs()
            .saturating_mul(NANOS_PER_SECOND)
            .saturating_add(u64::from(since.subsec_nanos())),
    )
}

/// Extracts POSIX executable permission state on Unix hosts.
#[cfg(unix)]
fn executable_permission(meta: &Metadata) -> FileExecutable {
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

/// Builds a disk [`Stamp`] from one filesystem [`Metadata`] snapshot on Unix hosts.
#[cfg(unix)]
fn disk_stamp(meta: &Metadata) -> Stamp {
    let ctime_sec = meta.ctime().max(0).cast_unsigned();
    let ctime_ns = meta.ctime_nsec().max(0).cast_unsigned();
    let changed = Nanoseconds::from(
        ctime_sec
            .saturating_mul(NANOS_PER_SECOND)
            .saturating_add(ctime_ns),
    );
    Stamp {
        origin: FileOrigin::Disk {
            identity: FileIdentity {
                device: DeviceNumber::from(meta.dev()),
                inode: InodeNumber::from(meta.ino()),
            },
            modified: modified_nanos(meta),
            changed,
            mode: DiskMode::Posix(PermissionBits::from(meta.permissions().mode())),
        },
        size: FileSize::from(meta.len()),
        executable: executable_permission(meta),
    }
}

/// Builds a disk [`Stamp`] from one filesystem [`Metadata`] snapshot on non-Unix hosts.
#[cfg(not(unix))]
fn disk_stamp(meta: &Metadata) -> Stamp {
    Stamp {
        origin: FileOrigin::Disk {
            identity: FileIdentity {
                device: DeviceNumber::from(0_u64),
                inode: InodeNumber::from(0_u64),
            },
            modified: modified_nanos(meta),
            changed: Nanoseconds::from(0_u64),
            mode: DiskMode::Unsupported,
        },
        size: FileSize::from(meta.len()),
        executable: executable_permission(meta),
    }
}

/// Returns whether `entry` is excluded by the `.git` rule or `skipped`.
fn should_descend(entry: &DirEntry, base: &Path, skipped: &SkippedDirectories) -> DescentDecision {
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
fn send_walk_errors(error: &Error, root: &Path, tx: &Sender<WalkItem>) -> WalkState {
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
fn read_is_stable(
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

/// Test-only access to the pure stability comparison.
#[cfg(test)]
pub(super) fn read_is_stable_for_test(
    observed_bytes: FileSize,
    after_stamp: &Stamp,
    expected_stamp: Option<&Stamp>,
) -> ReadStability {
    read_is_stable(observed_bytes, after_stamp, expected_stamp)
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

/// Resolves a pure leading-parent ancestor path (`../...`) relative to canonical `root`.
fn resolve_ancestor_target(root: &Path, path: &FilePath) -> Option<AncestorTarget> {
    let segs: Vec<_> = path.as_ref().split(CANONICAL_SEPARATOR).collect();
    let parents = segs
        .iter()
        .take_while(|seg| **seg == PARENT_SEGMENT)
        .count();
    let tail = segs.get(parents..)?;
    if parents == 0_usize
        || tail.is_empty()
        || tail.iter().any(|seg| {
            seg.is_empty()
                || *seg == PARENT_SEGMENT
                || *seg == CURRENT_SEGMENT
                || seg.contains([BACKSLASH_CHAR, COLON_CHAR, NUL_CHAR])
        })
    {
        return None;
    }
    let Ok(canonical) = std::fs::canonicalize(root) else {
        return None;
    };
    let mut base = canonical.as_path();
    for _ in 0_usize..parents {
        base = base.parent()?;
    }
    let (file_name, dir_parts) = tail.split_last()?;
    let mut cur = base.to_path_buf();
    let mut dirs = Vec::with_capacity(dir_parts.len());
    for seg in dir_parts {
        cur.push(seg);
        dirs.push(cur.clone());
    }
    cur.push(file_name);
    Some(AncestorTarget { dirs, file: cur })
}

/// Validates one ancestor dependency on disk, rejecting symlinks and non-regular files and
/// verifying `fstat` stability across the bounded streaming FNV-1a read.
fn probe_ancestor_consulted(root: &RootPath, path: &FilePath) -> ConsultedAncestor {
    let Some(target) = resolve_ancestor_target(Path::new(root.as_ref()), path) else {
        return ConsultedAncestor::Unverifiable;
    };
    for dir in &target.dirs {
        match std::fs::symlink_metadata(dir) {
            Ok(meta) if !meta.file_type().is_symlink() && meta.file_type().is_dir() => {}
            Err(err) if err.kind() == ErrorKind::NotFound => return ConsultedAncestor::Missing,
            Ok(_) | Err(_) => return ConsultedAncestor::Unverifiable,
        }
    }
    let lstat_stamp = match std::fs::symlink_metadata(&target.file) {
        Ok(meta)
            if !meta.file_type().is_symlink()
                && meta.is_file()
                && meta.len() <= MAX_READ_FILE_BYTES =>
        {
            disk_stamp(&meta)
        }
        Err(err) if err.kind() == ErrorKind::NotFound => return ConsultedAncestor::Missing,
        Ok(_) | Err(_) => return ConsultedAncestor::Unverifiable,
    };
    let Ok(mut file) = File::open(&target.file) else {
        return ConsultedAncestor::Unverifiable;
    };
    let (mut hash, mut total) = (FNV1A_OFFSET_BASIS, 0_u64);
    let mut buf = [0_u8; ANCESTOR_HASH_BUFFER_BYTES];
    loop {
        let count = match file.read(&mut buf) {
            Ok(0_usize) => break,
            Ok(count) => count,
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            Err(_err) => return ConsultedAncestor::Unverifiable,
        };
        let Some(chunk) = buf.get(..count) else {
            return ConsultedAncestor::Unverifiable;
        };
        total = total.saturating_add(u64::try_from(count).unwrap_or(u64::MAX));
        if total > MAX_READ_FILE_BYTES {
            return ConsultedAncestor::Unverifiable;
        }
        for &byte in chunk {
            hash = (hash ^ u128::from(byte)).wrapping_mul(FNV1A_PRIME);
        }
    }
    let Ok(after) = file.metadata() else {
        return ConsultedAncestor::Unverifiable;
    };
    if !after.is_file()
        || read_is_stable(
            FileSize::from(total),
            &disk_stamp(&after),
            Some(&lstat_stamp),
        ) != ReadStability::Stable
    {
        return ConsultedAncestor::Unverifiable;
    }
    ConsultedAncestor::Present(DependencyFingerprint::from(hash))
}

/// Maps a filesystem `io::Error` on `path` into [`CorpusError::Missing`] or `Unreadable`.
fn io_path_error(path: &FilePath, error: &IoError) -> CorpusError {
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

/// Enforces the [`MAX_READ_FILE_BYTES`] refusal ceiling without allocating or panicking.
fn check_read_size_ceiling(path: &FilePath, size: FileSize) -> Result<(), CorpusError> {
    if size.0 > MAX_READ_FILE_BYTES {
        return Err(CorpusError::TooLarge {
            path: path.clone(),
            size,
        });
    }
    Ok(())
}

/// Test-only access to the pure read-size ceiling check.
#[cfg(test)]
pub(super) fn check_read_size_ceiling_for_test(
    path: &FilePath,
    size: FileSize,
) -> Result<(), CorpusError> {
    check_read_size_ceiling(path, size)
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
    check_read_size_ceiling(path, FileSize::from(pre_meta.len()))?;
    let file = File::open(&full).map_err(|error| io_path_error(path, &error))?;
    let mut bytes = Vec::new();
    let cap = MAX_READ_FILE_BYTES.saturating_add(1_u64);
    let _read_len: usize = Read::take(&file, cap)
        .read_to_end(&mut bytes)
        .map_err(|error| unreadable_error(path, ReadFailure::from(error.to_string())))?;
    let observed_len = FileSize::from(u64::try_from(bytes.len()).unwrap_or(u64::MAX));
    check_read_size_ceiling(path, observed_len)?;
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
    if read_is_stable(observed_len, &stamp, expected_stamp) != ReadStability::Stable {
        return Err(CorpusError::Unstable { path: path.clone() });
    }
    Ok(FileVersion {
        bytes: OwnedFileBytes::from(bytes),
        stamp,
    })
}

impl<I: Instruments> CorpusOutboundPort for CorpusIgnoreAdapter<I> {
    fn inventory(&self, listing: CorpusListing) -> Result<CorpusInventory, CorpusError> {
        let start = self.instruments.enter(CorpusPoint::Inventory.into());
        let result = match listing {
            CorpusListing::Listed(paths) => {
                let overlay = overlay_inputs(&self.shared.beside);
                let total = u64::try_from(paths.as_ref().len().saturating_add(overlay.len()))
                    .unwrap_or(u64::MAX);
                Ok((CorpusInventory::Listed { paths, overlay }, total))
            }
            CorpusListing::Walked => {
                let walk_start = self.instruments.enter(CorpusPoint::InventoryWalk.into());
                let walked_res = walk_root(&self.root, &self.shared.skipped);
                let walk_count = walked_res.as_ref().map_or(0_u64, |walked| {
                    let count = walked
                        .available
                        .len()
                        .saturating_add(walked.unreadable.len());
                    u64::try_from(count).unwrap_or(u64::MAX)
                });
                self.instruments
                    .leave(walk_start, &entries_out(CountAmount::from(walk_count)));
                walked_res.map(|mut walked| {
                    if !self.shared.beside_by_path.is_empty() {
                        walked
                            .available
                            .retain(|entry| !self.shared.beside_by_path.contains_key(&entry.path));
                    }
                    let mut inputs = Vec::<CorpusInput>::from(walked);
                    inputs.extend(overlay_inputs(&self.shared.beside));
                    let total = u64::try_from(inputs.len()).unwrap_or(u64::MAX);
                    (CorpusInventory::Walked(inputs), total)
                })
            }
        };
        let (outcome, count, out) = match result {
            Ok((inventory, total)) => (CorpusOutcome::Ok, total, Ok(inventory)),
            Err(error) => (CorpusOutcome::Error, 0_u64, Err(error)),
        };
        self.instruments
            .outcome(CorpusPoint::Inventory.into(), outcome.into());
        self.instruments
            .leave(start, &entries_out(CountAmount::from(count)));
        out
    }

    fn read(&self, entry: CorpusEntry<'_>) -> Result<FileVersion, CorpusError> {
        let start = self.instruments.enter(CorpusPoint::Read.into());
        let (path, expected_stamp) = match entry {
            #[cfg(test)]
            CorpusEntry::Listed(path) => (path, None),
            CorpusEntry::Stamped(stamped) => (&stamped.path, Some(&stamped.stamp)),
        };
        let result = if let Some(given) = self.lookup_beside(path) {
            let observed_len =
                FileSize::from(u64::try_from(given.bytes.as_ref().len()).unwrap_or(u64::MAX));
            let stamp = given_stamp(given);
            check_read_size_ceiling(path, observed_len).and_then(|()| {
                if read_is_stable(observed_len, &stamp, expected_stamp) == ReadStability::Stable {
                    Ok(FileVersion {
                        bytes: given.bytes.clone(),
                        stamp,
                    })
                } else {
                    Err(CorpusError::Unstable { path: path.clone() })
                }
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

    fn stat(&self, path: &FilePath) -> Result<FileStat, CorpusError> {
        let start = self.instruments.enter(CorpusPoint::Stat.into());
        let result = if let Some(given) = self.lookup_beside(path) {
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
                Err(error) => Err(unreadable_error(path, ReadFailure::from(error.to_string()))),
            }
        } else {
            Err(unreadable_error(
                path,
                ReadFailure::from(PATH_ESCAPES_ROOT_MESSAGE.to_owned()),
            ))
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

    fn observe_entry(&self, path: &Path) -> ObservedEntryState {
        let start = self.instruments.enter(CorpusPoint::ObserveEntry.into());
        // Always probe live filesystem metadata so newly created or modified project markers
        // invalidate warm cache hits on the same adapter owner; callers deduplicate per execution.
        let probed = probe_disk_entry(&self.root, path);
        self.instruments.outcome(
            CorpusPoint::ObserveEntry.into(),
            observed_outcome(probed).into(),
        );
        self.instruments.leave(start, &[]);
        probed
    }

    fn consulted_ancestor(&self, path: &FilePath) -> ConsultedAncestor {
        probe_ancestor_consulted(&self.root, path)
    }

    fn for_root(&self, root: RequestRoot) -> Self {
        Self {
            root: root.0,
            shared: Arc::clone(&self.shared),
            instruments: self.instruments.clone(),
        }
    }
}
