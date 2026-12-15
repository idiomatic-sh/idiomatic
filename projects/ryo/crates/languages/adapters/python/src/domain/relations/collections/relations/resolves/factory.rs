//! Construct the worker's `resolves` reader.
use super::item::ResolvesItem;
use crate::domain::keyed_rows::interface::KeyedRowsServicePort;
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::types::IndexedFile;
use ryo_language::{Instruments, KeyedFillItem, Resolves};
use std::sync::Arc;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W, K>(
    instruments: I,
    lexical: Arc<W>,
    keyed: Arc<K>,
) -> impl for<'a> KeyedFillItem<Instruments = I, Relation = Resolves, File<'a> = IndexedFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
    W: LexicalFactsServicePort + Send + Sync + 'static,
    K: KeyedRowsServicePort + Send + Sync + 'static,
{
    ResolvesItem::new(instruments, lexical, keyed)
}
