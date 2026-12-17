//! The `scope` relation of the language: the module of a file, and a function, a class, a lambda or a comprehension, each under the
//! scope that encloses it, the module's for the outermost; the module encloses itself.
use crate::domain::keyed_rows::interface::{KeyedProjectionServicePort as _, KeyedRowsServicePort};
use crate::domain::lexical_facts::interface::{
    LexicalFactsServicePort, LexicalProjectionServicePort as _,
};
use crate::domain::model_view::types::PythonFile;
use ryo_language::Scope;
use std::sync::Arc;

/// Reads the `scope` rows of one Python file from its syntax tree.
pub(super) struct ScopeItem<I, W, K> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Whole-file projection.
    lexical: Arc<W>,
    /// Projection for a single key.
    keyed: Arc<K>,
}

impl<I, W, K> ScopeItem<I, W, K> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, lexical: Arc<W>, keyed: Arc<K>) -> Self {
        Self {
            instruments,
            lexical,
            keyed,
        }
    }
}

ryo_language::fills! {
    ScopeItem<I, W: LexicalFactsServicePort, K: KeyedRowsServicePort> => Scope, file<'f>(PythonFile<'f>) |file, _words, rows, _kit, owner| {
            W::Projection::from((owner.lexical.as_ref(),file,rows)).scope_rows();
        }
        key(ryo_language::Column::Scope(ryo_language::ScopeColumn::Child)) |file, _words, key, rows, owner| {
            K::Projection::from((owner.keyed.as_ref(),file,rows)).scope_rows_of(key);
        }
}
