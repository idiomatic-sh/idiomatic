//! The `binding_read` relation of the language: every read of a bound name in Python control flow.

use crate::domain::keyed_rows::interface::KeyedRows;
use crate::domain::model_view::interface::SemanticsAccess as _;
use crate::domain::relations::types::PythonFile;

/// Reads the `binding_read` rows of one Python file from its syntax tree.
pub(crate) struct BindingReadItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    BindingReadItem<I> => ryo_language::BindingRead, file('f, PythonFile<'f, I>) readers(readers: KeyedRows) |file, words, rows| {
        readers.binding_read_rows(|part| file.semantics(part), words, rows);
    }
    key(ryo_language::Column::BindingRead(ryo_language::BindingReadColumn::Name)) |file, words, key, rows| {
        readers.binding_read_rows_of(file, words, key, rows);
    }
}
