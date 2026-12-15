//! Construct the worker's `binding_use` reader.
use super::item::BindingUseItem;
use crate::domain::binding_facts::interface::BindingFactsServicePort;
use crate::types::IndexedFile;
use ryo_language::{BindingUse, FillItem, Instruments};
use std::sync::Arc;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    instruments: I,
    bindings: Arc<W>,
) -> impl for<'a> FillItem<Instruments = I, Relation = BindingUse, File<'a> = IndexedFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
    W: BindingFactsServicePort + Send + Sync + 'static,
{
    BindingUseItem::new(instruments, bindings)
}
