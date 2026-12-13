//! TypeScript inherits rows.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFacts;

/// Reads the `inherits` rows of one TypeScript file from its syntax tree.
pub(crate) struct InheritsItem<I>(core::marker::PhantomData<I>);

// The engine fills `inherits` from the walked file: every row of the file, once.
ryo_language::fills! {
    InheritsItem<I> => ryo_language::Inherits, file('f, TypeScriptFile<'f, I>)
    readers(names: NameFacts) |file, words, rows| {
        names.inherits_rows(file, words, rows);
    }
}
