//! The `qualified_name` relation of the language: statically resolved dotted names.

use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::types::IndexedFile;

/// Reads the `qualified_name` rows of one Python file from its syntax tree.
pub(super) struct QualifiedNameItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Whole-file projection.
    lexical: std::sync::Arc<W>,
}

impl<I, W> QualifiedNameItem<I, W> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, lexical: std::sync::Arc<W>) -> Self {
        Self {
            instruments,
            lexical,
        }
    }
}

impl<I: ryo_language::Instruments, W: LexicalFactsServicePort> ryo_language::FillItem
    for QualifiedNameItem<I, W>
{
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = ryo_language::QualifiedName;

    ryo_language::fills! {
        method QualifiedNameItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
        ) {
            self.lexical.qualified_name_rows(file, words, rows);
        }
    }
}
