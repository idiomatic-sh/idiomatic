//! The `binding_use` relation of the language: pairs of binding events reaching reads in Python control flow.

use crate::domain::binding_facts::interface::BindingFacts as _;
use crate::domain::binding_facts::service::BindingFactsService;
use crate::domain::model_view::types::PythonWalk;

/// Reads the `binding_use` rows of one Python file from its syntax tree.
pub(crate) struct BindingUseItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    BindingUseItem<I> => ryo_language::BindingUse, walk(PythonWalk<I>) |file, words, rows| {
        BindingFactsService.binding_use_rows(file, words, rows);
    }
}
