//! The `binding_shadow` relation of the language: bindings shadowed by later bindings in Python control flow.

use crate::domain::binding_facts::interface::BindingFacts as _;
use crate::domain::binding_facts::service::BindingFactsService;
use crate::domain::keyed_rows::interface::KeyedRows as _;
use crate::domain::keyed_rows::service::KeyedRowsService;
use crate::domain::model_view::types::PythonWalk;

/// Reads the `binding_shadow` rows of one Python file from its syntax tree.
pub(crate) struct BindingShadowItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    BindingShadowItem<I> => ryo_language::BindingShadow, walk(PythonWalk<I>) |file, words, rows| {
        BindingFactsService.binding_shadow_rows(file, words, rows);
    }
    key(ryo_language::Column::BindingShadow(ryo_language::BindingShadowColumn::Binding)) |file, words, key, rows| {
        KeyedRowsService.binding_shadow_rows_of(file, words, key, rows);
    }
}
