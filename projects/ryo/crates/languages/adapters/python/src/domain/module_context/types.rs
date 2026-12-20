//! Real file identities and explicitly incomplete module context.
use ryo_language::FileId;
use ryo_language::NameText;
use ryo_language::author::types::ProjectDependency;
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::{Deref, DerefMut},
    path::PathBuf,
};
/// One project-established module name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ModuleIdentity {
    /// Requested source file, never an initializer placeholder.
    pub file: FileId,
    /// Dotted module name with the initializer component retained.
    pub path: ModuleDottedPath,
    /// Source filename stem, retaining embedded dots and original case.
    pub module_name: ModuleName,
    /// Containing package directory basename, retaining dots and original case.
    pub package_name: PackageDirectoryName,
    /// Highest contiguous package directory basename, preserving punctuation and case.
    pub package_root_name: PackageRootName,
}
/// Module context established for this run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ModuleContexts {
    /// Known source module identities.
    pub rows: Vec<ModuleIdentity>,
    /// A root name or required external context was not available.
    pub partial: PartialContext,
    /// Every examined marker, including the first absent boundary marker.
    pub consulted: Vec<ProjectDependency>,
}
/// Concrete package marker observations; no filesystem access belongs to this value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Markers(pub BTreeMap<PathBuf, bool>);
/// Import identity plus its exact package-root boundary, without filesystem state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PackageModule {
    /// Qualified path retains every raw directory component.
    pub path: ModuleDottedPath,
    /// Raw highest contiguous package basename.
    pub package_root_name: PackageRootName,
}
/// Next outcome while resolving one file against known marker observations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ModuleDecision {
    /// A module identity or a proven standalone file.
    Known(Option<PackageModule>),
    /// The next marker that must be observed before a conclusion is possible.
    Need(PathBuf),
    /// The inventory reaches an unnamed root whose package identity cannot be established.
    Unknown,
}
/// A dotted module name with the initializer component retained.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ModuleDottedPath(pub String);
/// A source filename stem, retaining embedded dots and original case.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ModuleName(pub String);
/// A containing package directory basename.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PackageDirectoryName(pub String);
/// The basename of the highest contiguous package directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PackageRootName(pub String);
/// Whether a root name or required external context was not available.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PartialContext(pub bool);
/// The raw source filename stem and containing directory basename of one file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Basenames<'a> {
    /// The filename stem.
    pub module: NameText<'a>,
    /// The containing directory basename.
    pub package: NameText<'a>,
}

/// Outcome of extracting a file's raw module stem and containing directory basename.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ExtractedBasenames<'a> {
    /// Both raw stem and containing directory basename were present.
    Found(Basenames<'a>),
    /// The path lacked a usable stem or containing directory basename.
    Unavailable,
}

impl<'a> From<Option<Basenames<'a>>> for ExtractedBasenames<'a> {
    fn from(value: Option<Basenames<'a>>) -> Self {
        match value {
            Some(names) => Self::Found(names),
            None => Self::Unavailable,
        }
    }
}

impl<'a> From<ExtractedBasenames<'a>> for Option<Basenames<'a>> {
    fn from(value: ExtractedBasenames<'a>) -> Self {
        match value {
            ExtractedBasenames::Found(names) => Some(names),
            ExtractedBasenames::Unavailable => None,
        }
    }
}

/// Outcome of expressing an absolute path relative to the run root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RelativePath {
    /// The path can be expressed relative to the run root.
    Relative(PathBuf),
    /// The path does not share a filesystem root with the run root.
    Disjoint,
}

impl From<Option<PathBuf>> for RelativePath {
    fn from(value: Option<PathBuf>) -> Self {
        match value {
            Some(path) => Self::Relative(path),
            None => Self::Disjoint,
        }
    }
}

impl From<RelativePath> for Option<PathBuf> {
    fn from(value: RelativePath) -> Self {
        match value {
            RelativePath::Relative(path) => Some(path),
            RelativePath::Disjoint => None,
        }
    }
}

/// Sorted set of normalized paths present in a supplied project inventory.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct InventoryPaths(pub BTreeSet<PathBuf>);

impl Deref for InventoryPaths {
    type Target = BTreeSet<PathBuf>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for InventoryPaths {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<BTreeSet<PathBuf>> for InventoryPaths {
    fn from(value: BTreeSet<PathBuf>) -> Self {
        Self(value)
    }
}
