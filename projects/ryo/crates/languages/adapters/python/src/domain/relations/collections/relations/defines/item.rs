//! The `defines` relation of the language: every name bound in a Python scope.
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::types::IndexedFile;
use ryo_language::{Defines, FillItem, Instruments};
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

impl<I: Instruments, W: LexicalFactsServicePort> FillItem for DefinesItem<I, W> {
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = Defines;

    ryo_language::fills! {
        method DefinesItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary,
            rows: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
        ) {
            self.lexical.defines_rows(file, words, rows);
        }
    }
}
