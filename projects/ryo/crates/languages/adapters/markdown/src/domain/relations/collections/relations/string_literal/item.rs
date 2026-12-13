//! The `string_literal` relation of the language: every piece of code, in a line of text or a block of its own, as the library
//! decoded it, in its place. Markdown has no other literal: its text is prose, and code is the one text it holds as written.

use crate::domain::file_view::types::MarkdownFile;
use crate::domain::relations::interface::ReadFile;
use crate::domain::walked_prose::interface::WalkedProse as _;
use ryo_language::StringLiteral;

/// The item the engine's fill of the relation is registered on.
pub(crate) struct StringLiteralItem<I>(std::marker::PhantomData<I>);

ryo_language::fills! {
    StringLiteralItem<I> => StringLiteral, file('f, MarkdownFile<'f, I>) readers(readers: ReadFile) |file, words, rows| {
        readers.prose().string_literal_rows(file.syntax, file.text, words, rows);
    }
}
