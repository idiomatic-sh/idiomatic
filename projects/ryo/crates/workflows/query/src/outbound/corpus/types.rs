//! Plain data types and closed instrumentation vocabularies for the `corpus` outbound port.
use super::constants::{
    COUNT_ENTRIES_OUT, OUTCOME_DIRECTORY, OUTCOME_ERROR, OUTCOME_FILE, OUTCOME_FOUND,
    OUTCOME_MISSING, OUTCOME_NOT_A_DIRECTORY, OUTCOME_NOT_A_FILE, OUTCOME_OK, OUTCOME_OPEN_ERROR,
    OUTCOME_OPENED, OUTCOME_OTHER, OUTCOME_READ, OUTCOME_UNAVAILABLE, OUTCOME_UNKNOWN,
    OUTCOME_UNREADABLE, OUTCOME_UNSTABLE, OUTCOME_USABLE, POINT_CORPUS_EXECUTABLE,
    POINT_CORPUS_INVENTORY, POINT_CORPUS_INVENTORY_WALK, POINT_CORPUS_MISSING_CONTRIBUTION,
    POINT_CORPUS_OBSERVE_ENTRY, POINT_CORPUS_OBSERVED, POINT_CORPUS_READ, POINT_CORPUS_ROOT,
    POINT_CORPUS_STAT,
};
use core::fmt::{Display, Formatter, Result as FmtResult};
use instrumentation::{CountName, OutcomeName, PointName};
use ryo_engine::scan::types::InputReadFailure;
use ryo_language::author::types::{Bytes, FilePath, ObservedEntryState, RootPath};
use std::path::PathBuf;
use std::sync::Arc;

/// Diagnostic text describing why a source file, root, or metadata entry could not be read.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ReadFailure(pub String);

impl From<String> for ReadFailure {
    #[inline]
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<ReadFailure> for String {
    #[inline]
    fn from(value: ReadFailure) -> Self {
        value.0
    }
}

impl From<InputReadFailure> for ReadFailure {
    #[inline]
    fn from(value: InputReadFailure) -> Self {
        Self(String::from(value))
    }
}

impl From<ReadFailure> for InputReadFailure {
    #[inline]
    fn from(value: ReadFailure) -> Self {
        Self::from(value.0)
    }
}

impl AsRef<str> for ReadFailure {
    #[inline]
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

impl Display for ReadFailure {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_str())
    }
}

/// Byte size of a file or filesystem entry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileSize(pub u64);

impl From<u64> for FileSize {
    #[inline]
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl From<FileSize> for u64 {
    #[inline]
    fn from(value: FileSize) -> Self {
        value.0
    }
}

impl Display for FileSize {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "{}", self.0)
    }
}

/// Zero-based index into a corpus adapter's supplied file list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct EntryIndex(pub usize);

/// Maximum number of distinct path observations retained by a corpus adapter cache.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ObservationLimit(pub usize);

/// Whether observation recording stayed within its configured capacity bound.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum ObservationStatus {
    /// Every distinct observation was recorded without reaching the cap.
    #[default]
    Complete,
    /// At least one distinct observation arrived after reaching the cap.
    Capped,
}

/// Zero-based position of a file in a sorted corpus listing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ListedNumber(pub u32);

impl From<u32> for ListedNumber {
    #[inline]
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<ListedNumber> for u32 {
    #[inline]
    fn from(value: ListedNumber) -> Self {
        value.0
    }
}

impl Display for ListedNumber {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "{}", self.0)
    }
}

/// Timestamp represented as nanoseconds since the Unix epoch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Nanoseconds(pub u64);

