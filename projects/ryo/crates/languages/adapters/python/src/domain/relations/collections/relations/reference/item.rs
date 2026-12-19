//! The `reference` relation of the language: every name reference in a Python file.
use crate::domain::keyed_rows::interface::{KeyedProjectionServicePort as _, KeyedRowsServicePort};
use crate::domain::lexical_facts::interface::{
    LexicalFactsServicePort, LexicalProjectionServicePort as _,
};
use crate::domain::model_view::types::PythonFile;
use ryo_language::Reference;
use std::sync::Arc;

/// Reads the `reference` rows of one Python file from its syntax tree.
pub(super) struct ReferenceItem<I, W, K> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Whole-file projection.
    lexical: Arc<W>,
    /// Projection for a single key.
    keyed: Arc<K>,
}

impl<I, W, K> ReferenceItem<I, W, K> {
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
    ReferenceItem<I, W: LexicalFactsServicePort, K: KeyedRowsServicePort> => Reference, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            W::Projection::from((owner.lexical.as_ref(),file,rows)).reference_rows(words);
        }
        key(ryo_language::Column::Reference(ryo_language::ReferenceColumn::Occurrence)) |file, words, key, rows, owner| {
            K::Projection::from((owner.keyed.as_ref(),file,rows)).reference_rows_of(words, key);
        }
}
