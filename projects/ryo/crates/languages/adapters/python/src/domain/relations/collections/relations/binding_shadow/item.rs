//! The `binding_shadow` relation of the language: bindings shadowed by later bindings in Python control flow.
use crate::domain::binding_facts::interface::{
    BindingFactsServicePort, BindingProjectionServicePort as _,
};
use crate::domain::keyed_rows::interface::{KeyedProjectionServicePort as _, KeyedRowsServicePort};
use crate::domain::model_view::types::PythonFile;
use ryo_language::BindingShadow;
use std::sync::Arc;

/// Reads the `binding_shadow` rows of one Python file from its syntax tree.
pub(super) struct BindingShadowItem<I, W, K> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Whole-file projection.
    bindings: Arc<W>,
    /// Projection for a single key.
    keyed: Arc<K>,
}

impl<I, W, K> BindingShadowItem<I, W, K> {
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
    BindingShadowItem<I, W: BindingFactsServicePort, K: KeyedRowsServicePort> => BindingShadow, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            W::Projection::from((owner.bindings.as_ref(),file,rows)).binding_shadow_rows(words);
        }
        key(ryo_language::Column::BindingShadow(ryo_language::BindingShadowColumn::Binding)) |file, words, key, rows, owner| {
            K::Projection::from((owner.keyed.as_ref(),file,rows)).binding_shadow_rows_of(words, key);
        }
}