impl From<u64> for Nanoseconds {
    #[inline]
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl From<Nanoseconds> for u64 {
    #[inline]
    fn from(value: Nanoseconds) -> Self {
        value.0
    }
}

/// Native filesystem device identifier.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DeviceNumber(pub u64);

impl From<u64> for DeviceNumber {
    #[inline]
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl From<DeviceNumber> for u64 {
    #[inline]
    fn from(value: DeviceNumber) -> Self {
        value.0
    }
}

/// Native filesystem inode identifier.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct InodeNumber(pub u64);

impl From<u64> for InodeNumber {
    #[inline]
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl From<InodeNumber> for u64 {
    #[inline]
    fn from(value: InodeNumber) -> Self {
        value.0
    }
}

/// Exact native POSIX permission mode bits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PermissionBits(pub u32);

impl From<u32> for PermissionBits {
    #[inline]
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<PermissionBits> for u32 {
    #[inline]
    fn from(value: PermissionBits) -> Self {
        value.0
    }
}

/// Native permission bits observed on disk for cache keys and version comparisons.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DiskMode {
    /// All POSIX mode bits from the disk metadata.
    Posix(PermissionBits),
    /// The host supplies no POSIX mode bits.
    Unsupported,
}

/// Whether a file is executable for the `filesystem.executable` relation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FileExecutable {
    /// A POSIX file with at least one execute bit set.
    PosixExecutable,
    /// A POSIX file with no execute bit set.
    PosixNotExecutable,
    /// The host did not report executable status.
    Unknown,
    /// The host platform has no POSIX execute bit.
    Unsupported,
}

/// Physical disk identity used to share file versions across equal authorities.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileIdentity {
    /// The device number.
    pub device: DeviceNumber,
    /// The inode number.
    pub inode: InodeNumber,
}

/// Where a file version originated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FileOrigin {
    /// Read from disk with native identity, timestamps, and mode.
    Disk {
        /// Device and inode identity.
        identity: FileIdentity,
        /// Last modification timestamp.
        modified: Nanoseconds,
        /// Last metadata status-change timestamp.
        changed: Nanoseconds,
        /// Full native mode bits from the same metadata read.
        mode: DiskMode,
    },
    /// Supplied in memory as text with no disk identity or timestamps.
    Given,
}

/// Observed version stamp of a file; never fabricated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Stamp {
    /// Whether the file came from disk or was given in memory.
    pub origin: FileOrigin,
    /// Observed size in bytes.
    pub size: FileSize,
    /// Observed executable permission state.
    pub executable: FileExecutable,
}

/// A repository-relative path paired with its observed stamp.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StampedEntry {
    /// Repository-relative path.
    pub path: FilePath,
    /// Stamp observed when the entry was discovered or statted.
    pub stamp: Stamp,
}

/// Private owned byte buffer stored behind `Arc` inside [`OwnedFileBytes`] so unique ownership
/// converts back into [`Bytes`] without copying and avoids `clippy::rc_buffer`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
struct FileBytesBuf(Vec<u8>);

/// Immutable shared source bytes whose `Clone` shares the underlying allocation without copying.
///
/// The backing allocation is intentionally private so callers cannot expose reference-counted
/// smart pointers directly:
///
/// ```compile_fail
/// use ryo_query::outbound::corpus::types::OwnedFileBytes;
/// let bytes = OwnedFileBytes::from(vec![1_u8, 2_u8]);
/// let _ = &bytes.0;
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct OwnedFileBytes(Arc<FileBytesBuf>);

impl From<Vec<u8>> for OwnedFileBytes {
    #[inline]
    fn from(value: Vec<u8>) -> Self {
        Self(Arc::new(FileBytesBuf(value)))
    }
}

impl From<&[u8]> for OwnedFileBytes {
    #[inline]
    fn from(value: &[u8]) -> Self {
        Self(Arc::new(FileBytesBuf(value.to_vec())))
    }
}

impl From<Bytes> for OwnedFileBytes {
    #[inline]
    fn from(value: Bytes) -> Self {
        Self(Arc::new(FileBytesBuf(Vec::from(value))))
    }
}

impl From<OwnedFileBytes> for Bytes {
    #[inline]
    fn from(value: OwnedFileBytes) -> Self {
        let vec = match Arc::try_unwrap(value.0) {
            Ok(buf) => buf.0,
            Err(shared) => shared.0.clone(),
        };
        Self::from(vec)
    }
}

impl AsRef<[u8]> for OwnedFileBytes {
    #[inline]
    fn as_ref(&self) -> &[u8] {
        self.0.0.as_slice()
    }
}

