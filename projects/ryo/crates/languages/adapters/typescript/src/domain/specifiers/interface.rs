//! Probe paths and normalize a relative module reference.
use super::types::{FilePlace, NormalizedCandidate, ProbedFile};
use crate::domain::packages::types::{Directory, RepositoryPath};
use ryo_language::FileId;
use ryo_language::author::types::FilePath;
/// TypeScript file numbering, normalization and extension probes.
pub(crate) trait SpecifiersServicePort {
    /// Converts `place` to its `FileId`.
    fn file_id(&self, place: FilePlace) -> FileId;
    /// Resolves `path` from `base` without leaving the repository root.
    fn normalized(&self, base: Directory<'_>, path: RepositoryPath<'_>) -> NormalizedCandidate;
    /// Probes TypeScript/JavaScript extensions and `index.*` for `path` in `files`.
    fn probed(&self, files: &[FilePath], path: RepositoryPath<'_>) -> ProbedFile;
}
