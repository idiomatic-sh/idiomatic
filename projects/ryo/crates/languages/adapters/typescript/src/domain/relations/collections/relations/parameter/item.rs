//! TypeScript parameter rows.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFacts;

/// Reads the `parameter` rows of one TypeScript file from its syntax tree.
pub(crate) struct ParameterItem<I>(core::marker::PhantomData<I>);

// The engine fills `parameter` from the walked file: every row of the file, once.
ryo_language::fills! {
    ParameterItem<I> => ryo_language::Parameter, file('f, TypeScriptFile<'f, I>)
    readers(names: NameFacts) |file, words, rows| {
        names.parameter_rows(file, words, rows);
    }
}
