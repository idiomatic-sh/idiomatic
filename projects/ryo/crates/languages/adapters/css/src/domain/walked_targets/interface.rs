//! Contract for locating `@import` and `url()` target tokens, owners, and import specifiers.

use crate::domain::file_view::types::{Syntax, TextBuffer, TextRange};
use ryo_language::{Flag, NameText, Position, SourcePath};

/// Operations identifying CSS target tokens and their owning rules or declarations.
pub(crate) trait WalkedTargets {
    /// A batch writer sharing the enclosing relation's worker kit.
    type Writer<'i, I: ryo_language::Instruments + 'i>: WriteTargets;
    /// Borrow instruments for a file request, leaving individual token reads stateless.
    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments;

    /// Returns the token carrying what the `@import` at `at` imports, if decoded.
    fn import_token(
        &self,
        syntax: &Syntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Position>;

    /// Returns `Some(at)` if the `url()` at `at` is a reference outside `@import` and `@namespace`.
    fn reference(
        &self,
        syntax: &Syntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Position>;

    /// Reports whether the string token at `at` is the import specifier of an `@import` rule.
    fn specifier(
        &self,
        syntax: &Syntax<'_, impl ryo_language::Instruments>,
        at: Position,
        rule: Position,
    ) -> Flag;

    /// Resolves `written` relative to `located` into `out`, reusing scratch buffers with zero allocations.
    fn resolve_target_into(
        &self,
        located: SourcePath<'_>,
        written: NameText<'_>,
        out: &mut TextBuffer,
        joined: &mut TextBuffer,
        parts: &mut Vec<TextRange>,
    );
}

/// Stream the targets of one requested CSS relation.
pub(crate) trait WriteTargets {
    /// Emit decoded URL rows for both token forms in one file batch.
    fn urls<'a>(
        &self,
        syntax: &Syntax<'a, impl ryo_language::Instruments>,
        visit: impl FnMut(Position, NameText<'a>),
    );
    /// Emit decoded strings with their enclosing owners in one file batch.
    fn string_owners<'a>(
        &self,
        syntax: &Syntax<'a, impl ryo_language::Instruments>,
        visit: impl FnMut(Position, Position, NameText<'a>),
    );
    /// Write reference rows from the walked stylesheet.
    fn reference_rows(
        &self,
        syntax: Syntax<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::ReferenceRow>,
    );
    /// Write static import rows from the walked stylesheet.
    fn static_import_rows(
        &self,
        syntax: Syntax<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::StaticImportRow>,
    );
    /// Write string literal rows from the walked stylesheet.
    fn string_literal_rows(
        &self,
        syntax: Syntax<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::StringLiteralRow>,
    );
}
