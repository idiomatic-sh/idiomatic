//! TypeScript visibility rows.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::relations::interface::ReadVisibilities;
use crate::domain::visibilities::interface::Visibilities as _;

/// Reads the `visibility` rows of one TypeScript file from its syntax tree.
pub(crate) struct VisibilityItem<I>(core::marker::PhantomData<I>);

// The engine fills `visibility` from the walked file: every row of the file, once.
ryo_language::fills! {
    VisibilityItem<I> => ryo_language::Visibility, file('f, TypeScriptFile<'f, I>)
    readers(readers: ReadVisibilities) |file, words, rows| {
        readers.visibilities().visibility_rows(file, words, rows);
    }
}
