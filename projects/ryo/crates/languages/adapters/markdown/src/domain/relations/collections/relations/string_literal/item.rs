//! The `string_literal` relation of the language: every piece of code, in a line of text or a block of its own, as the library
//! decoded it, in its place. Markdown has no other literal: its text is prose, and code is the one text it holds as written.

use crate::domain::file_view::types::MarkdownFile;
use crate::domain::walked_prose::interface::WalkedProseServicePort;
use ryo_language::StringLiteral;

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

ryo_language::fills! {
    StringLiteralItem<I, P: WalkedProseServicePort<I>> => StringLiteral,
    file<'f>(MarkdownFile<'f>) |file, words, rows, _kit, owner| {
            for row in owner.prose.string_literal_rows(file.syntax, file.text, words) {
                rows.write(row);
            }
    }
}
