//! Native file classification.

use super::types::GoFileKind;
use ryo_language::{Recognition, SourcePath};

/// Identifies the files handled directly by this language.
pub(crate) trait LanguageServicePort {
    /// Whether the path names a native file.
    #[must_use = "returns whether the language recognizes this path"]
    fn recognizes(&self, path: SourcePath<'_>) -> Recognition;
    /// Which of the language's files `path` names: a source ending in the language's extension, a module's `go.mod`, or neither.
    #[must_use = "returns which Go file category the path matches"]
    fn file_of(&self, path: SourcePath<'_>) -> GoFileKind;
}
