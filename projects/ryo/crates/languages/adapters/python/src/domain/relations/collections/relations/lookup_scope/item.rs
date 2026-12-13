//! The `lookup_scope` relation of the language: lookup scope of each reference in Python control flow.

use crate::domain::keyed_rows::interface::KeyedRows;
use crate::domain::model_view::interface::SemanticsAccess as _;
use crate::domain::relations::types::PythonFile;

/// Reads the `lookup_scope` rows of one Python file from its syntax tree.
pub(crate) struct LookupScopeItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    LookupScopeItem<I> => ryo_language::LookupScope, file('f, PythonFile<'f, I>) readers(readers: KeyedRows) |file, words, rows| {
        readers.lookup_scope_rows(|part| file.semantics(part), words, rows);
    }
    key(ryo_language::Column::LookupScope(ryo_language::LookupScopeColumn::Reference)) |file, words, key, rows| {
        readers.lookup_scope_rows_of(file, words, key, rows);
    }
}
