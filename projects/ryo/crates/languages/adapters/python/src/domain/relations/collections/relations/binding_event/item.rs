//! The `binding_event` relation of the language: every lexical binding or deletion event in Python control flow.
use crate::domain::binding_facts::interface::{
    BindingFactsServicePort, BindingProjectionServicePort as _,
};
use crate::domain::model_view::types::PythonFile;
use ryo_language::BindingEvent;
use std::sync::Arc;

/// Reads the `binding_event` rows of one Python file from its syntax tree.
pub(super) struct BindingEventItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Whole-file projection.
    bindings: Arc<W>,
}

impl<I, W> BindingEventItem<I, W> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, bindings: Arc<W>) -> Self {
        Self {
            instruments,
            bindings,
        }
    }
}

ryo_language::fills! {
    BindingEventItem<I, W: BindingFactsServicePort> => BindingEvent, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            W::Projection::from((owner.bindings.as_ref(),file,rows)).binding_event_rows(words);
        }
}
