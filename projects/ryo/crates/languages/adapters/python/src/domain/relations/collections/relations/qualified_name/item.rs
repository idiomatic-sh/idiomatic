//! The `qualified_name` relation of the language: statically resolved dotted names.

use crate::domain::lexical_facts::interface::WriteLexicalFacts as _;
use crate::types::IndexedFile;

/// Reads the `qualified_name` rows of one Python file from its syntax tree.
pub(super) struct QualifiedNameItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> QualifiedNameItem<I> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> ryo_language::FillItem for QualifiedNameItem<I> {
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
            file.lexical.qualified_name_rows(file, words, rows);
        }
    }
}
