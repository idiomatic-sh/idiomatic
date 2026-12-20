//! Resolve Python imports against a repository snapshot.

use super::types::Linked;
use crate::domain::fact_notes::types::PythonFileNote;
use crate::domain::packages::types::PackageSet;
use ryo_language::author::types::FilePath;

/// One whole-project operation over notes and manifest data.
pub(crate) trait LinksServicePort {
    /// How the Python files of the run link to one another, from the notes the parse left of each, in the order of `files`, none for a file
    /// it left none of, and the packages the manifests declared.
    #[must_use = "returns a value that should be used by the caller"]
    fn linked(&self, files: &[FilePath], notes: &[PythonFileNote], packages: PackageSet) -> Linked;
}
