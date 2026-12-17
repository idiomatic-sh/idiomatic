//! The `binding_read` relation of the language: every read of a bound name in Python control flow.
use crate::domain::binding_facts::interface::{
    BindingFactsServicePort, BindingProjectionServicePort as _,
};
use crate::domain::keyed_rows::interface::{KeyedProjectionServicePort as _, KeyedRowsServicePort};
use crate::domain::model_view::types::PythonFile;
use ryo_language::BindingRead;
use std::sync::Arc;

/// Reads the `binding_read` rows of one Python file from its syntax tree.
pub(super) struct BindingReadItem<I, W, K> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Whole-file projection.
    bindings: Arc<W>,
    /// Projection for a single key.
    keyed: Arc<K>,
}

impl<I, W, K> BindingReadItem<I, W, K> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, bindings: Arc<W>, keyed: Arc<K>) -> Self {
        Self {
            instruments,
            bindings,
            keyed,
        }
    }
}

ryo_language::fills! {
    BindingReadItem<I, W: BindingFactsServicePort, K: KeyedRowsServicePort> => BindingRead, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            W::Projection::from((owner.bindings.as_ref(),file,rows)).binding_read_rows(words);
        }
        key(ryo_language::Column::BindingRead(ryo_language::BindingReadColumn::Name)) |file, words, key, rows, owner| {
            K::Projection::from((owner.keyed.as_ref(),file,rows)).binding_read_rows_of(words, key);
        }
}
