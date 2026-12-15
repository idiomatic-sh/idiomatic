//! The `binding_shadow` relation of the language: bindings shadowed by later bindings in Python control flow.
use crate::domain::binding_facts::interface::BindingFactsServicePort;
use crate::domain::keyed_rows::interface::KeyedRowsServicePort;
use crate::types::IndexedFile;
use ryo_language::{BindingShadow, FillItem, Instruments, KeyedFillItem};
use std::sync::Arc;

/// Reads the `binding_shadow` rows of one Python file from its syntax tree.
pub(super) struct BindingShadowItem<I, W, K> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Whole-file projection.
    bindings: Arc<W>,
    /// Projection for a single key.
    keyed: Arc<K>,
}

impl<I, W, K> BindingShadowItem<I, W, K> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, bindings: Arc<W>, keyed: Arc<K>) -> Self {
        Self {
            instruments,
            bindings,
            keyed,
        }
    }
}

impl<I: Instruments, W: BindingFactsServicePort, K: KeyedRowsServicePort> FillItem
    for BindingShadowItem<I, W, K>
{
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = BindingShadow;

    ryo_language::fills! {
        method BindingShadowItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary,
            rows: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
        ) {
            self.bindings.binding_shadow_rows(file, words, rows);
        }
    }
}

impl<I: Instruments, W: BindingFactsServicePort, K: KeyedRowsServicePort> KeyedFillItem
    for BindingShadowItem<I, W, K>
{
    ryo_language::fills! {
        method BindingShadowItem, self, kit = &self.instruments;
        keys(BindingShadow);
        key(ryo_language::Column::BindingShadow(ryo_language::BindingShadowColumn::Binding)) |file, words, key, rows| {
            self.keyed.binding_shadow_rows_of(file, words, key, rows);
        }
    }
}
