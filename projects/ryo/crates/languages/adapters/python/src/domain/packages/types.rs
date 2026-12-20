//! The types of the `packages` concept: plain data, public fields and derives, with no constructor and no inherent impl.
use crate::domain::patterns::types::{Directory, Pattern};
use ryo_language::ByteSpan;
use ryo_language::DependencyKind;
use ryo_language::DependencyOrigin;
use ryo_language::FileId;
use ryo_language::Flag;
use ryo_language::Optionality;
use ryo_language::Symbol;
use std::ops::Deref;
use std::ops::DerefMut;
use std::vec::IntoIter as VecIntoIter;

/// The path of a manifest, relative to the root of the repository.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ManifestPath(pub Box<str>);

/// Borrow the parent directory, including the empty repository root.
impl<'a> From<&'a ManifestPath> for Directory<'a> {
    fn from(path: &'a ManifestPath) -> Self {
        Self(
            path.0
                .rsplit_once(crate::domain::patterns::constants::SEPARATOR)
                .map_or(super::constants::ROOT, |(directory, _)| directory),
        )
    }
}

/// A package's name, as the manifest writes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PackageName(pub Box<str>);

/// A package's name as PEP 503 normalizes it: the name two spellings of one package share.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Normalized(pub Box<str>);

/// A requirement as the manifest writes it: `name[extras] (>=1) ; marker`. A requirement that writes a URL or a path and no name of a
/// distribution writes an empty name: ` ; marker`, or nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Written(pub Box<str>);

/// The version a requirement asks for, as the manifest writes it, operators included (`==0.115.0`, `>=1,<2`, Poetry's `^1.2`);
/// empty when it asks for none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Specifier(pub Box<str>);

/// A revision of a git repository, as the manifest writes it: a branch's name, a tag, or a commit; empty when it names none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Revision(pub Box<str>);

/// The revision of a git repository a requirement or a source names, by what the manifest says it is: a `branch`, a `tag`, or a
/// `rev` (Pipenv's `ref`, the `@` of a git URL) that may be any of them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Checkout {
    /// The branch.
    pub branch: Revision,
    /// The tag.
    pub tag: Revision,
    /// A revision not said to be a branch or a tag.
    pub revision: Revision,
}

/// The versions of Python a requirement applies under, as the manifest writes them on it (Poetry's `python = "^3.8"`); empty when it
/// writes none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Interpreter(pub Box<str>);

/// What the manifest puts in the place of a requirement, as it writes it: a requirement of uv's `override-dependencies`; empty when
/// nothing does.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Replacement(pub Box<str>);

/// The condition a requirement carries after its `;`, as written; empty when it carries none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Marker(pub Box<str>);

/// What the tool said of a manifest it could not read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Reason(pub Box<str>);

/// Why a relation is read only in part: a manifest that was refused, with what the tool said, or an import that names a module of the
/// repository no file is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Cause(pub Box<str>);

/// What a manifest says of the package it declares, if it declares one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Naming {
    /// The package's name, as written.
    Named(PackageName),
    /// The manifest declares no package: it holds settings, or a workspace alone.
    Unnamed,
}

/// A directory of the repository, relative to its root and normalized (no `.`, no `..`); empty for the root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PackageLocation(pub Box<str>);

/// Where a requirement says the package it needs is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Reference {
    /// By its name, which the written requirement holds.
    Named,
    /// In a directory of the repository.
    Located(PackageLocation),
    /// Somewhere the manifest does not let the repository name: a URL, a path outside the repository. It matches no package.
    Unresolvable,
}

/// A package whose requirement the manifest sends to a directory: the name stays, the place it is found at changes. A package with
/// several sources has a redirect for each.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Redirect {
    /// The package it is about, as written.
    pub name: PackageName,
    /// The directory it is found in; none when the source is no path, or a path outside the repository, which matches no package of it.
    pub location: Option<PackageLocation>,
    /// Where the source says the package comes from.
    pub origin: DependencyOrigin,
    /// The condition under which the source is the one used, as written; empty when it carries none.
    pub marker: Marker,
    /// The revision of its git repository the source names.
    pub checkout: Checkout,
}

