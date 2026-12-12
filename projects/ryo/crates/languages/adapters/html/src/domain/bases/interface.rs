//! Contract for resolving HTML document URLs against `<base href>` or the file path.

use super::types::{Targeting, UrlBuffer, Whose};
use ryo_language::{NameText, SourcePath, WrittenTarget};

/// Operations computing a document's effective base and resolving written URLs.
pub(crate) trait Bases {
    /// Document base reader bound to the provider kit.
    type Reader<I: ryo_language::Instruments>: ReadBase;
    /// Bind the document operation at provider construction.
    fn reader<I>(&self, instruments: I) -> Self::Reader<I>
    where
        I: ryo_language::Instruments;

    /// Resolves `written` against `at` according to `whose`, reusing `scratch` when an owned buffer is needed.
    fn resolved<'a>(
        &self,
        at: &Targeting<'_>,
        written: WrittenTarget<'a>,
        whose: Whose,
        scratch: &'a mut UrlBuffer,
    ) -> NameText<'a>;
}

/// Select the address against which the document's relative URLs will resolve.
pub(crate) trait ReadBase {
    /// Computes the document's effective `Targeting` given `file` and optional first `<base href>`.
    fn based<'a>(&self, file: SourcePath<'a>, href: Option<WrittenTarget<'_>>) -> Targeting<'a>;
}
