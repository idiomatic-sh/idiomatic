//! Construct the worker's `binding_shadow` reader.
use super::item::BindingShadowItem;
use crate::domain::binding_facts::interface::BindingFactsServicePort;
use crate::domain::keyed_rows::interface::KeyedRowsServicePort;
use crate::types::IndexedFile;
use ryo_language::{BindingShadow, Instruments, KeyedFillItem};
use std::sync::Arc;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W, K>(
    instruments: I,
    bindings: Arc<W>,
    keyed: Arc<K>,
) -> impl for<'a> KeyedFillItem<Instruments = I, Relation = BindingShadow, File<'a> = IndexedFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
    W: BindingFactsServicePort + Send + Sync + 'static,
    K: KeyedRowsServicePort + Send + Sync + 'static,
{
    BindingShadowItem::new(instruments, bindings, keyed)
}
