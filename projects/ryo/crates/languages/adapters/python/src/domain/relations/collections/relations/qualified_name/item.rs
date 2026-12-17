//! The `qualified_name` relation of the language: statically resolved dotted names.
use crate::domain::lexical_facts::interface::{
    LexicalFactsServicePort, LexicalProjectionServicePort as _,
};
use crate::domain::model_view::types::PythonFile;
use ryo_language::QualifiedName;
use std::sync::Arc;

/// Reads the `qualified_name` rows of one Python file from its syntax tree.
pub(super) struct QualifiedNameItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Whole-file projection.
    lexical: Arc<W>,
}

impl<I, W> QualifiedNameItem<I, W> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, lexical: Arc<W>) -> Self {
        Self {
            instruments,
            lexical,
        }
    }
}

ryo_language::fills! {
    QualifiedNameItem<I, W: LexicalFactsServicePort> => QualifiedName, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            W::Projection::from((owner.lexical.as_ref(),file,rows)).qualified_name_rows(words);
        }
}
