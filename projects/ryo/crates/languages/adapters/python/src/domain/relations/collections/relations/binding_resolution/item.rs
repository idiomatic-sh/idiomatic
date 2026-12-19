//! The `binding_resolution` relation of the language: binding events resolving each read in Python control flow.
use crate::domain::binding_facts::interface::{
    BindingFactsServicePort, BindingProjectionServicePort as _,
};
use crate::domain::model_view::types::PythonFile;
use ryo_language::BindingResolution;
use std::sync::Arc;

/// Reads the `binding_resolution` rows of one Python file from its syntax tree.
pub(super) struct BindingResolutionItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Whole-file projection.
    bindings: Arc<W>,
}

impl<I, W> BindingResolutionItem<I, W> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, bindings: Arc<W>) -> Self {
        Self {
            instruments,
            bindings,
        }
    }
}

ryo_language::fills! {
    BindingResolutionItem<I, W: BindingFactsServicePort> => BindingResolution, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            W::Projection::from((owner.bindings.as_ref(),file,rows)).binding_resolution_rows(words);
        }
}
