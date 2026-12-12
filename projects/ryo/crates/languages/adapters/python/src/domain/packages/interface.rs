//! The `packages` concept's interface.

use super::types::{
    Cause, FilePlacement, ManifestPath, Normalized, PackageMembership, PackageName, PackageSet,
    Parsed, Reference, Specifier, Wired, WorkspaceMembership, Written,
};
use crate::domain::patterns::types::{Directory, PatternPart};

/// The `packages` concept interface.
pub(crate) trait Packages {
    /// Repository reader bound to the project worker.
    type Reader<'i, I: ryo_language::Instruments + 'i>: ReadPackages;

    /// Borrow the worker's instruments for a manifest relation.
    fn reader<'i, I>(&self, instruments: &'i I) -> Self::Reader<'i, I>
    where
        I: ryo_language::Instruments;

    /// A name as PEP 503 normalizes it.
    #[must_use = "returns a value that should be used by the caller"]
    fn normalized(&self, name: &PackageName) -> Normalized;

    /// Where the URL `url` says a package comes from: a git repository for `git+`, a path for `file:`, an archive for any other.
    #[must_use = "returns a value that should be used by the caller"]
    fn url_origin(&self, url: PatternPart<'_>) -> ryo_language::DependencyOrigin;

    /// Where a PEP 508 requirement says its package comes from: the URL of its direct reference (`name @ url`), else the registry.
    #[must_use = "returns a value that should be used by the caller"]
    fn origin_of(&self, requirement: &Written) -> ryo_language::DependencyOrigin;

    /// What a requirement names, and the marker it carries.
    #[must_use = "returns a value that should be used by the caller"]
    fn parsed(&self, requirement: &Written) -> Parsed;

    /// The version a PEP 508 requirement asks for, as written: what follows its name and its extras, up to its marker, without the
    /// parentheses it may be enclosed in. Empty for a requirement that asks for none, or that names a URL (`name @ url`).
    #[must_use = "returns a value that should be used by the caller"]
    fn specifier_of(&self, requirement: &Written) -> Specifier;

    /// The directory of a manifest: all of its path but the last part; empty for a manifest at the root.
    #[must_use = "returns a value that should be used by the caller"]
    fn directory_of<'a>(&self, manifest: &'a ManifestPath) -> Directory<'a>;

    /// The directory `relative` names from `directory`, as a requirement's reference: located when it stays inside the repository, else
    /// unresolvable.
    #[must_use = "returns a value that should be used by the caller"]
    fn locating(&self, directory: Directory<'_>, relative: PatternPart<'_>) -> Reference;

    /// The packages the workspaces hold: those whose directory a pattern of `members` names, less those a pattern of `excludes` names,
    /// patterns taken from the directory of the workspace's manifest.
    #[must_use = "returns a value that should be used by the caller"]
    fn members_of(&self, packages: &PackageSet) -> Vec<PackageMembership>;

    /// The number of the file of the manifest `manifest` among the files of the run, which are in the order of their paths.
    #[must_use = "returns a value that should be used by the caller"]
    fn file_of(
        &self,
        files: &[ryo_language::FilePath],
        manifest: &ManifestPath,
    ) -> Option<ryo_language::FileId>;

    /// The name `text` as a name made after the files were read: the manifests' texts are in no file's bytes.
    fn named(
        &self,
        symbols: &mut ryo_language::Symbols,
        text: ryo_language::NameText<'_>,
    ) -> ryo_language::Symbol;

    /// The causes for which the project is read only in part: each manifest the tool refused, with what it said.
    fn causes_of(&self, packages: &PackageSet) -> Vec<Cause>;
}

/// Read one requested manifest relation across the repository.
pub(crate) trait ReadPackages {
    /// The members of the workspaces, as the rows of `workspace_member`.
    #[must_use = "returns a value that should be used by the caller"]
    fn holdings_in(
        &self,
        files: &[ryo_language::FilePath],
        packages: &PackageSet,
    ) -> Wired<WorkspaceMembership>;

    /// The package of each file of the run, as the rows of `file_package`: the one whose directory is the nearest above the file, or the
    /// file's own directory.
    #[must_use = "returns a value that should be used by the caller"]
    fn placed_in(
        &self,
        files: &[ryo_language::FilePath],
        packages: &PackageSet,
    ) -> Wired<FilePlacement>;
}