/// A requirement of a package, as the manifest writes it, with the table it is in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Requirement {
    /// The requirement, as the manifest writes it.
    pub written: Written,
    /// How the package needs it, from the table it is in.
    pub kind: DependencyKind,
    /// Whether it is needed only when asked for.
    pub optional: Optionality,
    /// Where it says the package is.
    pub reference: Reference,
    /// Where it says the package comes from, before a source the manifest gives it elsewhere sends it on.
    pub origin: DependencyOrigin,
    /// The version it asks for, as the manifest writes it.
    pub specifier: Specifier,
    /// Whether that version requirement admits one version only, read in the grammar of the manifest that writes it.
    pub exact: Flag,
    /// The revision of a git repository it names.
    pub checkout: Checkout,
    /// The versions of Python it applies under, as written on it.
    pub interpreter: Interpreter,
}

/// What one manifest declares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Declared {
    /// The package it declares.
    pub name: Naming,
    /// The patterns of the directories of the workspace's members, from the manifest's directory.
    pub members: Vec<Pattern>,
    /// The patterns of the directories the workspace leaves out.
    pub excludes: Vec<Pattern>,
    /// What the package needs.
    pub requirements: Vec<Requirement>,
    /// The requirements the manifest sends to a directory.
    pub sources: Vec<Redirect>,
    /// The requirements the manifest puts in the place of every requirement of the same name of its workspace, as written.
    pub overrides: Vec<Written>,
}

/// A package of the repository: where its manifest is and what it declares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Package {
    /// The manifest.
    pub manifest: ManifestPath,
    /// What the manifest declares.
    pub declared: Declared,
}

/// A manifest that could not be read, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PythonManifestRefusal {
    /// The manifest.
    pub manifest: ManifestPath,
    /// What the tool said.
    pub reason: Reason,
}

/// The packages of a repository, in the order of their manifests' paths, and the manifests that could not be read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PackageSet {
    /// The manifests that declare a package or a workspace.
    pub packages: Vec<Package>,
    /// The manifests the tool refused.
    pub refused: Vec<PythonManifestRefusal>,
}

/// Written and normalized spellings are either both known or share one unknown term.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DependencyName {
    /// A named distribution.
    Named {
        /// The spelling from the requirement or the located package.
        binding: PackageName,
        /// The canonical distribution name.
        package: Normalized,
    },
    /// A path or URL without a distribution name.
    Unnamed(Symbol),
}

/// A requirement of a package, on another package of the repository or on one outside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Dependency {
    /// The manifest of the package that needs.
    pub source: ManifestPath,
    /// The manifest of the package needed; none when the repository does not hold it.
    pub target: Option<ManifestPath>,
    /// Distribution identity, including an explicit unnamed requirement.
    pub name: DependencyName,
    /// Where the manifest says the package comes from.
    pub origin: DependencyOrigin,
    /// How it is needed.
    pub kind: DependencyKind,
    /// The marker, as written.
    pub condition: Marker,
    /// Whether it is needed only when asked for.
    pub optional: Optionality,
    /// The version it asks for, as the manifest writes it; empty when it asks for none.
    pub requirement: Specifier,
    /// Whether that version requirement admits one version only.
    pub exact: Flag,
    /// The revision of a git repository it names, or its source names.
    pub checkout: Checkout,
    /// The versions of Python it applies under, as written on it.
    pub interpreter: Interpreter,
    /// What its workspace puts in its place, as written.
    pub replacement: Replacement,
}

/// What a requirement says: the name as written, the same normalized, and the marker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Parsed {
    /// The name as written.
    pub written: PackageName,
    /// The name, normalized.
    pub name: Normalized,
    /// The marker as written.
    pub marker: Marker,
}

/// Where a requirement sends its package: a package of the repository, or none, with the condition its source adds to the requirement's
/// own and where that source says the package comes from.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PackageTarget<'a> {
    /// The package of the repository the requirement resolves to; none for one outside it.
    pub package: Option<&'a Package>,
    /// The environment marker the source adds to the requirement's own, when it adds one.
    pub condition: Option<&'a Marker>,
    /// Where the source says the package comes from.
    pub origin: DependencyOrigin,
    /// The revision of a git repository the source names, when the requirement has one.
    pub checkout: Option<&'a Checkout>,
}

/// A requirement between two manifests the run lists, as the relation `package_dependency` writes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Wiring {
    /// The file of the manifest of the package that needs.
    pub source: FileId,
    /// The file of the manifest of the package needed.
    pub target: FileId,
    /// What the requirement is.
    pub dependency: Dependency,
}

/// A workspace and one of its members, as the relation `workspace_member` writes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WorkspaceMembership {
    /// The file of the manifest of the workspace.
    pub workspace: FileId,
    /// The file of the manifest of the member.
    pub package: FileId,
}

/// A file of the run and the manifest of its package, as the relation `file_package` writes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FilePlacement {
    /// The file.
    pub path: FileId,
    /// The file of the manifest of its package.
    pub package: FileId,
}

