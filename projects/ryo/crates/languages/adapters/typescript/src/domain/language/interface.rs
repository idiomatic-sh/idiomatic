//! Native file classification.

use crate::domain::syntax::types::{Dialect, Scripting, Stretch};
use ryo_language::ByteSlice;
use ryo_language::{Recognition, SourcePath};

/// Identifies the files handled directly by this language.
pub(crate) trait LanguageServicePort {
    /// Whether the path names a native file.
    #[must_use = "returns whether the language recognizes this path"]
    fn recognizes(&self, path: SourcePath<'_>) -> Recognition;
    /// The dialect the file at `path` is read in, as TypeScript reads its extension.
    #[must_use = "returns the TypeScript or JavaScript dialect for this path"]
    fn dialect(&self, path: SourcePath<'_>) -> Dialect;
    /// How a file is recognised: the language reads the files it owns, and a file of another format with a block of script.
    #[must_use = "returns the recognition verdict"]
    fn recognized(&self, path: SourcePath<'_>, blocks: Option<&[Stretch<'_>]>) -> Recognition;
    /// How the file at `path` is read: as it is, or as a script buffer synthesized from embedded blocks.
    #[must_use = "returns how the file bytes should be parsed"]
    fn reading_of(
        &self,
        path: SourcePath<'_>,
        bytes: ByteSlice<'_>,
        blocks: Option<&[Stretch<'_>]>,
    ) -> Scripting;
}
