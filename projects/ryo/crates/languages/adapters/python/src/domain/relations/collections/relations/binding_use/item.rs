//! The `binding_use` relation of the language: pairs of binding events reaching reads in Python control flow.
use crate::domain::binding_facts::interface::{
    BindingFactsServicePort, BindingProjectionServicePort as _,
};
use crate::domain::model_view::types::PythonFile;
use ryo_language::BindingUse;
use std::sync::Arc;

/// Reads the `binding_use` rows of one Python file from its syntax tree.
pub(super) struct BindingUseItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Whole-file projection.
    bindings: Arc<W>,
}

impl<I, W> BindingUseItem<I, W> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, bindings: Arc<W>) -> Self {
        Self {
            instruments,
            bindings,
        }
    }
}

ryo_language::fills! {
    BindingUseItem<I, W: BindingFactsServicePort> => BindingUse, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            W::Projection::from((owner.bindings.as_ref(),file,rows)).binding_use_rows(words);
        }
}
