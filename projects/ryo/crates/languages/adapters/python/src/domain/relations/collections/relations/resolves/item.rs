//! The `resolves` relation of the language: lexical resolution of references to definitions.

use crate::domain::keyed_rows::interface::KeyedRowsServicePort;
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::types::IndexedFile;

/// Reads the `resolves` rows of one Python file from its syntax tree.
pub(super) struct ResolvesItem<I, W, K> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Whole-file projection.
    lexical: W,
    /// Projection for a single key.
    keyed: K,
}

impl<I, W, K> ResolvesItem<I, W, K> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, lexical: W, keyed: K) -> Self {
        Self {
            instruments,
            lexical,
            keyed,
        }
    }
}

impl<I: ryo_language::Instruments, W: LexicalFactsServicePort, K: KeyedRowsServicePort>
    ryo_language::FillItem for ResolvesItem<I, W, K>
{
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = ryo_language::Resolves;

    ryo_language::fills! {
        method ResolvesItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
        ) {
            self.lexical.resolves_rows(file, words, rows);
        }
    }
}

impl<I: ryo_language::Instruments, W: LexicalFactsServicePort, K: KeyedRowsServicePort>
    ryo_language::KeyedFillItem for ResolvesItem<I, W, K>
{
    ryo_language::fills! {
        method ResolvesItem, self, kit = &self.instruments;
        keys(ryo_language::Resolves);
        key(ryo_language::Column::Resolves(ryo_language::ResolvesColumn::Occurrence)) |file, words, key, rows| {
            self.keyed.resolves_rows_of(file, words, key, rows);
        }
    }
}
