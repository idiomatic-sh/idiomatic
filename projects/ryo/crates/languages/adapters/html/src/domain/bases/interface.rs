//! Contract for resolving HTML document URLs against `<base href>` or the file path.

use super::types::{LinkTarget, Targeting, Whose};
use ryo_language::author::concepts::targets::types::WrittenTarget;
use ryo_language::author::types::SourcePath;

/// Operations computing a document's effective base and resolving written URLs.
pub(crate) trait BasesServicePort {
    /// Resolves `written` against `at` according to `whose`.
    fn resolved<'a>(
        &self,
        at: &Targeting<'_>,
        written: WrittenTarget<'a>,
        whose: Whose,
    ) -> LinkTarget<'a>;
    /// Computes the document's effective `Targeting` given `file` and optional first `<base href>`.
    fn based<'a>(&self, file: SourcePath<'a>, href: Option<WrittenTarget<'_>>) -> Targeting<'a>;
}
