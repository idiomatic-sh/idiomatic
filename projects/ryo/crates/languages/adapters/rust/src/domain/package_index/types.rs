//! The types of the `package_index` concept: plain data, public fields and derives, with no constructor and no inherent impl.

use crate::domain::paths::types::{RepoPath, RepoPathSet};
use crate::domain::rust_targets::types::Package;

/// The packages of the repository: for each, its directory and the root files of its crates, and the directories each reaches.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Index {
    /// Each package by the directory of its manifest, with the crate roots among the files.
    pub directories: Vec<Package>,
    /// The directories each package holds, by its place: its own, and the directory of every target it declares outside it, and whether it is its own.
    pub extents: Vec<PackageDirectory>,
}

/// A directory a package holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PackageDirectory {
    /// The directory.
    pub directory: RepoPath,
    /// The package that holds it, by its place among the packages.
    pub package: ListIndex,
    /// Whether it is the package's own directory, not the directory of a target it declares outside.
    pub reach: ExtentReach,
}

/// The place of a file among the repository's, or of a package among the repository's packages: the number it has in a list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ListIndex(pub usize);

/// Whether an extent is the directory of a package itself or the directory of a target it declares elsewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ExtentReach {
    /// The directory of a target outside the package's own.
    Target,
    /// The package's own directory.
    Own,
}

/// Files kept for linking and the package ownership derived from them.
#[derive(Debug)]
pub(crate) struct IndexedProject {
    /// Paths outside build output trees.
    pub(crate) kept: RepoPathSet,
    /// Package roots and the directories each package owns.
    pub(crate) owners: Index,
}

/// Result of locating the package directory that owns a repository file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OwningPackage<'a> {
    /// Owned by the package in this directory.
    Owned(&'a RepoPath),
    /// Outside every indexed package.
    Outside,
}

impl<'a> From<Option<&'a RepoPath>> for OwningPackage<'a> {
    fn from(value: Option<&'a RepoPath>) -> Self {
        match value {
            Some(path) => Self::Owned(path),
            None => Self::Outside,
        }
    }
}

impl<'a> From<OwningPackage<'a>> for Option<&'a RepoPath> {
    fn from(value: OwningPackage<'a>) -> Self {
        match value {
            OwningPackage::Owned(path) => Some(path),
            OwningPackage::Outside => None,
        }
    }
}
