//! The `binding_shadow` relation of the language: bindings shadowed by later bindings in Python control flow.

use crate::domain::keyed_rows::interface::KeyedRows;
use crate::domain::model_view::interface::SemanticsAccess as _;
use crate::domain::relations::types::PythonFile;

/// Reads the `binding_shadow` rows of one Python file from its syntax tree.
pub(crate) struct BindingShadowItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    BindingShadowItem<I> => ryo_language::BindingShadow, file('f, PythonFile<'f, I>) readers(readers: KeyedRows) |file, words, rows| {
        readers.binding_shadow_rows(|part| file.semantics(part), words, rows);
    }
    key(ryo_language::Column::BindingShadow(ryo_language::BindingShadowColumn::Binding)) |file, words, key, rows| {
        readers.binding_shadow_rows_of(file, words, key, rows);
    }
}
