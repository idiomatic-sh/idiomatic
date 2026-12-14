//! The `string_literal` relation of the language: every piece of code, in a line of text or a block of its own, as the library
//! decoded it, in its place. Markdown has no other literal: its text is prose, and code is the one text it holds as written.

use crate::domain::file_view::types::{FileViews, MarkdownFile};
use crate::domain::walked_prose::interface::WalkedProse as _;
use crate::domain::walked_prose::service::WalkedProseService;
use ryo_language::StringLiteral;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// The item the engine's fill of the relation is registered on.
pub(super) struct StringLiteralItem<I> {
    /// Measuring kit bound once for this worker.
    instruments: I,
}

impl<I> StringLiteralItem<I> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I> FillItem for StringLiteralItem<I>
where
    I: Instruments,
{
    type Instruments = I;
    type Relation = StringLiteral;
    type File<'a> = MarkdownFile<'a, FileViews<I>, I>;

    ryo_language::fills! {
        method StringLiteralItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            WalkedProseService::new(kit).string_literal_rows(file.syntax, file.text, words, rows);
        }
    }
}
