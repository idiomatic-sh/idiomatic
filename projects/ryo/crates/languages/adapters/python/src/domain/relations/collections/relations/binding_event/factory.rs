//! Construct the worker's `binding_event` reader.
use super::item::BindingEventItem;
use crate::domain::binding_facts::interface::BindingFactsServicePort;
use crate::types::IndexedFile;
use ryo_language::{BindingEvent, FillItem, Instruments};
use std::sync::Arc;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    instruments: I,
    bindings: Arc<W>,
) -> impl for<'a> FillItem<Instruments = I, Relation = BindingEvent, File<'a> = IndexedFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
    W: BindingFactsServicePort + Send + Sync + 'static,
{
    BindingEventItem::new(instruments, bindings)
}
