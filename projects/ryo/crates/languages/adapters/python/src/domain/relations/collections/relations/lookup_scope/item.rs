//! The `lookup_scope` relation of the language: lookup scope of each reference in Python control flow.

use crate::domain::binding_facts::interface::WriteBindingFacts as _;
use crate::domain::keyed_rows::interface::KeyedRows as _;
use crate::types::IndexedFile;

/// Reads the `lookup_scope` rows of one Python file from its syntax tree.
pub(super) struct LookupScopeItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> LookupScopeItem<I> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> ryo_language::FillItem for LookupScopeItem<I> {
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = ryo_language::LookupScope;

    ryo_language::fills! {
        method LookupScopeItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
        ) {
            file.bindings.lookup_scope_rows(file, words, rows);
        }
    }
}

impl<I: ryo_language::Instruments> ryo_language::KeyedFillItem for LookupScopeItem<I> {
    ryo_language::fills! {
        method LookupScopeItem, self, kit = &self.instruments;
        keys(ryo_language::LookupScope);
        key(ryo_language::Column::LookupScope(ryo_language::LookupScopeColumn::Reference)) |file, words, key, rows| {
            file.keyed.lookup_scope_rows_of(file, words, key, rows);
        }
    }
}
