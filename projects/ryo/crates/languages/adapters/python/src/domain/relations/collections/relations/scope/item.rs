//! The `scope` relation of the language: the module of a file, and a function, a class, a lambda or a comprehension, each under the
//! scope that encloses it, the module's for the outermost; the module encloses itself.

use crate::domain::keyed_rows::interface::KeyedRows;
use crate::domain::model_view::interface::SemanticsAccess as _;
use crate::domain::relations::types::PythonFile;

/// Reads the `scope` rows of one Python file from its syntax tree.
pub(crate) struct ScopeItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    ScopeItem<I> => ryo_language::Scope, file('f, PythonFile<'f, I>) readers(readers: KeyedRows) |file, _words, rows| {
        readers.scope_rows(|part| file.semantics(part), rows);
    }
    key(ryo_language::Column::Scope(ryo_language::ScopeColumn::Child)) |file, _words, key, rows| {
        readers.scope_rows_of(file, key, rows);
    }
}
