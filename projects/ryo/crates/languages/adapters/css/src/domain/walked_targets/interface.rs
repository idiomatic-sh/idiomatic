//! Contract for locating `@import` and `url()` target tokens, owners, and import specifiers.

use crate::domain::file_view::types::{Syntax, TextBuffer, TextRange};
use ryo_language::{NameText, SourcePath};

/// Operations identifying CSS target tokens and their owning rules or declarations.
pub(crate) trait WalkedTargetsServicePort<I: ryo_language::Instruments>:
    Send + Sync + 'static
{
    /// Resolves `written` relative to `located` into `out`, reusing scratch buffers with zero allocations.
    fn resolve_target_into(
        &self,
        located: SourcePath<'_>,
        written: NameText<'_>,
        out: &mut TextBuffer,
        joined: &mut TextBuffer,
        parts: &mut Vec<TextRange>,
    );

    /// Write reference rows from the walked stylesheet.
    fn reference_rows(
        &self,
        syntax: Syntax<'_, I>,
        words: &mut ryo_language::Dictionary<I>,
        rows: &mut impl ryo_language::Rows<ryo_language::ReferenceRow>,
    );
    /// Write static import rows from the walked stylesheet.
    fn static_import_rows(
        &self,
        syntax: Syntax<'_, I>,
        words: &mut ryo_language::Dictionary<I>,
        rows: &mut impl ryo_language::Rows<ryo_language::StaticImportRow>,
    );
    /// Write string literal rows from the walked stylesheet.
    fn string_literal_rows(
        &self,
        syntax: Syntax<'_, I>,
        words: &mut ryo_language::Dictionary<I>,
        rows: &mut impl ryo_language::Rows<ryo_language::StringLiteralRow>,
    );
}
