//! Contract for reading normalized prose runs, heading titles, and decoded code over a walked file.

use crate::domain::file_view::types::{MarkdownSyntax, RowText, SectionedFile};
use ryo_language::Position;

/// Operations reading text runs and decoded code from a walked Markdown file.
pub(crate) trait WalkedProseServicePort<I: ryo_language::Instruments>:
    Clone + Send + Sync + 'static
{
    /// Write defines rows for one Markdown document.
    fn defines_rows(
        &self,
        document: SectionedFile<'_, I>,
        words: &mut ryo_language::Dictionary<I>,
        rows: &mut impl ryo_language::Rows<ryo_language::DefinesRow>,
    );
    /// Write prose rows for one Markdown document.
    fn prose_rows(
        &self,
        document: SectionedFile<'_, I>,
        words: &mut ryo_language::Dictionary<I>,
        rows: &mut impl ryo_language::Rows<ryo_language::ProseRow>,
    );
    /// Write string literal rows for one Markdown document.
    fn string_literal_rows(
        &self,
        syntax: MarkdownSyntax<'_, I>,
        text: &mut RowText,
        words: &mut ryo_language::Dictionary<I>,
        rows: &mut impl ryo_language::Rows<ryo_language::StringLiteralRow>,
    );
    /// Writes the decoded code of the block or span at `at` into `out`.
    fn code_text(&self, syntax: &MarkdownSyntax<'_, I>, at: Position, out: &mut RowText);
}
