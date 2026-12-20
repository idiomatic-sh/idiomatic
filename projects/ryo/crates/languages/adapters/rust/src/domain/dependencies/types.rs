//! The types of the `dependencies` concept: plain data, public fields and derives, with no constructor and no inherent impl.

use crate::domain::module_tree::types::ModuleSegment;
use crate::domain::rust_targets::types::{
    BindingName, Checkout, Inheritance, Library, PackageName, Patch, Replacement, Version,
    WorkspaceDependency,
};
use ryo_language::DependencyKind;
use ryo_language::DependencyOrigin;
use ryo_language::Optionality;
use std::collections::BTreeMap;
use std::ops::{Deref, DerefMut};

use crate::domain::conditions::types::PlatformCondition;
use crate::domain::paths::types::RepoPath;
use crate::domain::paths::types::Section;
use std::vec::IntoIter as VecIntoIter;

/// A dependency a package declares, on a package of the repository or outside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DeclaredDependency {
    /// The manifest of the package depended on, when it lies in a directory of the repository; none for a package from a registry or a
    /// git repository that no `[patch]` puts in one, or a directory outside the repository.
    pub target: Option<RepoPath>,
    /// Where the manifest says the package comes from; a dependency taken from the workspace says what the workspace's entry says.
    pub origin: DependencyOrigin,
    /// The name the dependency is bound to.
    pub binding: BindingName,
    /// The name of the package depended on.
    pub package: PackageName,
    /// How it is depended on.
    pub kind: DependencyKind,
    /// The platform condition, as Cargo shows it; empty when there is none.
    pub condition: PlatformCondition,
    /// Whether it is needed only when asked for.
    pub optional: Optionality,
    /// The version it asks for, as the manifest writes it (the workspace's entry for one taken from the workspace); absent when it
    /// asks for none.
    pub requirement: Section<Version>,
    /// The revision of a git repository it names (the workspace's entry's for one taken from the workspace).
    pub checkout: Checkout,
    /// Whether it takes its requirement from the workspace's `[workspace.dependencies]` (`workspace = true`).
    pub inheritance: Inheritance,
    /// Where the root manifest's `[patch]` or `[replace]` takes its package from, a directory or a git repository, as written; absent
    /// when none does.
    pub replacement: Section<Replacement>,
}

/// What the root manifest declares for its members to take: where it is, the dependencies its `[workspace]` declares, and the
/// packages its `[patch]` and `[replace]` put in directories.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shared<'a> {
    /// The root manifest's directory.
    pub directory: &'a RepoPath,
    /// The dependencies its workspace declares; none when it is no workspace.
    pub dependencies: &'a [WorkspaceDependency],
    /// The packages it puts in directories.
    pub patches: &'a [Patch],
}

/// A dependency of a package, on another package of the repository or on one outside it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Dependency {
    /// The depending package's manifest.
    pub source: RepoPath,
    /// The manifest of the package depended on; none when the repository does not hold it.
    pub target: Option<RepoPath>,
    /// Where the manifest says the package comes from.
    pub origin: DependencyOrigin,
    /// The name the dependency is bound to.
    pub binding: BindingName,
    /// The name of the package depended on.
    pub package: PackageName,
    /// How it is depended on.
    pub kind: DependencyKind,
    /// The platform condition, empty when there is none.
    pub condition: PlatformCondition,
    /// Whether it is needed only when asked for.
    pub optional: Optionality,
    /// The version it asks for, as the manifest writes it; absent when it asks for none.
    pub requirement: Section<Version>,
    /// The revision of a git repository it names (the workspace's entry's for one taken from the workspace).
    pub checkout: Checkout,
    /// Whether it takes its requirement from the workspace's `[workspace.dependencies]` (`workspace = true`).
    pub inheritance: Inheritance,
    /// Where the root manifest's `[patch]` or `[replace]` takes its package from, a directory or a git repository, as written; absent
    /// when none does.
    pub replacement: Section<Replacement>,
}

/// The library of another package of the repository that a package depends on: the directory of that package and the library's root
/// file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ExternCrate {
    /// The directory of the package depended on.
    pub directory: RepoPath,
    /// The root file of its library.
    pub root: RepoPath,
    /// How it is depended on: which of the package's targets may name it.
    pub kind: DependencyKind,
}

/// The libraries of the repository each package's code can name, by the directory of the package, then by the name its code writes
/// for each.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Externs {
    /// The libraries, by the depending package's directory, then by name: one entry per kind the name is depended on as.
    pub by_package: BTreeMap<RepoPath, BTreeMap<ModuleSegment, Vec<ExternCrate>>>,
}

/// Library targets indexed by owning package manifest path.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PackageLibraries(pub(crate) BTreeMap<RepoPath, Library>);

impl Deref for PackageLibraries {
    type Target = BTreeMap<RepoPath, Library>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for PackageLibraries {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<BTreeMap<RepoPath, Library>> for PackageLibraries {
    fn from(value: BTreeMap<RepoPath, Library>) -> Self {
        Self(value)
    }
}

/// Declared dependencies read from one Cargo manifest.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DeclaredDependencies(pub(crate) Vec<DeclaredDependency>);

impl Deref for DeclaredDependencies {
    type Target = Vec<DeclaredDependency>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for DeclaredDependencies {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl IntoIterator for DeclaredDependencies {
    type Item = DeclaredDependency;
    type IntoIter = VecIntoIter<DeclaredDependency>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl From<Vec<DeclaredDependency>> for DeclaredDependencies {
    fn from(value: Vec<DeclaredDependency>) -> Self {
        Self(value)
    }
}
