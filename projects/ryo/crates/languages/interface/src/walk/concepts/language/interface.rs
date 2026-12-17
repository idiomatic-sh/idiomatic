//! Classifies native source paths before the walk opens a file.
use crate::author::types::SourcePath;
use crate::connection::types::Recognition;
/// Classifies native source paths before the walk opens a file.
pub trait LanguageServicePort {
    /// Reports whether the provider reads this path directly.
    #[must_use = "returns whether the language recognizes this path"]
    fn recognizes(&self, path: SourcePath<'_>) -> Recognition;
}