/// Immutable shared slice of repository-relative paths whose `Clone` is an O(1) handle copy.
///
/// The backing allocation is intentionally private so callers cannot depend on smart-pointer
/// storage directly:
///
/// ```compile_fail
/// use ryo_query::outbound::corpus::types::PathList;
/// let list = PathList::from(Vec::new());
/// let _ = &list.0;
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct PathList(Arc<[FilePath]>);

impl From<Vec<FilePath>> for PathList {
    #[inline]
    fn from(value: Vec<FilePath>) -> Self {
        Self(Arc::from(value))
    }
}

impl From<&[FilePath]> for PathList {
    #[inline]
    fn from(value: &[FilePath]) -> Self {
        Self(Arc::from(value))
    }
}

impl AsRef<[FilePath]> for PathList {
    #[inline]
    fn as_ref(&self) -> &[FilePath] {
        self.0.as_ref()
    }
}

/// One in-memory file supplied to a corpus factory.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CorpusFile {
    /// Executable permission reported by the caller.
    pub executable: FileExecutable,
    /// Repository-relative path.
    pub path: FilePath,
    /// Shared file bytes.
    pub bytes: OwnedFileBytes,
}

/// Directory exclusions supplied by the edge for walked inventories.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SkippedDirectories(pub Vec<FilePath>);

/// What files a request covers: caller-listed paths or a full walk of the root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CorpusListing {
    /// The caller named these paths; listing them makes no filesystem call.
    Listed(PathList),
    /// Walk the repository root.
    Walked,
}

/// Owned entry obtained from discovery or an overlay.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OwnedCorpusEntry {
    /// A path from a listed request with no stamp until read.
    Listed(FilePath),
    /// A path from a walk, overlay, or stat with its observed stamp.
    Stamped(StampedEntry),
}

/// Borrowed view of one corpus entry passed to `CorpusOutboundPort::read`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CorpusEntry<'a> {
    /// Borrows a listed pathname without allocating.
    Listed(&'a FilePath),
    /// Borrows a walked, overlay, or statted entry with its stamp.
    Stamped(&'a StampedEntry),
}

impl<'a> From<&'a OwnedCorpusEntry> for CorpusEntry<'a> {
    #[inline]
    fn from(value: &'a OwnedCorpusEntry) -> Self {
        match value {
            OwnedCorpusEntry::Listed(path) => Self::Listed(path),
            OwnedCorpusEntry::Stamped(entry) => Self::Stamped(entry),
        }
    }
}

/// One inventory entry: readable or refused with the host's reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CorpusInput {
    /// The entry is available to read.
    Available(OwnedCorpusEntry),
    /// The entry failed to read with the host's text.
    ReadFailed {
        /// The entry that failed.
        entry: OwnedCorpusEntry,
        /// Why, in the host's words.
        reason: ReadFailure,
    },
    /// The path could not be read at all.
    Unreadable {
        /// The refused path.
        path: FilePath,
        /// Why, in the host's words.
        reason: ReadFailure,
    },
}

/// The files of one request returned by `CorpusOutboundPort::inventory`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CorpusInventory {
    /// Retains the caller's shared path list and carries overlay replacements and additions.
    Listed {
        /// Shared input slice for zero pathname allocations on a bare listing.
        paths: PathList,
        /// Overlay replacements and additions in their established order.
        overlay: Vec<CorpusInput>,
    },
    /// Owns discovery results including typed failures in deterministic path order.
    Walked(Vec<CorpusInput>),
}

/// One read file version: its shared bytes and observed stamp.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileVersion {
    /// Shared bytes, never copied on clone.
    pub bytes: OwnedFileBytes,
    /// Observed stamp when read.
    pub stamp: Stamp,
}

/// Answer of `CorpusOutboundPort::stat`: a regular file, absent, or a non-file entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileStat {
    /// A regular file is present with its stamp.
    Found(StampedEntry),
    /// Nothing is present (`NotFound`): the only answer an absence check counts as absent.
    Missing,
    /// Something other than a regular file (directory, FIFO, device) is present with its metadata length.
    NotAFile(FileSize),
}

