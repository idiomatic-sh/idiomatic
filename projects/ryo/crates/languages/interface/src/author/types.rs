//! Shared value types owned by the language interface (`ByteSlice`, `Bytes`, `FilePath`,
//! `SourcePath`, `ManifestName`, `ObservedEntries`, `FixedNames`, `CheckedNames`, etc.).

use ryo_table::table::types::NameText;
use std::borrow::Cow;
use std::slice::Iter;
use std::sync::Arc;

/// Original bytes borrowed for the duration of a parser visit.
type SourceBytes<'a> = &'a [u8];
/// Contiguous UTF-8 within the original source.
type SourceText<'a> = &'a str;
/// Absolute byte index in a parser input.
type SourceIndex = usize;

/// A borrowed slice of source or note bytes.
#[derive(Clone, Copy, Debug, Eq)]
pub struct ByteSlice<'a>(pub(super) SourceBytes<'a>, pub(super) ValidationState<'a>);

impl ByteSlice<'_> {
    /// Empty borrowed byte slice.
    pub const EMPTY: Self = Self(&[], ValidationState::Raw);
}

/// Nonempty valid text following one or more malformed UTF-8 sequences.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceRun<'a> {
    /// Offset of the first valid byte.
    pub start: SourceIndex,
    /// Borrowed UTF-8 run.
    pub text: SourceText<'a>,
}

/// Single validation of a parser input, preserving malformed bytes and the original BOM.
#[derive(Debug, PartialEq, Eq)]
pub struct ValidatedSource<'a> {
    /// Original input including invalid suffixes.
    pub(super) bytes: SourceBytes<'a>,
    /// Longest valid prefix, normally the entire file.
    pub(super) prefix: SourceText<'a>,
    /// Valid runs after the prefix, indexed by original byte offset.
    pub(super) recovery: SourceRuns<'a>,
    /// Widths in diagnostic order. All omitted trailing widths are one byte.
    pub(super) widths: Cow<'a, [InvalidWidth]>,
}

/// Validation owns recovery ranges until the end of the visit.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum SourceRuns<'a> {
    /// First validation of a file.
    Owned(Vec<SourceRun<'a>>),
    /// A subsequent reader borrowing the same ranges.
    Borrowed(&'a [SourceRun<'a>]),
}

/// A malformed UTF-8 sequence occupies at most three bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct InvalidWidth(pub(super) u8);

/// One original byte range per UTF-8 diagnostic, including adjacent errors.
#[derive(Debug)]
pub struct InvalidSequences<'a> {
    /// Next byte to inspect.
    pub(super) at: SourceIndex,
    /// End of input, including any invalid suffix.
    pub(super) end: SourceIndex,
    /// Remaining valid text to skip.
    pub(super) runs: &'a [SourceRun<'a>],
    /// Remaining explicit diagnostic widths.
    pub(super) widths: Iter<'a, InvalidWidth>,
}

impl<'a> From<ByteSlice<'a>> for &'a [u8] {
    #[inline]
    fn from(slice: ByteSlice<'a>) -> Self {
        slice.0
    }
}

/// Owned byte buffer for per-file notes or derived symbol text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bytes(pub(super) Vec<u8>);

impl Bytes {
    /// Create an empty owned byte buffer.
    #[must_use]
    pub const fn empty() -> Self {
        Self(Vec::new())
    }
}

impl From<Vec<u8>> for Bytes {
    fn from(value: Vec<u8>) -> Self {
        Self(value)
    }
}
impl From<Bytes> for Vec<u8> {
    fn from(value: Bytes) -> Self {
        value.0
    }
}

/// A 32-bit note word attached to a symbol in a file's `Symbols`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NameNote(pub(super) u32);

impl From<u32> for NameNote {
    fn from(value: u32) -> Self {
        Self(value)
    }
}
impl From<NameNote> for u32 {
    fn from(value: NameNote) -> Self {
        value.0
    }
}

/// A repository-relative file path borrowed from the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SourcePath<'a>(&'a str);

impl AsRef<str> for SourcePath<'_> {
    #[inline]
    fn as_ref(&self) -> &str {
        self.0
    }
}

impl<'a> From<&'a str> for SourcePath<'a> {
    #[inline]
    fn from(path: &'a str) -> Self {
        Self(path)
    }
}

impl<'a> From<SourcePath<'a>> for &'a str {
    #[inline]
    fn from(path: SourcePath<'a>) -> Self {
        path.0
    }
}

/// An owned repository-relative file path using `/` separators.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FilePath(String);

impl AsRef<str> for FilePath {
    fn as_ref(&self) -> &str {
        &self.0
    }
}
impl From<String> for FilePath {
    fn from(value: String) -> Self {
        Self(value)
    }
}
impl From<FilePath> for String {
    fn from(value: FilePath) -> Self {
        value.0
    }
}

/// The basename of a manifest file recognized by a language's project reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ManifestName(pub(super) &'static str);

impl From<&'static str> for ManifestName {
    fn from(value: &'static str) -> Self {
        Self(value)
    }
}
impl From<ManifestName> for &'static str {
    fn from(value: ManifestName) -> Self {
        value.0
    }
}

/// Which language operation owns an explicitly requested primary file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PrimaryFileRole {
    /// Source file parsed by the language walk.
    Source,
    /// Configuration or manifest file read by the project reader.
    Configuration,
}

/// Candidate entry paths a language asks the host to observe in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectEntries(pub Vec<FilePath>);

impl ProjectEntries {
    /// Create an empty list of candidate project entries.
    #[must_use]
    pub const fn empty() -> Self {
        Self(Vec::new())
    }
}

