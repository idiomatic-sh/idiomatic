//! Contract for classifying inline Markdown elements during prose extraction.

use super::types::{Inline, Wording};
use crate::domain::file_view::types::{MarkdownSyntax, RowText};
use crate::domain::syntax::types::Kind;
use ryo_language::Position;

/// Operations classifying Markdown syntax kinds for prose runs.
pub(crate) trait InlineProse {
    /// Classifies how an inline element of kind `of` contributes to a prose run.
    fn inline_of(&self, of: Kind) -> Inline;
    /// Whether the run at `at` holds at least one word.
    fn has_words(
        &self,
        syntax: &MarkdownSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Wording;

    /// Writes the words of the run at `at`, code masked, into `out`.
    fn run_text(
        &self,
        syntax: &MarkdownSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
        out: &mut RowText,
    );

    /// Writes the words of the heading at `at`, inline code read, into `out`.
    fn section_text(
        &self,
        syntax: &MarkdownSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
        out: &mut RowText,
    );

    /// Read each nonempty prose run, reusing a single scratch string.
    fn visit_runs(
        &self,
        syntax: &MarkdownSyntax<'_, impl ryo_language::Instruments>,
        text: &mut RowText,
        visit: impl FnMut(Position, &RowText),
    );
}
