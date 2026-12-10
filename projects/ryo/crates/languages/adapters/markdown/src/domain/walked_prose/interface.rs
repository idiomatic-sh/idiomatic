//! Contract for reading normalized prose runs, heading titles, and decoded code over a walked file.

use crate::domain::file_view::types::{MarkdownSyntax, RowText};
use crate::domain::inline_prose::types::Wording;
use ryo_language::Position;

/// Operations reading text runs and decoded code from a walked Markdown file.
pub(crate) trait WalkedProse {
    /// Whether the run at `at` holds at least one word.
    fn has_words(&self, syntax: &MarkdownSyntax<'_>, at: Position) -> Wording;

    /// Writes the words of the run at `at`, code masked, into `out`.
    fn run_text(&self, syntax: &MarkdownSyntax<'_>, at: Position, out: &mut RowText);

    /// Writes the words of the heading at `at`, inline code read, into `out`.
    fn section_text(&self, syntax: &MarkdownSyntax<'_>, at: Position, out: &mut RowText);

    /// Writes the decoded code of the block or span at `at` into `out`.
    fn code_text(&self, syntax: &MarkdownSyntax<'_>, at: Position, out: &mut RowText);
}
