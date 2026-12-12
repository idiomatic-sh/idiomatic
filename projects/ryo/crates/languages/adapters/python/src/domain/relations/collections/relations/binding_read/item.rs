//! The `binding_read` relation of the language: every read of a bound name in Python control flow.

use crate::domain::binding_facts::interface::BindingFacts as _;
use crate::domain::binding_facts::service::BindingFactsService;
use crate::domain::keyed_rows::interface::KeyedRows as _;
use crate::domain::keyed_rows::service::KeyedRowsService;
use crate::domain::model_view::types::PythonWalk;

/// Reads the `binding_read` rows of one Python file from its syntax tree.
pub(crate) struct BindingReadItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    BindingReadItem<I> => ryo_language::BindingRead, walk(PythonWalk<I>) |file, words, rows| {
        BindingFactsService.binding_read_rows(file, words, rows);
    }
    key(ryo_language::Column::BindingRead(ryo_language::BindingReadColumn::Name)) |file, words, key, rows| {
        KeyedRowsService.binding_read_rows_of(file, words, key, rows);
    }
}
