//! Import-root identities and their explicitly three-state membership.
use ryo_language::FileId;
use ryo_language::author::types::FilePath;
use std::collections::BTreeSet;
use std::collections::btree_set::IntoIter as BTreeSetIntoIter;
use std::ops::{Deref, DerefMut};
use std::vec::IntoIter as VecIntoIter;

/// The first component of an absolute import path.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ImportRootName(pub Box<str>);

/// The dotted path an import names, or one dotted prefix of it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ImportPath(pub Box<str>);

/// The filesystem spelling of a dotted path, below a search root.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct FilesystemPath(pub String);

/// One dotted prefix of an import with its filesystem spelling.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Prefix {
    /// The dotted spelling.
    pub dotted: ImportPath,
    /// The `/` spelling.
    pub filesystem: FilesystemPath,
}

/// Reusable path-building scratch buffer for candidate probes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ProbeBuffer(pub String);

/// Classified entry kinds and per-root directory presence observed for one prefix.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PrefixProbeOutcome {
    /// Entry kinds observed across search roots.
    pub kinds: Vec<EntryKind>,
    /// Per-root directory presence retained to prune child probes below absent parents.
    pub directories: Vec<Option<EntryPresence>>,
}

impl Deref for ImportRootName {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for ImportRootName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl From<&str> for ImportRootName {
    fn from(text: &str) -> Self {
        Self(text.into())
    }
}

impl From<String> for ImportRootName {
    fn from(text: String) -> Self {
        Self(text.into())
    }
}

impl Deref for ImportPath {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for ImportPath {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl From<&str> for ImportPath {
    fn from(text: &str) -> Self {
        Self(text.into())
    }
}

impl From<String> for ImportPath {
    fn from(text: String) -> Self {
        Self(text.into())
    }
}

/// One imported root recorded for a file.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ImportedRoot {
    /// Source file containing the import.
    pub file: FileId,
    /// Top-level root module name.
    pub root: ImportRootName,
    /// Full dotted import path.
    pub path: ImportPath,
}

/// Whether an imported root is present, absent, or unknown across project search roots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MembershipState {
    /// Observed in at least one project search root.
    Present,
    /// Confirmed absent across every project search root.
    Absent,
    /// Could not be confirmed because at least one search root was unobserved.
    Unknown,
}

/// The observed Python entry at an imported dotted path, independent of sort policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EntryKind {
    /// A `.py` or `.pyi` module file.
    Module,
    /// A regular package directory containing `__init__.py` or `__init__.pyi`.
    Package,
    /// A namespace package directory without an `__init__` marker.
    Namespace,
    /// Confirmed absent at the probed path.
    Absent,
    /// Entry presence could not be observed.
    Unknown,
}

/// One resolved namespace membership row for an imported root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NamespaceMembership {
    /// Source file containing the import.
    pub file: FileId,
    /// Top-level root module name.
    pub root: ImportRootName,
    /// Full dotted import path.
    pub path: ImportPath,
    /// Resolved presence state.
    pub state: MembershipState,
    /// Observed entry kind at the imported path.
    pub kind: EntryKind,
}

/// Resolved namespace memberships and files whose import notes could not be decoded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct NamespaceMemberships {
    /// Resolved membership rows.
    pub rows: Vec<NamespaceMembership>,
    /// Files with undecodable import notes.
    pub incomplete_notes: Vec<FileId>,
}

/// What one candidate path is asked to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EntryShape {
    /// A file.
    File,
    /// A directory.
    Directory,
}

/// What the engine observed at one candidate path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EntryPresence {
    /// The entry exists with the asked shape.
    Present,
    /// The entry does not exist with the asked shape.
    Absent,
}

impl From<bool> for EntryPresence {
    fn from(exists: bool) -> Self {
        if exists { Self::Present } else { Self::Absent }
    }
}

/// Outcome of observing one candidate path's presence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ObservedPresence {
    /// Presence or absence was observed at the candidate path.
    Observed(EntryPresence),
    /// Presence could not be observed at the candidate path.
    Unobserved,
}

impl From<Option<EntryPresence>> for ObservedPresence {
    fn from(value: Option<EntryPresence>) -> Self {
        match value {
            Some(presence) => Self::Observed(presence),
            None => Self::Unobserved,
        }
    }
}

impl From<ObservedPresence> for Option<EntryPresence> {
    fn from(value: ObservedPresence) -> Self {
        match value {
            ObservedPresence::Observed(presence) => Some(presence),
            ObservedPresence::Unobserved => None,
        }
    }
}

/// Imported roots collected across files.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ImportedRoots(pub Vec<ImportedRoot>);

impl Deref for ImportedRoots {
    type Target = Vec<ImportedRoot>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for ImportedRoots {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<ImportedRoot>> for ImportedRoots {
    fn from(value: Vec<ImportedRoot>) -> Self {
        Self(value)
    }
}

impl From<ImportedRoots> for Vec<ImportedRoot> {
    fn from(value: ImportedRoots) -> Self {
        value.0
    }
}

impl IntoIterator for ImportedRoots {
    type Item = ImportedRoot;
    type IntoIter = VecIntoIter<ImportedRoot>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

/// Distinct imported roots collected from one file's note.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct FileImportedRoots(pub BTreeSet<ImportedRoot>);

impl Deref for FileImportedRoots {
    type Target = BTreeSet<ImportedRoot>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for FileImportedRoots {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<BTreeSet<ImportedRoot>> for FileImportedRoots {
    fn from(value: BTreeSet<ImportedRoot>) -> Self {
        Self(value)
    }
}

impl IntoIterator for FileImportedRoots {
    type Item = ImportedRoot;
    type IntoIter = BTreeSetIntoIter<ImportedRoot>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

/// Project search roots supplied for namespace resolution, if declared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SearchRoots<'a> {
    /// Explicit search roots declared for the project.
    Declared(&'a [FilePath]),
    /// Search roots were not declared for the project.
    Undeclared,
}

/// Candidate paths to probe for namespace membership.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct CandidatePaths(pub Vec<FilePath>);

impl Deref for CandidatePaths {
    type Target = Vec<FilePath>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for CandidatePaths {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<FilePath>> for CandidatePaths {
    fn from(value: Vec<FilePath>) -> Self {
        Self(value)
    }
}

impl IntoIterator for CandidatePaths {
    type Item = FilePath;
    type IntoIter = VecIntoIter<FilePath>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

/// Files whose import notes could not be decoded.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct IncompleteNoteFiles(pub Vec<FileId>);

impl Deref for IncompleteNoteFiles {
    type Target = Vec<FileId>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for IncompleteNoteFiles {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<FileId>> for IncompleteNoteFiles {
    fn from(value: Vec<FileId>) -> Self {
        Self(value)
    }
}

impl From<IncompleteNoteFiles> for Vec<FileId> {
    fn from(value: IncompleteNoteFiles) -> Self {
        value.0
    }
}
