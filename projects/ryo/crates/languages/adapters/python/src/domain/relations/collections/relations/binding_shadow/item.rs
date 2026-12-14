//! The `binding_shadow` relation of the language: bindings shadowed by later bindings in Python control flow.

use crate::domain::binding_facts::interface::WriteBindingFacts as _;
use crate::domain::keyed_rows::interface::KeyedRows as _;
use crate::types::IndexedFile;

/// Reads the `binding_shadow` rows of one Python file from its syntax tree.
pub(super) struct BindingShadowItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> BindingShadowItem<I> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> ryo_language::FillItem for BindingShadowItem<I> {
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = ryo_language::BindingShadow;

    ryo_language::fills! {
        method BindingShadowItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
        ) {
            file.bindings.binding_shadow_rows(file, words, rows);
        }
    }
}

impl<I: ryo_language::Instruments> ryo_language::KeyedFillItem for BindingShadowItem<I> {
    ryo_language::fills! {
        method BindingShadowItem, self, kit = &self.instruments;
        keys(ryo_language::BindingShadow);
        key(ryo_language::Column::BindingShadow(ryo_language::BindingShadowColumn::Binding)) |file, words, key, rows| {
            file.keyed.binding_shadow_rows_of(file, words, key, rows);
        }
    }
}