/// Answer of `CorpusOutboundPort::root`: whether a project may be read beneath the corpus root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RootState {
    /// The root is a usable directory (disk) or there is no disk to check (memory).
    Usable,
    /// The root path exists but is not a directory.
    NotADirectory,
    /// The host could not inspect the root path.
    Unavailable(ReadFailure),
}

/// Originating slot root passed to `CorpusOutboundPort::missing_contribution`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct OriginatingRoot(pub RootPath);

impl From<RootPath> for OriginatingRoot {
    #[inline]
    fn from(value: RootPath) -> Self {
        Self(value)
    }
}

impl From<OriginatingRoot> for RootPath {
    #[inline]
    fn from(value: OriginatingRoot) -> Self {
        value.0
    }
}

/// One recorded native-path entry observation emitted by `CorpusOutboundPort::observed`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileObservation {
    /// Original native path consulted.
    pub path: PathBuf,
    /// Observed entry state for that path.
    pub state: ObservedEntryState,
}

/// The authority used for physical project lookups in closed collection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RepositorySource {
    /// Follow the corpus authority for ordinary callers.
    FromCorpus,
    /// Consult only supplied project evidence.
    Given,
    /// Resolve physical reads against this native base directory.
    Disk(PathBuf),
}

/// Which paths determine the closed contribution slots.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClosedInventory {
    /// Follow the selected corpus's inventory.
    FromCorpus,
    /// Preserve this exact immutable listing, including an explicitly empty list.
    Listed(PathList),
}

/// Independent authority and inventory for closed readers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectAuthorityInputs {
    /// Base authority for project reads.
    pub repository: RepositorySource,
    /// Closed contribution slot inventory.
    pub inventory: ClosedInventory,
}

/// Closed vocabulary of `corpus` measuring points mapped to `instrumentation::PointName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum CorpusPoint {
    /// `corpus.inventory`.
    Inventory,
    /// `corpus.inventory.walk`.
    InventoryWalk,
    /// `corpus.read`.
    Read,
    /// `corpus.root`.
    Root,
    /// `corpus.stat`.
    Stat,
    /// `corpus.executable`.
    Executable,
    /// `corpus.observe_entry`.
    ObserveEntry,
    /// `corpus.observed`.
    Observed,
    /// `corpus.missing_contribution`.
    MissingContribution,
}

impl From<CorpusPoint> for PointName {
    fn from(value: CorpusPoint) -> Self {
        match value {
            CorpusPoint::Inventory => {
                const { instrumentation::point_literal(POINT_CORPUS_INVENTORY) }
            }
            CorpusPoint::InventoryWalk => {
                const { instrumentation::point_literal(POINT_CORPUS_INVENTORY_WALK) }
            }
            CorpusPoint::Read => const { instrumentation::point_literal(POINT_CORPUS_READ) },
            CorpusPoint::Root => const { instrumentation::point_literal(POINT_CORPUS_ROOT) },
            CorpusPoint::Stat => const { instrumentation::point_literal(POINT_CORPUS_STAT) },
            CorpusPoint::Executable => {
                const { instrumentation::point_literal(POINT_CORPUS_EXECUTABLE) }
            }
            CorpusPoint::ObserveEntry => {
                const { instrumentation::point_literal(POINT_CORPUS_OBSERVE_ENTRY) }
            }
            CorpusPoint::Observed => {
                const { instrumentation::point_literal(POINT_CORPUS_OBSERVED) }
            }
            CorpusPoint::MissingContribution => {
                const { instrumentation::point_literal(POINT_CORPUS_MISSING_CONTRIBUTION) }
            }
        }
    }
}

/// Closed vocabulary of `corpus` measurement count names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum CorpusCount {
    /// Entries returned by `inventory` or visited by `observed`.
    EntriesOut,
}

impl From<CorpusCount> for CountName {
    fn from(value: CorpusCount) -> Self {
        match value {
            CorpusCount::EntriesOut => const { instrumentation::count_literal(COUNT_ENTRIES_OUT) },
        }
    }
}

