//! Emit the enumerated potential implicit-name catalog once per physical module.
use crate::domain::lexical_facts::interface::{
    LexicalFactsServicePort, LexicalProjectionServicePort as _,
};
use crate::domain::model_view::types::PythonFile;
use ryo_language::ImplicitSymbol;
use std::sync::Arc;

/// Enumerated Python implicit-name providers; entries are potential origins, not live values.
pub(super) struct ImplicitSymbolItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Whole-file projection.
    lexical: Arc<W>,
}

impl<I, W> ImplicitSymbolItem<I, W> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, lexical: Arc<W>) -> Self {
        Self {
            instruments,
            lexical,
        }
    }
}

ryo_language::fills! {
    ImplicitSymbolItem<I, W: LexicalFactsServicePort> => ImplicitSymbol, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            W::Projection::from((owner.lexical.as_ref(),file,rows)).implicit_symbol_rows(words);
        }
}
