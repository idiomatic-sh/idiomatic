//! TypeScript function rows from its standard syntax tree.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::relations::interface::ReadScopes;
use crate::domain::scopes::interface::WriteScopes as _;

/// Reads the `function` rows of one TypeScript file from its syntax tree.
pub(crate) struct FunctionItem<I>(core::marker::PhantomData<I>);

// The engine fills `function` from the walked file: every row of the file, once.
ryo_language::fills! {
    FunctionItem<I> => ryo_language::Function, file('f, TypeScriptFile<'f, I>)
    readers(readers: ReadScopes) |file, words, rows| {
        readers.scopes().function_rows(file, words, rows);
    }
}
