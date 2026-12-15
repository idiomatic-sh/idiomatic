//! Emit the enumerated potential implicit-name catalog once per physical module.
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::types::IndexedFile;
use ryo_language::{FillItem, ImplicitSymbol, Instruments};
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

impl<I: Instruments, W: LexicalFactsServicePort> FillItem for ImplicitSymbolItem<I, W> {
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = ImplicitSymbol;

    ryo_language::fills! {
        method ImplicitSymbolItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary,
            rows: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
        ) {
            self.lexical.implicit_symbol_rows(file, words, rows);
        }
    }
}
