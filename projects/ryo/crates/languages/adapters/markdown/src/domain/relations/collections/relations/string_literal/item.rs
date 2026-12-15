//! The `string_literal` relation of the language: every piece of code, in a line of text or a block of its own, as the library
//! decoded it, in its place. Markdown has no other literal: its text is prose, and code is the one text it holds as written.

use crate::domain::file_view::types::MarkdownFile;
use crate::domain::walked_prose::interface::WalkedProseServicePort;
use ryo_language::StringLiteral;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// The item the engine's fill of the relation is registered on.
pub(super) struct StringLiteralItem<I, P> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Worker-bound prose operations.
    prose: P,
}

impl<I, P> StringLiteralItem<I, P> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I, prose: P) -> Self {
        Self { instruments, prose }
    }
}

impl<I, P> FillItem for StringLiteralItem<I, P>
where
    I: Instruments,
    P: WalkedProseServicePort<I>,
{
    type Instruments = I;
    type Relation = StringLiteral;
    type File<'a> = MarkdownFile<'a>;

    ryo_language::fills! {
        method StringLiteralItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            for row in self.prose.string_literal_rows(file.syntax, file.text, words) {
                rows.write(row);
            }
        }
    }
}
