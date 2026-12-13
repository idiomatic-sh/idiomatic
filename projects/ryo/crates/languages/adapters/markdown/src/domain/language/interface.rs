//! Native file classification.

use ryo_language::{Recognition, SourcePath};

/// Identifies the files handled directly by this language.
pub(crate) trait LanguageServicePort {
    /// Whether the path names a native file.
    #[must_use = "returns whether the language recognizes this path"]
    fn recognizes(&self, path: SourcePath<'_>) -> Recognition;
}
