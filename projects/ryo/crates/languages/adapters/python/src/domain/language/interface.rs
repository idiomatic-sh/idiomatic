//! Native file classification.

use ryo_language::{Recognition, SourcePath};

/// Identifies the files handled directly by this language.
pub(crate) trait LanguageServicePort {
    /// Whether the path names a native file.
    #[must_use = "returns whether the language recognizes this path"]
    fn recognizes(&self, path: SourcePath<'_>) -> Recognition;
    /// Declared Python project inputs belong to the project reader even under explicit source selection.
    #[must_use = "returns a value that should be used by the caller"]
    fn primary_role(
        &self,
        path: SourcePath<'_>,
        manifests: &[ryo_language::ManifestName],
    ) -> ryo_language::PrimaryFileRole;
}
