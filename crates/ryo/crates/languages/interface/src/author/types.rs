//! Shared value types owned by the language interface (`ByteSlice`, `Bytes`, `FilePath`,
//! `SourcePath`, `ManifestName`, `ObservedEntries`, `FixedNames`, `CheckedNames`, etc.).

use ryo_table::NameText;
use std::sync::Arc;

/// Implements bidirectional `From` conversions for a single-field tuple wrapper.
macro_rules! impl_from_pair {
    ($wrapper:ident, $inner:ty) => {
        impl From<$inner> for $wrapper {
            #[inline]
            fn from(value: $inner) -> Self {
                Self(value)
            }
        }
        impl From<$wrapper> for $inner {
            #[inline]
            fn from(value: $wrapper) -> Self {
                value.0
            }
        }
    };
}

/// Implements `AsRef<str>` and bidirectional `From<String>` for an owned string newtype.
macro_rules! impl_owned_text {
    ($wrapper:ident) => {
        impl AsRef<str> for $wrapper {
            #[inline]
            fn as_ref(&self) -> &str {
                &self.0
            }
        }
        impl_from_pair!($wrapper, String);
    };
}

/// A borrowed slice of source or note bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ByteSlice<'a>(&'a [u8]);

impl<'a> From<&'a [u8]> for ByteSlice<'a> {
    #[inline]
    fn from(bytes: &'a [u8]) -> Self {
        Self(bytes)
    }
}

impl<'a> From<ByteSlice<'a>> for &'a [u8] {
    #[inline]
    fn from(slice: ByteSlice<'a>) -> Self {
        slice.0
    }
}

/// Internal byte buffer wrapped by `Bytes`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct BytesStorage(pub Vec<u8>);

/// Owned byte buffer for per-file notes or derived symbol text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bytes(BytesStorage);

impl AsRef<BytesStorage> for Bytes {
    #[inline]
    fn as_ref(&self) -> &BytesStorage {
        &self.0
    }
}

impl AsMut<BytesStorage> for Bytes {
    #[inline]
    fn as_mut(&mut self) -> &mut BytesStorage {
        &mut self.0
    }
}

impl From<Vec<u8>> for Bytes {
    #[inline]
    fn from(value: Vec<u8>) -> Self {
        Self(BytesStorage(value))
    }
}

impl From<Bytes> for Vec<u8> {
    #[inline]
    fn from(value: Bytes) -> Self {
        value.0.0
    }
}

/// A 32-bit note word attached to a symbol in a file's `Symbols`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NameNote(u32);

/// Wraps a `u32` as a `NameNote` for `const` constructors in sibling `service.rs`.
pub(super) const fn wrap_name_note(word: u32) -> NameNote {
    NameNote(word)
}

impl_from_pair!(NameNote, u32);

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
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FilePath(String);

impl_owned_text!(FilePath);

/// The basename of a manifest file recognized by a language's project reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ManifestName(&'static str);

/// Wraps a static string as a `ManifestName` for `const` constructors in sibling `service.rs`.
pub(super) const fn wrap_manifest_name(name: &'static str) -> ManifestName {
    ManifestName(name)
}

impl_from_pair!(ManifestName, &'static str);

/// Which language operation owns an explicitly requested primary file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PrimaryFileRole {
    /// Source file parsed by the language walk.
    Source,
    /// Configuration or manifest file read by the project reader.
    Configuration,
}

/// Candidate entry paths a language asks the host to observe in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectEntries(pub Vec<FilePath>);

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

/// Internal shared observation batch backing `ObservedEntries`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct ObservedEntriesStorage(pub Arc<[EntryObservation]>);

/// Immutable batch of entry observations stably sorted by path, retaining duplicate paths.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ObservedEntries(ObservedEntriesStorage);

impl From<ObservedEntriesStorage> for ObservedEntries {
    #[inline]
    fn from(storage: ObservedEntriesStorage) -> Self {
        Self(storage)
    }
}

impl AsRef<ObservedEntriesStorage> for ObservedEntries {
    #[inline]
    fn as_ref(&self) -> &ObservedEntriesStorage {
        &self.0
    }
}

/// Whether a host-supplied inventory proves unlisted candidates absent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProjectInventoryCompleteness {
    /// Unlisted candidates remain `ObservedEntryState::Unknown`.
    #[default]
    Partial,
    /// Every entry within the declared search scope is listed.
    CompleteWithinDeclaredScope,
}

/// Host-provided entry inventory for a `Repository::Given` project run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GivenProjectInventory {
    /// Exact entry states supplied by the host in original order.
    pub entries: Vec<EntryObservation>,
    /// Whether unlisted entries within declared scope may be treated as missing.
    pub completeness: ProjectInventoryCompleteness,
}

/// Declared search roots for project-level name resolution.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ProjectSearchScope {
    /// Host did not declare explicit search roots.
    #[default]
    Undeclared,
    /// Explicit repository-relative search roots in search order.
    Declared(Vec<FilePath>),
}

/// Absolute or run-relative root path of the scanned repository.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct RootPath(String);

impl_owned_text!(RootPath);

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

impl_from_pair!(DependencyFingerprint, u128);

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
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ToolMessage(String);

impl_owned_text!(ToolMessage);

/// Static explanatory sentence for a contract refusal or unavailable capability.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Why(&'static str);

/// Wraps a static string as a `Why` for `const` constructors in sibling `service.rs`.
pub(super) const fn wrap_why(reason: &'static str) -> Why {
    Why(reason)
}

impl_from_pair!(Why, &'static str);

/// Zero-based place handle into a language's fixed names (`WalkVocabulary::fixed`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FixedWord(u32);

/// Wraps a `u32` as a `FixedWord` for `const` constructors in sibling `service.rs`.
pub(super) const fn wrap_fixed_word(word: u32) -> FixedWord {
    FixedWord(word)
}

impl_from_pair!(FixedWord, u32);

/// Fixed word spellings declared by a language's vocabulary.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FixedNames(pub Vec<NameText<'static>>);

/// Validated fixed-name slice where every entry is non-empty and unique.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CheckedNames<'n>(&'n [NameText<'n>]);

/// Wraps a validated fixed-name slice as `CheckedNames` for sibling `service.rs`.
pub(super) const fn wrap_checked_names<'n>(names: &'n [NameText<'n>]) -> CheckedNames<'n> {
    CheckedNames(names)
}

/// Unwraps `CheckedNames` into its underlying validated slice for sibling `service.rs`.
pub(super) const fn unwrap_checked_names(checked: CheckedNames<'_>) -> &[NameText<'_>] {
    checked.0
}
