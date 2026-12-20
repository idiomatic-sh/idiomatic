//! The types of the `module_tree` concept: plain data, public fields and derives, with no constructor and no inherent impl.
use crate::domain::paths::types::{RepoPath, Section};
use crate::domain::rust_targets::types::WrittenPath;
use ryo_language::ByteSpan;
use ryo_language::Offset;
use ryo_language::author::types::FilePath;
use std::borrow::Borrow;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{Display, Formatter, Result as FmtResult};
use std::ops::{Deref, DerefMut};
use std::vec::IntoIter as VecIntoIter;

/// One crate's declared module tree, discovered from its root file. A module path is relative to the crate root; the root module is the empty path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ModuleTree {
    /// The directory of the package the crate is of.
    pub package: RepoPath,
    /// The files declaring each module: several when `#[cfg]`-alternate `mod sys;` declare one, and every alternative is a dependency.
    pub modules: BTreeMap<ModulePath, Vec<RepoPath>>,
    /// Every module path declared for each file; `#[path]` can declare one file twice.
    pub files: BTreeMap<RepoPath, Vec<ModulePath>>,
    /// Each module that could not be followed, and why: no file for it, two, or a file already being loaded.
    pub gaps: Vec<Unfollowed>,
    /// The modules declared under `#[cfg(test)]`: they and every module inside them are built for the unit tests alone.
    pub tests: BTreeSet<ModulePath>,
    /// The modules declared without `pub`: another crate cannot name them, nor anything inside them.
    pub unexported: BTreeSet<ModulePath>,
}

/// Where a `mod` declaration puts its module: the module's path, and the directories its children and its `#[path]` resolve under.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Placing {
    /// The module the declaration makes.
    pub module: ModulePath,
    /// The directory the module's children resolve under, or `None` when an enclosing `#[path]` escaped the repository.
    pub base: Option<RepoPath>,
    /// The directory a `#[path]` inside it resolves under, or `None` when an enclosing `#[path]` escaped the repository.
    pub path_base: Option<RepoPath>,
}

/// How many source files a module has, when it has not one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, strum::Display)]
pub(crate) enum SourceCount {
    /// None.
    #[strum(serialize = "no")]
    None,
    /// Two.
    #[strum(serialize = "two")]
    Two,
}

/// Why a module could not be followed: no file for it, two, or a file already being loaded.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Unfollowed {
    /// The module has no source file, or two.
    Files {
        /// The file that declares it.
        file: RepoPath,
        /// The module.
        module: ModuleText,
        /// How many files it has.
        count: SourceCount,
    },
    /// The module's file is already being loaded.
    Loading {
        /// The file that declares it.
        file: RepoPath,
        /// The module.
        module: ModuleText,
        /// The file already being loaded.
        target: RepoPath,
    },
}

impl Display for Unfollowed {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::Files {
                file,
                module,
                count,
            } => write!(
                f,
                "{file} declares module `{module}` with {count} source files"
            ),
            Self::Loading {
                file,
                module,
                target,
            } => write!(
                f,
                "{file} declares module `{module}` as {target}, which is already being loaded"
            ),
        }
    }
}

/// One segment of a path as the code writes it, or the name of one module: a name, or a keyword (`crate`, `self`, `super`), or a glob.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ModuleSegment(pub Box<str>);

impl Deref for ModuleSegment {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Display for ModuleSegment {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(&self.0)
    }
}

/// The path of a module relative to its crate's root; the root module is the empty path.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ModulePath(pub Vec<ModuleSegment>);

impl Deref for ModulePath {
    type Target = [ModuleSegment];

    fn deref(&self) -> &[ModuleSegment] {
        &self.0
    }
}

impl Borrow<[ModuleSegment]> for ModulePath {
    fn borrow(&self) -> &[ModuleSegment] {
        &self.0
    }
}

/// A module path as a finding shows it: its segments joined with `::`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ModuleText(pub Box<str>);

impl Display for ModuleText {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(&self.0)
    }
}

/// An inline module block `mod name { … }` that a declaration is written inside.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct EnclosingBlock {
    /// The module's name.
    pub name: ModuleSegment,
    /// The value of its `#[path = "…"]`, when it has one.
    pub path: Section<WrittenPath>,
}

/// One `mod` declaration a file makes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ModDeclaration {
    /// The inline blocks it is written inside, outermost first.
    pub around: Vec<EnclosingBlock>,
    /// The module's name.
    pub name: ModuleSegment,
    /// Whether it is `mod name { … }`, which lives in the file, and not `mod name;`, which lives in another.
    pub body: Body,
    /// The value of its `#[path = "…"]`, when it has one.
    pub path: Section<WrittenPath>,
    /// Whether the module is built always, or only for the package's unit tests.
    pub gate: TestGate,
    /// Who may name the module: its own crate, or the crates that depend on it as well.
    pub reach: Exposure,
}

/// Who may name a module: its own crate alone, unless it is declared `pub`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Exposure {
    /// Its own crate alone: no visibility, or `pub(crate)`, `pub(super)` or `pub(in …)`.
    #[default]
    Crate,
    /// The crates that depend on its crate as well: `pub`.
    Dependents,
}

/// When a module is built: always, or only under `#[cfg(test)]`, for the package's unit tests, with its dev-dependencies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum TestGate {
    /// In every build of its crate.
    #[default]
    Always,
    /// Only under `#[cfg(test)]`.
    Test,
}

