//! The `qualified_name` relation of the language: statically resolved dotted names.
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::types::IndexedFile;
use ryo_language::{FillItem, Instruments, QualifiedName};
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

impl<I: Instruments, W: LexicalFactsServicePort> FillItem for QualifiedNameItem<I, W> {
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = QualifiedName;

    ryo_language::fills! {
        method QualifiedNameItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary,
            rows: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
        ) {
            self.lexical.qualified_name_rows(file, words, rows);
        }
    }
}
