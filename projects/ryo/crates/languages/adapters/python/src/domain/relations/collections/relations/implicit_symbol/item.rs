//! Emit the enumerated potential implicit-name catalog once per physical module.

use crate::domain::lexical_facts::interface::WriteLexicalFacts as _;
use crate::types::IndexedFile;

/// Enumerated Python implicit-name providers; entries are potential origins, not live values.
pub(super) struct ImplicitSymbolItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> ImplicitSymbolItem<I> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> ryo_language::FillItem for ImplicitSymbolItem<I> {
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = ryo_language::ImplicitSymbol;

    ryo_language::fills! {
        method ImplicitSymbolItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
        ) {
            file.lexical.implicit_symbol_rows(file, words, rows);
        }
    }
}
