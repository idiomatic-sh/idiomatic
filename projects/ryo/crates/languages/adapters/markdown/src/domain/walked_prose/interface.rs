//! Contract for reading normalized prose runs, heading titles, and decoded code over a walked file.
use crate::domain::file_view::types::{MarkdownSyntax, RowText, SectionedFile};
use ryo_language::DefinesRow;
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::Position;
use ryo_language::ProseRow;
use ryo_language::StringLiteralRow;

/// Operations reading text runs and decoded code from a walked Markdown file.
pub(crate) trait WalkedProseServicePort<I: Instruments>:
    Clone + Send + Sync + 'static
{
    /// Stream defines rows for one Markdown document.
    fn defines_rows<'a>(
        &'a self,
        document: SectionedFile<'a>,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = DefinesRow> + 'a;
    /// Stream prose rows for one Markdown document.
    fn prose_rows<'a>(
        &'a self,
        document: SectionedFile<'a>,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = ProseRow> + 'a;
    /// Stream string literal rows for one Markdown document.
    fn string_literal_rows<'a>(
        &'a self,
        syntax: MarkdownSyntax<'a>,
        text: &'a mut RowText,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = StringLiteralRow> + 'a;
    /// Writes the decoded code of the block or span at `at` into `out`.
    fn code_text(&self, syntax: &MarkdownSyntax<'_>, at: Position, out: &mut RowText);
}
