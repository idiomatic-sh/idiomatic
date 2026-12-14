//! The `reference` relation of the language: every name reference in a Python file.

use crate::domain::keyed_rows::interface::KeyedRows as _;
use crate::domain::lexical_facts::interface::WriteLexicalFacts as _;
use crate::types::IndexedFile;

/// Reads the `reference` rows of one Python file from its syntax tree.
pub(super) struct ReferenceItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> ReferenceItem<I> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> ryo_language::FillItem for ReferenceItem<I> {
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = ryo_language::Reference;

    ryo_language::fills! {
        method ReferenceItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
        ) {
            file.lexical.reference_rows(file, words, rows);
        }
    }
}

impl<I: ryo_language::Instruments> ryo_language::KeyedFillItem for ReferenceItem<I> {
    ryo_language::fills! {
        method ReferenceItem, self, kit = &self.instruments;
        keys(ryo_language::Reference);
        key(ryo_language::Column::Reference(ryo_language::ReferenceColumn::Occurrence)) |file, words, key, rows| {
            file.keyed.reference_rows_of(file, words, key, rows);
        }
    }
}
