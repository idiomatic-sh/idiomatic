//! Import-root identities and their explicitly three-state membership.
use ryo_language::FileId;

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

/// Classified entry kinds and per-root directory presence observed for one prefix.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PrefixProbeOutcome {
    /// Entry kinds observed across search roots.
    pub kinds: Vec<EntryKind>,
    /// Per-root directory presence retained to prune child probes below absent parents.
    pub directories: Vec<Option<EntryPresence>>,
}

impl std::ops::Deref for ImportRootName {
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

impl std::ops::Deref for ImportPath {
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

/// The path of one candidate entry below a search root, before it is joined to the root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct EntryName(pub String);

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

/// One candidate path below a search root and the shape it is asked to have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NamespaceProbe {
    /// The candidate's path.
    pub path: ryo_language::FilePath,
    /// The shape it is asked to have.
    pub shape: EntryShape,
}
