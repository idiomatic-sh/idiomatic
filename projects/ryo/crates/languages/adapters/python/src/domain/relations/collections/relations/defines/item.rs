//! The `defines` relation of the language: every name bound in a Python scope.
use crate::domain::lexical_facts::interface::{
    LexicalFactsServicePort, LexicalProjectionServicePort as _,
};
use crate::domain::model_view::types::PythonFile;
use ryo_language::Defines;
use std::sync::Arc;

/// Reads the `defines` rows of one Python file from its syntax tree.
pub(super) struct DefinesItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Whole-file projection.
    lexical: Arc<W>,
}

impl<I, W> DefinesItem<I, W> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, lexical: Arc<W>) -> Self {
        Self {
            instruments,
            lexical,
        }
    }
}

ryo_language::fills! {
    DefinesItem<I, W: LexicalFactsServicePort> => Defines, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            W::Projection::from((owner.lexical.as_ref(),file,rows)).defines_rows(words);
        }
}