/// Whether a module is written inline in its file or in a file of its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Body {
    /// Between braces, in the file that declares it.
    Inline,
    /// In a file of its own.
    #[default]
    File,
}

/// A path a file writes: every `use` target, and every outermost path of two segments or more.
#[derive(Clone, Debug, PartialEq, Eq)]
// a written path as the module tree owns it; its look-alike is the notes' borrowed `WrittenNote`, which is converted to this once
pub(crate) struct WrittenPathRef {
    /// The segments, keywords as written and generic arguments left out; a glob ends in `*`.
    pub segments: Vec<ModuleSegment>,
    /// The names of the inline modules around it, outermost first.
    pub enclosing: Vec<ModuleSegment>,
    /// Where it starts, in bytes.
    pub start: Offset,
    /// Where it ends, in bytes.
    pub end: Offset,
    /// The path as the file writes it, its whitespace left out.
    pub text: ModuleSpelling,
    /// The name a `use` leaf binds in its module: its `as` name, or else its last segment; none for a glob, an `as _` or a path
    /// that is not a `use` leaf.
    pub bound: Option<ModuleSegment>,
    /// Where a `use` leaf binds its name: the innermost block of statements or inline module around it, by its span. None for a path
    /// that is not a `use` leaf and for a `use` written at the top of its file, which binds in the whole file.
    pub scope: Option<ByteSpan>,
}

/// A path as the file writes it from where it starts to where it ends, its whitespace left out: `crate::a::<T>::b`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ModuleSpelling(pub Box<str>);

/// What one source file says about the modules of its crate.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
// what a file says of its modules as the module tree owns it; its look-alike is the notes' borrowed `Note`, which is converted to this once
pub(crate) struct ModuleFacts {
    /// Whether the file parses without errors.
    pub clean: Cleanliness,
    /// The modules it declares, in source order.
    pub declared: Vec<ModDeclaration>,
    /// The paths it writes, in source order.
    pub written: Vec<WrittenPathRef>,
}

/// Whether a file parsed without an error.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Cleanliness {
    /// It did.
    Clean,
    /// It did not.
    #[default]
    Broken,
}

/// Where a declared module lives and where to find its children.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ModuleLocation<'a> {
    /// Path of the current module within its crate.
    pub(crate) module: &'a [ModuleSegment],
    /// Directory relative to which nested modules resolve.
    pub(crate) base: &'a RepoPath,
}

/// Parsed module facts in the same order as the sorted project files.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ModuleSources<'a> {
    /// Repository paths in file-number order.
    pub files: &'a [FilePath],
    /// A missing entry denotes a source with no module facts.
    pub facts: &'a [Option<ModuleFacts>],
}

/// Result of resolving a written module path to the file(s) owning its longest prefix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ModuleResolution<'a> {
    /// Resolved to these owning file(s).
    Resolved(&'a [RepoPath]),
    /// Starts outside the crate or does not resolve in this tree.
    Unresolved,
}

impl<'a> From<Option<&'a [RepoPath]>> for ModuleResolution<'a> {
    fn from(value: Option<&'a [RepoPath]>) -> Self {
        match value {
            Some(files) => Self::Resolved(files),
            None => Self::Unresolved,
        }
    }
}

impl<'a> From<ModuleResolution<'a>> for Option<&'a [RepoPath]> {
    fn from(value: ModuleResolution<'a>) -> Self {
        match value {
            ModuleResolution::Resolved(files) => Some(files),
            ModuleResolution::Unresolved => None,
        }
    }
}

/// Ordered set of known module segment names across a project.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ModuleSegmentSet(pub(crate) BTreeSet<ModuleSegment>);

impl Deref for ModuleSegmentSet {
    type Target = BTreeSet<ModuleSegment>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for ModuleSegmentSet {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<BTreeSet<ModuleSegment>> for ModuleSegmentSet {
    fn from(value: BTreeSet<ModuleSegment>) -> Self {
        Self(value)
    }
}

impl FromIterator<ModuleSegment> for ModuleSegmentSet {
    fn from_iter<I>(iter: I) -> Self
    where
        I: IntoIterator<Item = ModuleSegment>,
    {
        Self(iter.into_iter().collect())
    }
}

/// Ordered sequence of declared module segment names.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ModuleSegmentList(pub(crate) Vec<ModuleSegment>);

impl Deref for ModuleSegmentList {
    type Target = Vec<ModuleSegment>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for ModuleSegmentList {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl IntoIterator for ModuleSegmentList {
    type Item = ModuleSegment;
    type IntoIter = VecIntoIter<ModuleSegment>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl From<Vec<ModuleSegment>> for ModuleSegmentList {
    fn from(value: Vec<ModuleSegment>) -> Self {
        Self(value)
    }
}

/// Deduplicated sequence of unfollowed module declarations.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct UnfollowedModules(pub(crate) Vec<Unfollowed>);

impl Deref for UnfollowedModules {
    type Target = Vec<Unfollowed>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for UnfollowedModules {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl IntoIterator for UnfollowedModules {
    type Item = Unfollowed;
    type IntoIter = VecIntoIter<Unfollowed>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl From<Vec<Unfollowed>> for UnfollowedModules {
    fn from(value: Vec<Unfollowed>) -> Self {
        Self(value)
    }
}
