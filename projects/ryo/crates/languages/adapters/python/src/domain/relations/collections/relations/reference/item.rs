//! The `reference` relation of the language: every name reference in a Python file.

use crate::domain::keyed_rows::interface::KeyedRowsServicePort;
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::types::IndexedFile;

/// Reads the `reference` rows of one Python file from its syntax tree.
pub(super) struct ReferenceItem<I, W, K> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Whole-file projection.
    lexical: std::sync::Arc<W>,
    /// Projection for a single key.
    keyed: std::sync::Arc<K>,
}

impl<I, W, K> ReferenceItem<I, W, K> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(
        instruments: I,
        lexical: std::sync::Arc<W>,
        keyed: std::sync::Arc<K>,
    ) -> Self {
        Self {
            instruments,
            lexical,
            keyed,
        }
    }
}

impl<I: ryo_language::Instruments, W: LexicalFactsServicePort, K: KeyedRowsServicePort>
    ryo_language::FillItem for ReferenceItem<I, W, K>
{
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
            self.lexical.reference_rows(file, words, rows);
        }
    }
}

impl<I: ryo_language::Instruments, W: LexicalFactsServicePort, K: KeyedRowsServicePort>
    ryo_language::KeyedFillItem for ReferenceItem<I, W, K>
{
    ryo_language::fills! {
        method ReferenceItem, self, kit = &self.instruments;
        keys(ryo_language::Reference);
        key(ryo_language::Column::Reference(ryo_language::ReferenceColumn::Occurrence)) |file, words, key, rows| {
            self.keyed.reference_rows_of(file, words, key, rows);
        }
    }
}
