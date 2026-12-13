//! TypeScript decorates rows.

use crate::domain::decorations::interface::Decorations as _;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::relations::interface::ReadDecorations;

/// Reads the `decorates` rows of one TypeScript file from its syntax tree.
pub(crate) struct DecoratesItem<I>(core::marker::PhantomData<I>);

// The engine fills `decorates` from the walked file: every row of the file, once.
ryo_language::fills! {
    DecoratesItem<I> => ryo_language::Decorates, file('f, TypeScriptFile<'f, I>)
    readers(readers: ReadDecorations) |file, words, rows| {
        readers.decorations().decorates_rows(file, words, rows);
    }
}
