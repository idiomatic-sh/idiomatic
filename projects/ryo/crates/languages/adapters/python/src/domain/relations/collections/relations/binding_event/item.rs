//! The `binding_event` relation of the language: every lexical binding or deletion event in Python control flow.

use crate::domain::binding_facts::interface::BindingFacts as _;
use crate::domain::binding_facts::service::BindingFactsService;
use crate::domain::model_view::types::PythonWalk;

/// Reads the `binding_event` rows of one Python file from its syntax tree.
pub(crate) struct BindingEventItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    BindingEventItem<I> => ryo_language::BindingEvent, walk(PythonWalk<I>) |file, words, rows| {
        BindingFactsService.binding_event_rows(file, words, rows);
    }
}
