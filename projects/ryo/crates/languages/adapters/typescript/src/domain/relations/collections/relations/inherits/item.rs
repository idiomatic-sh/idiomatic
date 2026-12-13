//! TypeScript inherits rows.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::WriteNameFacts as _;
use crate::domain::relations::interface::ReadNames;

/// Reads the `inherits` rows of one TypeScript file from its syntax tree.
pub(crate) struct InheritsItem<I>(core::marker::PhantomData<I>);

// The engine fills `inherits` from the walked file: every row of the file, once.
ryo_language::fills! {
    InheritsItem<I> => ryo_language::Inherits, file('f, TypeScriptFile<'f, I>)
    readers(readers: ReadNames) |file, words, rows| {
        readers.names().inherits_rows(file, words, rows);
    }
}