/// Outcome recorded for `CorpusOutboundPort::read`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReadOutcome {
    /// File bytes and stamp were read cleanly.
    Read,
    /// File was absent.
    Missing,
    /// File could not be read.
    Unreadable,
    /// File changed while being read.
    Unstable,
}

impl From<ReadOutcome> for OutcomeName {
    fn from(value: ReadOutcome) -> Self {
        match value {
            ReadOutcome::Read => const { instrumentation::outcome_literal(OUTCOME_READ) },
            ReadOutcome::Missing => const { instrumentation::outcome_literal(OUTCOME_MISSING) },
            ReadOutcome::Unreadable => {
                const { instrumentation::outcome_literal(OUTCOME_UNREADABLE) }
            }
            ReadOutcome::Unstable => const { instrumentation::outcome_literal(OUTCOME_UNSTABLE) },
        }
    }
}

/// Outcome recorded for `CorpusOutboundPort::stat`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StatOutcome {
    /// Regular file found.
    Found,
    /// Path absent (`NotFound`).
    Missing,
    /// Entry present but not a regular file.
    NotAFile,
    /// Host error while inspecting metadata.
    Error,
}

impl From<StatOutcome> for OutcomeName {
    fn from(value: StatOutcome) -> Self {
        match value {
            StatOutcome::Found => const { instrumentation::outcome_literal(OUTCOME_FOUND) },
            StatOutcome::Missing => const { instrumentation::outcome_literal(OUTCOME_MISSING) },
            StatOutcome::NotAFile => const { instrumentation::outcome_literal(OUTCOME_NOT_A_FILE) },
            StatOutcome::Error => const { instrumentation::outcome_literal(OUTCOME_ERROR) },
        }
    }
}

/// Closed vocabulary of `corpus` inventory, root, observation, and reopen outcomes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum CorpusOutcome {
    /// Inventory or executable check succeeded.
    Ok,
    /// Inventory or executable check failed.
    Error,
    /// Root is usable.
    Usable,
    /// Root is not a directory.
    NotADirectory,
    /// Root is unavailable.
    Unavailable,
    /// Observed a regular file.
    RegularFile,
    /// Observed a directory.
    Directory,
    /// Observed another filesystem kind.
    Other,
    /// Observed a missing entry.
    Missing,
    /// Observed an unknown entry.
    Unknown,
    /// Missing-contribution reopen unexpectedly succeeded.
    Opened,
    /// Missing-contribution reopen returned a host error.
    OpenError,
}

impl From<CorpusOutcome> for OutcomeName {
    fn from(value: CorpusOutcome) -> Self {
        match value {
            CorpusOutcome::Ok => const { instrumentation::outcome_literal(OUTCOME_OK) },
            CorpusOutcome::Error => const { instrumentation::outcome_literal(OUTCOME_ERROR) },
            CorpusOutcome::Usable => const { instrumentation::outcome_literal(OUTCOME_USABLE) },
            CorpusOutcome::NotADirectory => {
                const { instrumentation::outcome_literal(OUTCOME_NOT_A_DIRECTORY) }
            }
            CorpusOutcome::Unavailable => {
                const { instrumentation::outcome_literal(OUTCOME_UNAVAILABLE) }
            }
            CorpusOutcome::RegularFile => const { instrumentation::outcome_literal(OUTCOME_FILE) },
            CorpusOutcome::Directory => {
                const { instrumentation::outcome_literal(OUTCOME_DIRECTORY) }
            }
            CorpusOutcome::Other => const { instrumentation::outcome_literal(OUTCOME_OTHER) },
            CorpusOutcome::Missing => const { instrumentation::outcome_literal(OUTCOME_MISSING) },
            CorpusOutcome::Unknown => const { instrumentation::outcome_literal(OUTCOME_UNKNOWN) },
            CorpusOutcome::Opened => const { instrumentation::outcome_literal(OUTCOME_OPENED) },
            CorpusOutcome::OpenError => {
                const { instrumentation::outcome_literal(OUTCOME_OPEN_ERROR) }
            }
        }
    }
}
