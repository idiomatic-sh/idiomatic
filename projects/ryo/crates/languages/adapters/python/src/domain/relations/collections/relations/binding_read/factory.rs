//! Construct the worker's `binding_read` reader.
use super::item::BindingReadItem;
use crate::domain::binding_facts::interface::BindingFactsServicePort;
use crate::domain::keyed_rows::interface::KeyedRowsServicePort;
use crate::types::IndexedFile;
use ryo_language::{BindingRead, Instruments, KeyedFillItem};
use std::sync::Arc;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W, K>(
    instruments: I,
    bindings: Arc<W>,
    keyed: Arc<K>,
) -> impl for<'a> KeyedFillItem<Instruments = I, Relation = BindingRead, File<'a> = IndexedFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
    W: BindingFactsServicePort + Send + Sync + 'static,
    K: KeyedRowsServicePort + Send + Sync + 'static,
{
    BindingReadItem::new(instruments, bindings, keyed)
}
