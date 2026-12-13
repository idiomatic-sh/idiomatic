//! The `defines` relation of the language: a heading is a section, the definition of a link reference or of a footnote is a label, and
//! so is an anchor raw HTML gives. A section is named by its title, and held by the section around it.

use crate::domain::file_view::types::MarkdownFile;
use crate::domain::relations::interface::ReadFile;
use crate::domain::walked_model::interface::WalkedModel as _;
use crate::domain::walked_prose::interface::WalkedProse as _;
use ryo_language::Defines;

/// The item the engine's fill of the relation is registered on.
pub(crate) struct DefinesItem<I>(std::marker::PhantomData<I>);

ryo_language::fills! {
    DefinesItem<I> => Defines, file('f, MarkdownFile<'f, I>) readers(readers: ReadFile) |file, words, rows| {
        let document = readers.sections().sectioned(file);
        readers.prose().defines_rows(document, words, rows);
    }
}
