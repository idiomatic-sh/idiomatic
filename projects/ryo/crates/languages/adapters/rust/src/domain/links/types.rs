//! The types of the `links` concept: plain data, public fields and derives, with no constructor and no inherent impl.
use crate::domain::module_tree::types::{
    ModuleFacts, ModuleSegment, ModuleSpelling, ModuleTree, Unfollowed,
};
use crate::domain::package_index::types::ListIndex;
use crate::domain::packages::types::Located;
use crate::domain::paths::types::{RepoPath, RepoPathSet};
use ryo_language::FileId;
use ryo_language::Offset;
use ryo_language::author::types::FilePath;
use std::collections::BTreeMap;
use std::ops::{Deref, DerefMut};
use std::vec::IntoIter as VecIntoIter;

/// What examining one file came to: the dependencies it has, and its place when it was analyzed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Examination {
    /// The dependencies of the file.
    pub dependencies: Vec<SourceDependencyLink>,
    /// The file's place, when all its written paths were examined; nothing when they were not.
    pub analyzed: Vec<ListIndex>,
}

/// A path written in one file that names what another owns, by the files' places among the repository's.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct SourceDependencyLink {
    /// The file the path is written in.
    pub source: ListIndex,
    /// The file that owns what it names.
    pub target: ListIndex,
    /// Where the path starts.
    pub start: Offset,
    /// Where it ends.
    pub end: Offset,
    /// The path as the file writes it, its whitespace left out.
    pub written: ModuleSpelling,
}

/// What linking the files of a repository came to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Linked {
    /// The dependencies, by source file, then target, then place.
    pub dependencies: Vec<SourceDependencyLink>,
    /// The files whose written paths were all examined, in order.
    pub analyzed: Vec<ListIndex>,
    /// The modules that could not be followed, and why: dependencies through them are not found.
    pub gaps: Vec<Unfollowed>,
    /// The file each of `gaps` is about, in the same order: `u32::MAX` when the file that declares the module is not listed.
    pub gap_files: Vec<FileId>,
    /// What the manifests declared, when the project has a manifest of the language: read once when the project was resolved.
    pub located: Option<Located>,
    /// The requested file placements, in file order.
    pub placement: Vec<Placed>,
}

/// A file and the package it belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Placed {
    /// The file's place among the repository's.
    pub place: ListIndex,
    /// The package's manifest, relative to the repository root.
    pub package: RepoPath,
}

/// One dependency of a file on another, before the place of the target is known: the target and where the path is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct UnplacedLink<'a> {
    /// The file the path names.
    pub target: &'a RepoPath,
    /// Where the path starts.
    pub start: Offset,
    /// Where it ends.
    pub end: Offset,
    /// The path as the file writes it, its whitespace left out.
    pub written: &'a ModuleSpelling,
}

/// The module trees drawn for the crate roots of one package.
#[derive(Clone, Debug)]
pub(crate) struct Drawn {
    /// The package's directory.
    pub directory: RepoPath,
    /// One tree for each crate root of the package.
    pub trees: Vec<ModuleTree>,
}

/// What every step of linking one run shares: the files it kept, the files it lists in the order of their places, and the facts of each
/// source file, by its place.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LinkRun<'a> {
    /// The files whose paths are not outputs of the build.
    pub kept: &'a RepoPathSet,
    /// The files of the run, in the order of their places and in the order of their paths.
    pub files: &'a [FilePath],
    /// The facts of each source file, by its place.
    pub facts: &'a [Option<ModuleFacts>],
}

/// Key into a file's local `use` binding index: enclosing inline modules plus the bound identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct BindingKey<'w> {
    /// Enclosing inline module path.
    pub enclosing: &'w [ModuleSegment],
    /// Bound identifier name.
    pub bound: &'w ModuleSegment,
}

/// What a crate root of a package is, as far as the dependencies it may name go: Cargo hands normal dependencies to every target
/// but the build script, dev-dependencies to tests, benches and examples besides, and build-dependencies to the build script alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TargetRole {
    /// A library or a binary.
    Ordinary,
    /// A test, a bench or an example.
    Test,
    /// The build script.
    Build,
}

/// Drawn crate module trees keyed by owning package directory.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PackageModuleTrees(pub(crate) BTreeMap<RepoPath, Vec<ModuleTree>>);

impl Deref for PackageModuleTrees {
    type Target = BTreeMap<RepoPath, Vec<ModuleTree>>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for PackageModuleTrees {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<BTreeMap<RepoPath, Vec<ModuleTree>>> for PackageModuleTrees {
    fn from(value: BTreeMap<RepoPath, Vec<ModuleTree>>) -> Self {
        Self(value)
    }
}

impl FromIterator<(RepoPath, Vec<ModuleTree>)> for PackageModuleTrees {
    fn from_iter<I>(iter: I) -> Self
    where
        I: IntoIterator<Item = (RepoPath, Vec<ModuleTree>)>,
    {
        Self(iter.into_iter().collect())
    }
}

/// Ordered package placements for repository files.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PlacedFiles(pub(crate) Vec<Placed>);

impl Deref for PlacedFiles {
    type Target = Vec<Placed>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for PlacedFiles {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl IntoIterator for PlacedFiles {
    type Item = Placed;
    type IntoIter = VecIntoIter<Placed>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl From<Vec<Placed>> for PlacedFiles {
    fn from(value: Vec<Placed>) -> Self {
        Self(value)
    }
}

/// Ordered per-file link examinations across a project run.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct FileExaminations(pub(crate) Vec<Examination>);

impl Deref for FileExaminations {
    type Target = Vec<Examination>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for FileExaminations {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl IntoIterator for FileExaminations {
    type Item = Examination;
    type IntoIter = VecIntoIter<Examination>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl From<Vec<Examination>> for FileExaminations {
    fn from(value: Vec<Examination>) -> Self {
        Self(value)
    }
}
