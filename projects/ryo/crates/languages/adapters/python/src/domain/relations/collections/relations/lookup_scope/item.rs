//! The `lookup_scope` relation of the language: lookup scope of each reference in Python control flow.

use crate::domain::binding_facts::interface::BindingFactsServicePort;
use crate::domain::keyed_rows::interface::KeyedRowsServicePort;
use crate::types::IndexedFile;

/// Reads the `lookup_scope` rows of one Python file from its syntax tree.
pub(super) struct LookupScopeItem<I, W, K> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Whole-file projection.
    bindings: std::sync::Arc<W>,
    /// Projection for a single key.
    keyed: std::sync::Arc<K>,
}

impl<I, W, K> LookupScopeItem<I, W, K> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(
        instruments: I,
        bindings: std::sync::Arc<W>,
        keyed: std::sync::Arc<K>,
    ) -> Self {
        Self {
            instruments,
            bindings,
            keyed,
        }
    }
}

impl<I: ryo_language::Instruments, W: BindingFactsServicePort, K: KeyedRowsServicePort>
    ryo_language::FillItem for LookupScopeItem<I, W, K>
{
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
            self.bindings.lookup_scope_rows(file, words, rows);
        }
    }
}

impl<I: ryo_language::Instruments, W: BindingFactsServicePort, K: KeyedRowsServicePort>
    ryo_language::KeyedFillItem for LookupScopeItem<I, W, K>
{
    ryo_language::fills! {
        method LookupScopeItem, self, kit = &self.instruments;
        keys(ryo_language::LookupScope);
        key(ryo_language::Column::LookupScope(ryo_language::LookupScopeColumn::Reference)) |file, words, key, rows| {
            self.keyed.lookup_scope_rows_of(file, words, key, rows);
        }
    }
}
