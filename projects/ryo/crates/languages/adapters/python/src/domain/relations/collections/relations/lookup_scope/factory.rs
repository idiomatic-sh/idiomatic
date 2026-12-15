//! Construct the worker's `lookup_scope` reader.
use super::item::LookupScopeItem;
use crate::domain::binding_facts::interface::BindingFactsServicePort;
use crate::domain::keyed_rows::interface::KeyedRowsServicePort;
use crate::types::IndexedFile;
use ryo_language::{Instruments, KeyedFillItem, LookupScope};
use std::sync::Arc;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W, K>(
    instruments: I,
    bindings: Arc<W>,
    keyed: Arc<K>,
) -> impl for<'a> KeyedFillItem<Instruments = I, Relation = LookupScope, File<'a> = IndexedFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
    W: BindingFactsServicePort + Send + Sync + 'static,
    K: KeyedRowsServicePort + Send + Sync + 'static,
{
    LookupScopeItem::new(instruments, bindings, keyed)
}
