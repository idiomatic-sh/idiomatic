//! The `lookup_scope` relation of the language: lookup scope of each reference in Python control flow.

use crate::domain::binding_facts::interface::BindingFacts as _;
use crate::domain::binding_facts::service::BindingFactsService;
use crate::domain::keyed_rows::interface::KeyedRows as _;
use crate::domain::keyed_rows::service::KeyedRowsService;
use crate::domain::model_view::types::PythonWalk;

/// Reads the `lookup_scope` rows of one Python file from its syntax tree.
pub(crate) struct LookupScopeItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    LookupScopeItem<I> => ryo_language::LookupScope, walk(PythonWalk<I>) |file, words, rows| {
        BindingFactsService.lookup_scope_rows(file, words, rows);
    }
    key(ryo_language::Column::LookupScope(ryo_language::LookupScopeColumn::Reference)) |file, words, key, rows| {
        KeyedRowsService.lookup_scope_rows_of(file, words, key, rows);
    }
}
