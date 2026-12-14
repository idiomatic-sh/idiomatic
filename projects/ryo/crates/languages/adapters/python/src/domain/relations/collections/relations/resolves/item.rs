//! The `resolves` relation of the language: lexical resolution of references to definitions.

use crate::domain::keyed_rows::interface::KeyedRows as _;
use crate::domain::lexical_facts::interface::WriteLexicalFacts as _;
use crate::types::IndexedFile;

/// Reads the `resolves` rows of one Python file from its syntax tree.
pub(super) struct ResolvesItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> ResolvesItem<I> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> ryo_language::FillItem for ResolvesItem<I> {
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
            file.lexical.resolves_rows(file, words, rows);
        }
    }
}

impl<I: ryo_language::Instruments> ryo_language::KeyedFillItem for ResolvesItem<I> {
    ryo_language::fills! {
        method ResolvesItem, self, kit = &self.instruments;
        keys(ryo_language::Resolves);
        key(ryo_language::Column::Resolves(ryo_language::ResolvesColumn::Occurrence)) |file, words, key, rows| {
            file.keyed.resolves_rows_of(file, words, key, rows);
        }
    }
}
