//! The `string_literal` relation of the language: every piece of code, in a line of text or a block of its own, as the library
//! decoded it, in its place. Markdown has no other literal: its text is prose, and code is the one text it holds as written.

use crate::domain::file_view::types::{FileViews, MarkdownFile};
use crate::domain::walked_prose::interface::WalkedProse as _;
use crate::domain::walked_prose::service::WalkedProseService;
use ryo_language::StringLiteral;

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

ryo_language::fills! {
    StringLiteralItem<I> => StringLiteral, file<'f>(MarkdownFile<'f, FileViews<I>, I>) |file, words, rows, kit| {
        WalkedProseService::new(kit).string_literal_rows(file.syntax, file.text, words, rows);
    }
}
