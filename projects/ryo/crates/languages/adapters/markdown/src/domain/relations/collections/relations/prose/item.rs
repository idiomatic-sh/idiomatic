//! The `prose` relation of the language: the text a reader reads, in runs: a paragraph, the title of a heading, a cell of a table, and
//! the text an item of a list holds itself. Its markup is joined, its code, math and raw HTML are masked.

use crate::domain::file_view::types::MarkdownFile;
use crate::domain::relations::interface::ReadFile;
use crate::domain::walked_model::interface::WalkedModel as _;
use crate::domain::walked_prose::interface::WalkedProse as _;
use ryo_language::Prose;

/// The item the engine's fill of the relation is registered on.
pub(crate) struct ProseItem<I>(std::marker::PhantomData<I>);

ryo_language::fills! {
    ProseItem<I> => Prose, file('f, MarkdownFile<'f, I>) readers(readers: ReadFile) |file, words, rows| {
        let document = readers.sections().sectioned(file);
        readers.prose().prose_rows(document, words, rows);
    }
}