/// What a reader of the project writes its rows from: the rows themselves, and the manifests that were refused, for which the relation is
/// read only in part.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Wired<Row> {
    /// The rows.
    pub rows: Vec<Row>,
    /// Why each manifest the tool refused is missing from them.
    pub refused: Vec<Cause>,
}

impl<Row> Default for Wired<Row> {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            refused: Vec::new(),
        }
    }
}

/// Which metadata result the caller requested from an existing manifest read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MetadataDemand {
    /// Dependency projection alone; do not perform additional metadata validation.
    Projection,
    /// Standard project-metadata diagnostics alone; do not project dependencies.
    Diagnostics,
    /// Both independent outputs from the same parsed document.
    Both,
}
/// The stage that produced a metadata diagnostic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    /// The source is not valid TOML.
    Parse,
    /// TOML parsed, but a metadata schema or typed value was rejected.
    Validation,
}
/// A location supplied by the actual parser/schema error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Location {
    /// An actual source byte range retained by the deserializer.
    Span(ByteSpan),
    /// The error genuinely supplied no finer location; this means file origin, not guessed offsets.
    FileOrigin,
}
/// One metadata diagnostic and its original detail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ManifestDiagnostic {
    /// Parsing and metadata failures remain distinguishable.
    pub phase: Phase,
    /// Source mapping, without fabricated AST nodes.
    pub location: Location,
    /// Original parser or schema diagnostic detail.
    pub message: Reason,
}
/// A requested validator's observed diagnostics, independently of dependency projection.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Validation {
    /// Actual diagnostics, including syntax rejection before metadata validation could run.
    pub diagnostics: Vec<ManifestDiagnostic>,
    /// A validator/mapping failure makes absence of further diagnostics unknown.
    pub incomplete: Option<Reason>,
}

/// Outcome of locating a manifest path among the files listed for a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ManifestFileMatch {
    /// The manifest path appears among the run's files.
    Matched(FileId),
    /// The manifest path is not listed among the run's files.
    Unlisted,
}

impl From<Option<FileId>> for ManifestFileMatch {
    fn from(value: Option<FileId>) -> Self {
        match value {
            Some(file) => Self::Matched(file),
            None => Self::Unlisted,
        }
    }
}

impl From<ManifestFileMatch> for Option<FileId> {
    fn from(value: ManifestFileMatch) -> Self {
        match value {
            ManifestFileMatch::Matched(file) => Some(file),
            ManifestFileMatch::Unlisted => None,
        }
    }
}

/// Refusal causes reported for manifests the tool could not read.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RefusalCauses(pub Vec<Cause>);

impl Deref for RefusalCauses {
    type Target = Vec<Cause>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for RefusalCauses {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<Cause>> for RefusalCauses {
    fn from(value: Vec<Cause>) -> Self {
        Self(value)
    }
}

impl From<RefusalCauses> for Vec<Cause> {
    fn from(value: RefusalCauses) -> Self {
        value.0
    }
}

/// Resolved dependencies across a package set.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PackageDependencies(pub Vec<Dependency>);

impl Deref for PackageDependencies {
    type Target = Vec<Dependency>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for PackageDependencies {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<Dependency>> for PackageDependencies {
    fn from(value: Vec<Dependency>) -> Self {
        Self(value)
    }
}

impl IntoIterator for PackageDependencies {
    type Item = Dependency;
    type IntoIter = VecIntoIter<Dependency>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

/// Collection of manifest-derived packages before or after directory merging.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PackageList(pub Vec<Package>);

impl Deref for PackageList {
    type Target = Vec<Package>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for PackageList {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<Package>> for PackageList {
    fn from(value: Vec<Package>) -> Self {
        Self(value)
    }
}

impl From<PackageList> for Vec<Package> {
    fn from(value: PackageList) -> Self {
        value.0
    }
}

impl IntoIterator for PackageList {
    type Item = Package;
    type IntoIter = VecIntoIter<Package>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

/// Validation for a real requested manifest file, numbered by the project request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FileValidation {
    /// Existing requested file identity, never an invented manifest index.
    pub file: FileId,
    /// Independent validation result.
    pub validation: Validation,
}

/// Complete primary validation results and explicit unknown validation work.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ManifestValidations {
    /// Primary files for which the validator ran.
    pub files: Vec<FileValidation>,
    /// Missing validators or unrepresentable file identities cannot imply known absence.
    pub incomplete: Vec<Reason>,
}
