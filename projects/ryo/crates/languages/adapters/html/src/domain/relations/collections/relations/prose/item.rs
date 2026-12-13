//! The `prose` relation, read from the HTML DOM.

use crate::domain::file_view::types::HtmlFile;
use crate::domain::relations::interface::ReadFile;
use crate::domain::walked_values::interface::WalkedValues as _;
use ryo_language::Prose;

/// The item the engine's fill of the `prose` relation is registered on.
pub(crate) struct ProseItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    ProseItem<I> => Prose, file('f, HtmlFile<'f, I>)
    readers(readers: ReadFile) |file, words, rows| {
        readers.values().prose_rows(file, words, rows);
    }
}
