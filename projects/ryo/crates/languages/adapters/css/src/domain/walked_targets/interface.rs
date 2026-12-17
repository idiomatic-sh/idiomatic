//! Contract for locating `@import` and `url()` target tokens, owners, and import specifiers.
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::ReferenceRow;
use ryo_language::StaticImportRow;
use ryo_language::StringLiteralRow;

use crate::domain::file_view::types::{Syntax, TextBuffer, TextRange};
use ryo_language::NameText;
use ryo_language::author::types::SourcePath;

/// Operations identifying CSS target tokens and their owning rules or declarations.
/// Each row stream measures individual pulls through the first exhausted pull.
pub(crate) trait WalkedTargetsServicePort<I: Instruments>: Send + Sync + 'static {
    /// Resolves `written` relative to `located` into `out`, reusing scratch buffers with zero allocations.
    fn resolve_target_into(
        &self,
        located: SourcePath<'_>,
        written: NameText<'_>,
        out: &mut TextBuffer,
        joined: &mut TextBuffer,
        parts: &mut Vec<TextRange>,
    );

    /// Stream reference rows from the walked stylesheet.
    fn reference_rows<'a>(
        &'a self,
        syntax: Syntax<'a>,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = ReferenceRow> + 'a;
    /// Stream static import rows from the walked stylesheet.
    fn static_import_rows<'a>(
        &'a self,
        syntax: Syntax<'a>,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = StaticImportRow> + 'a;
    /// Stream string literal rows from the walked stylesheet.
    fn string_literal_rows<'a>(
        &'a self,
        syntax: Syntax<'a>,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = StringLiteralRow> + 'a;
}
