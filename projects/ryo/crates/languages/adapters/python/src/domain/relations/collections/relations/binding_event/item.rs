//! The `binding_event` relation of the language: every lexical binding or deletion event in Python control flow.

use crate::domain::binding_facts::interface::WriteBindingFacts;
use crate::domain::model_view::interface::SemanticsAccess as _;
use crate::domain::relations::types::PythonFile;

/// Reads the `binding_event` rows of one Python file from its syntax tree.
pub(crate) struct BindingEventItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    BindingEventItem<I> => ryo_language::BindingEvent, file('f, PythonFile<'f, I>) readers(readers: WriteBindingFacts) |file, words, rows| {
        readers.binding_event_rows(|part| file.semantics(part), words, rows);
    }
}
