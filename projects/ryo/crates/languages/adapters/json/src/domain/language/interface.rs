//! Native file classification.

use crate::domain::syntax::types::Dialect;
use ryo_language::{Recognition, SourcePath};

/// Identifies the files handled directly by this language.
pub(crate) trait LanguageServicePort {
    /// Whether the path names a native file.
    #[must_use = "returns whether the language recognizes this path"]
    fn recognizes(&self, path: SourcePath<'_>) -> Recognition;
    /// How the file at `path` is read, as TypeScript and VS Code read it: a `.jsonc` or `.code-workspace` file, `tsconfig.json`, `jsconfig.json`, the
    /// configurations named like them, and `.babelrc`, `.eslintrc` and `.swcrc` are json with comments; every other file is json as the standard defines it.
    #[must_use = "returns the JSON dialect for the file path"]
    fn dialect(&self, path: SourcePath<'_>) -> Dialect;
}
