//! Contract for the `package_index` domain concept.

use std::collections::{BTreeMap, BTreeSet};

use super::types::Index;
use crate::domain::paths::types::RepoPath;
use ryo_language::FilePath;

/// Operations provided by the `package_index` domain concept.
pub(crate) trait PackageIndex {
    /// The packages among `files`: the manifests, each with the roots Cargo declares for it, `roots` by package directory.
    fn index(
        &self,
        files: &BTreeSet<RepoPath>,
        roots: &BTreeMap<RepoPath, BTreeSet<RepoPath>>,
    ) -> Index;

    /// The package `file` belongs to: the innermost one whose directory holds it. A target a package declares outside its own
    /// directory brings that target's directory into the package, as deep as it lies; a package's own directory wins a tie.
    fn package_of<'a>(&self, index: &'a Index, file: &RepoPath) -> Option<&'a RepoPath>;

    /// The files that belong to some package: all but those under a directory a workspace writes its outputs to.
    fn kept_files(&self, files: &[FilePath], outputs: &[RepoPath]) -> BTreeSet<RepoPath>;
}
