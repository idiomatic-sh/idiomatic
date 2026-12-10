//! Contract for locating `@import` and `url()` target tokens, owners, and import specifiers.

use crate::domain::file_view::types::{Syntax, TextBuffer, TextRange};
use ryo_language::{Flag, NameText, Position, SourcePath};

/// Operations identifying CSS target tokens and their owning rules or declarations.
pub(crate) trait WalkedTargets {
    /// Returns the token carrying what the `url()` or url-token at `at` points at, if decoded.
    fn url_token(&self, syntax: &Syntax<'_>, at: Position) -> Option<Position>;

    /// Returns the token carrying what the `@import` at `at` imports, if decoded.
    fn import_token(&self, syntax: &Syntax<'_>, at: Position) -> Option<Position>;

    /// Returns `Some(at)` if the `url()` at `at` is a reference outside `@import` and `@namespace`.
    fn reference(&self, syntax: &Syntax<'_>, at: Position) -> Option<Position>;

    /// Returns the nearest rule or declaration owning `at`, or the stylesheet root.
    fn owner(&self, syntax: &Syntax<'_>, at: Position) -> Position;

    /// Reports whether the string token at `at` is the import specifier of an `@import` rule.
    fn specifier(&self, syntax: &Syntax<'_>, at: Position) -> Flag;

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
