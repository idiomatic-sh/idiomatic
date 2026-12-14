//! The `binding_read` relation of the language: every read of a bound name in Python control flow.

use crate::domain::binding_facts::interface::WriteBindingFacts as _;
use crate::domain::keyed_rows::interface::KeyedRows as _;
use crate::types::IndexedFile;

/// Reads the `binding_read` rows of one Python file from its syntax tree.
pub(super) struct BindingReadItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> BindingReadItem<I> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> ryo_language::FillItem for BindingReadItem<I> {
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = ryo_language::BindingRead;

    ryo_language::fills! {
        method BindingReadItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
        ) {
            file.bindings.binding_read_rows(file, words, rows);
        }
    }
}

impl<I: ryo_language::Instruments> ryo_language::KeyedFillItem for BindingReadItem<I> {
    ryo_language::fills! {
        method BindingReadItem, self, kit = &self.instruments;
        keys(ryo_language::BindingRead);
        key(ryo_language::Column::BindingRead(ryo_language::BindingReadColumn::Name)) |file, words, key, rows| {
            file.keyed.binding_read_rows_of(file, words, key, rows);
        }
    }
}
