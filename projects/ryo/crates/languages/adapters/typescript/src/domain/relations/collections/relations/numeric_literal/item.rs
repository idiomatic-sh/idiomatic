//! TypeScript `numeric_literal` rows: the kind and value the parser decoded for each numeric literal, never its spelling.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::relations::interface::ReadNumbers;
use crate::domain::syntax_reading::interface::WriteNumbers as _;

/// Reads the `numeric-literal` rows of one TypeScript file from the numeric properties of its literals.
pub(crate) struct NumericLiteralItem<I>(core::marker::PhantomData<I>);

// The engine fills `numeric-literal` from the walked file: every row of the file, once.
ryo_language::fills! {
    NumericLiteralItem<I> => ryo_language::NumericLiteral, file('f, TypeScriptFile<'f, I>)
    readers(readers: ReadNumbers) |file, words, rows| {
        readers.numbers().numeric_literal_rows(file, words, rows);
    }
}
