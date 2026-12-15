//! Construct the worker's `defines` reader.
use super::item::DefinesItem;
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::types::IndexedFile;
use ryo_language::{Defines, FillItem, Instruments};
use std::sync::Arc;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    instruments: I,
    lexical: Arc<W>,
) -> impl for<'a> FillItem<Instruments = I, Relation = Defines, File<'a> = IndexedFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
    W: LexicalFactsServicePort + Send + Sync + 'static,
{
    DefinesItem::new(instruments, lexical)
}
