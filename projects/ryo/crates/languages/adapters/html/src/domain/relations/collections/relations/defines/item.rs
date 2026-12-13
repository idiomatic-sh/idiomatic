//! The `defines` relation, read from the HTML DOM: a sectioning element titled by a heading is a section, named by its title and held
//! by the section around it; an `id`, or the `name` of an anchor element, is a label.

use crate::domain::file_view::types::HtmlFile;
use crate::domain::relations::interface::ReadFile;
use crate::domain::walked_values::interface::WalkedValues as _;
use ryo_language::Defines;

/// The item the engine's fill of the `defines` relation is registered on.
pub(crate) struct DefinesItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    DefinesItem<I> => Defines, file('f, HtmlFile<'f, I>)
    readers(readers: ReadFile) |file, words, rows| {
        readers.values().defines_rows(file, words, rows);
    }
}
