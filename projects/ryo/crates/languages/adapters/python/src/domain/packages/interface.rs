//! The `packages` concept's interface.
use super::types::{
    FilePlacement, ManifestFileMatch, ManifestPath, Normalized, PackageName, PackageSet, Parsed,
    Reference, RefusalCauses, Specifier, Wired, WorkspaceMembership, Written,
};
use crate::domain::patterns::types::{Directory, PackageMemberships, PatternPart};
use ryo_language::DependencyOrigin;
use ryo_language::author::types::FilePath;

/// The `packages` concept interface.
pub(crate) trait PackagesServicePort {
    /// A name as PEP 503 normalizes it.
    #[must_use = "returns a value that should be used by the caller"]
    fn normalized(&self, name: &PackageName) -> Normalized;

    /// Where the URL `url` says a package comes from: a git repository for `git+`, a path for `file:`, an archive for any other.
    #[must_use = "returns a value that should be used by the caller"]
    fn url_origin(&self, url: PatternPart<'_>) -> DependencyOrigin;

    /// Where a PEP 508 requirement says its package comes from: the URL of its direct reference (`name @ url`), else the registry.
    #[must_use = "returns a value that should be used by the caller"]
    fn origin_of(&self, requirement: &Written) -> DependencyOrigin;

    /// What a requirement names, and the marker it carries.
    #[must_use = "returns a value that should be used by the caller"]
    fn parsed(&self, requirement: &Written) -> Parsed;

    /// The version a PEP 508 requirement asks for, as written: what follows its name and its extras, up to its marker, without the
    /// parentheses it may be enclosed in. Empty for a requirement that asks for none, or that names a URL (`name @ url`).
    #[must_use = "returns a value that should be used by the caller"]
    fn specifier_of(&self, requirement: &Written) -> Specifier;

    /// The directory `relative` names from `directory`, as a requirement's reference: located when it stays inside the repository, else
    /// unresolvable.
    #[must_use = "returns a value that should be used by the caller"]
    fn locating(&self, directory: Directory<'_>, relative: PatternPart<'_>) -> Reference;

    /// The number of the file of the manifest `manifest` among the files of the run, which are in the order of their paths.
    #[must_use = "returns a value that should be used by the caller"]
    fn file_of(&self, files: &[FilePath], manifest: &ManifestPath) -> ManifestFileMatch;

    /// The causes for which the project is read only in part: each manifest the tool refused, with what it said.
    fn causes_of(&self, packages: &PackageSet) -> RefusalCauses;

    /// Manifest identities for applying overrides from the workspace root.
    fn members_of(&self, packages: &PackageSet) -> PackageMemberships<ManifestPath>;

    /// The members of the workspaces, as the rows of `workspace_member`.
    #[must_use = "returns a value that should be used by the caller"]
    fn holdings_in(&self, files: &[FilePath], packages: &PackageSet) -> Wired<WorkspaceMembership>;

    /// The package of each file of the run, as the rows of `file_package`: the one whose directory is the nearest above the file, or the
    /// file's own directory.
    #[must_use = "returns a value that should be used by the caller"]
    fn placed_in(&self, files: &[FilePath], packages: &PackageSet) -> Wired<FilePlacement>;
}
