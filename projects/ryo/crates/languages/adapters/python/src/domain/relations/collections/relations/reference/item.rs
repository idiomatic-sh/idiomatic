//! The `reference` relation of the language: every name reference in a Python file.
use crate::domain::keyed_rows::interface::KeyedRowsServicePort;
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::types::IndexedFile;
use ryo_language::{FillItem, Instruments, KeyedFillItem, Reference};
use std::sync::Arc;

/// Reads the `reference` rows of one Python file from its syntax tree.
pub(super) struct ReferenceItem<I, W, K> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Whole-file projection.
    lexical: Arc<W>,
    /// Projection for a single key.
    keyed: Arc<K>,
}

impl<I, W, K> ReferenceItem<I, W, K> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, lexical: Arc<W>, keyed: Arc<K>) -> Self {
        Self {
            instruments,
            lexical,
            keyed,
        }
    }
}

impl<I: Instruments, W: LexicalFactsServicePort, K: KeyedRowsServicePort> FillItem
    for ReferenceItem<I, W, K>
{
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = Reference;

    ryo_language::fills! {
        method ReferenceItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary,
            rows: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
        ) {
            self.lexical.reference_rows(file, words, rows);
        }
    }
}

impl<I: Instruments, W: LexicalFactsServicePort, K: KeyedRowsServicePort> KeyedFillItem
    for ReferenceItem<I, W, K>
{
    ryo_language::fills! {
        method ReferenceItem, self, kit = &self.instruments;
        keys(Reference);
        key(ryo_language::Column::Reference(ryo_language::ReferenceColumn::Occurrence)) |file, words, key, rows| {
            self.keyed.reference_rows_of(file, words, key, rows);
        }
    }
}