/// The observed state of one repository-relative candidate entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ObservedEntryState {
    /// A regular file.
    File,
    /// A directory.
    Directory,
    /// An entry of another filesystem kind.
    Other,
    /// Confirmed absent within the observed scope.
    Missing,
    /// Unobserved, failed, or outside host inventory completeness.
    Unknown,
}

/// One candidate entry path and its observed state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntryObservation {
    /// Candidate path requested by the project reader.
    pub path: FilePath,
    /// Observed state of the path.
    pub state: ObservedEntryState,
}

/// Per-provider inputs selected by the edge before registration.
#[derive(Debug, PartialEq, Eq)]
pub struct ProjectDependencies<F, C> {
    /// Classify paths against the provider's declared manifest names.
    pub files: F,
    /// Interpret and return the host's ordered observations.
    pub context: C,
}

/// Immutable batch of entry observations stably sorted by path, retaining duplicate paths.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObservedEntries(pub(super) Arc<[EntryObservation]>);

impl ObservedEntries {
    /// Create an empty batch of entry observations.
    #[must_use]
    pub fn empty() -> Self {
        Self(Arc::from([]))
    }
}

/// Whether a host-supplied inventory proves unlisted candidates absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectInventoryCompleteness {
    /// Unlisted candidates remain `ObservedEntryState::Unknown`.
    Partial,
    /// Every entry within the declared search scope is listed.
    CompleteWithinDeclaredScope,
}

/// Host-provided entry inventory for a `Repository::Given` project run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GivenProjectInventory {
    /// Exact entry states supplied by the host in original order.
    pub entries: Vec<EntryObservation>,
    /// Whether unlisted entries within declared scope may be treated as missing.
    pub completeness: ProjectInventoryCompleteness,
}

impl GivenProjectInventory {
    /// Create an empty partial project inventory.
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            entries: Vec::new(),
            completeness: ProjectInventoryCompleteness::Partial,
        }
    }
}

/// Declared search roots for project-level name resolution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProjectSearchScope {
    /// Host did not declare explicit search roots.
    Undeclared,
    /// Explicit repository-relative search roots in search order.
    Declared(Vec<FilePath>),
}

/// Absolute or run-relative root path of the scanned repository.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RootPath(String);

impl AsRef<str> for RootPath {
    fn as_ref(&self) -> &str {
        &self.0
    }
}
impl From<String> for RootPath {
    fn from(value: String) -> Self {
        Self(value)
    }
}
impl From<RootPath> for String {
    fn from(value: RootPath) -> Self {
        value.0
    }
}

/// Whether the repository comes from disk or a host-provided in-memory snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Repository {
    /// Files come from the local filesystem.
    Disk,
    /// Files and inventory were supplied in memory by the host.
    Given,
}

/// 128-bit digest fingerprint of a consulted project dependency's bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DependencyFingerprint(u128);

impl From<u128> for DependencyFingerprint {
    fn from(value: u128) -> Self {
        Self(value)
    }
}
impl From<DependencyFingerprint> for u128 {
    fn from(value: DependencyFingerprint) -> Self {
        value.0
    }
}

/// Whether a consulted project dependency was present with a digest or missing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectDependencyState {
    /// Dependency was present and read with this fingerprint.
    Present(DependencyFingerprint),
    /// Dependency was absent when consulted.
    Missing,
}

/// One project dependency path and its observed presence/digest state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectDependency {
    /// Path of the consulted dependency.
    pub path: FilePath,
    /// Presence and digest of the consulted bytes.
    pub state: ProjectDependencyState,
}

/// Message reported by a language tool or parser on failure or partial results.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ToolMessage(String);

impl AsRef<str> for ToolMessage {
    fn as_ref(&self) -> &str {
        &self.0
    }
}
impl From<String> for ToolMessage {
    fn from(value: String) -> Self {
        Self(value)
    }
}
impl From<ToolMessage> for String {
    fn from(value: ToolMessage) -> Self {
        value.0
    }
}

/// Static explanatory sentence for a contract refusal or unavailable capability.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Why(pub(super) &'static str);

impl From<&'static str> for Why {
    fn from(value: &'static str) -> Self {
        Self(value)
    }
}
impl From<Why> for &'static str {
    fn from(value: Why) -> Self {
        value.0
    }
}

/// Zero-based place handle into a language's fixed names (`WalkVocabulary::fixed`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FixedWord(pub(super) u32);

impl From<u32> for FixedWord {
    fn from(value: u32) -> Self {
        Self(value)
    }
}
impl From<FixedWord> for u32 {
    fn from(value: FixedWord) -> Self {
        value.0
    }
}

/// Fixed word spellings declared by a language's vocabulary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FixedNames(pub Vec<NameText<'static>>);

impl FixedNames {
    /// Create an empty fixed-name list.
    #[must_use]
    pub const fn empty() -> Self {
        Self(Vec::new())
    }
}

/// Whether a file's syntax or lexical stream remained complete.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SyntaxCompleteness {
    /// No diagnostic compromised completeness.
    Complete,
    /// At least one diagnostic indicates missing or recovered syntax.
    Incomplete,
}

/// Owned byte buffer backing `Bytes` mutations inside `ryo_language`.
type ByteBuffer = Vec<u8>;

impl AsMut<ByteBuffer> for Bytes {
    fn as_mut(&mut self) -> &mut ByteBuffer {
        &mut self.0
    }
}

impl AsRef<[EntryObservation]> for ObservedEntries {
    fn as_ref(&self) -> &[EntryObservation] {
        &self.0
    }
}

/// Status of UTF-8 validation on a borrowed input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ValidationState<'a> {
    /// Original bytes supplied directly by the caller.
    Raw,
    /// Borrow the previously computed recovery information.
    Validated(&'a ValidatedSource<'a>),
}
