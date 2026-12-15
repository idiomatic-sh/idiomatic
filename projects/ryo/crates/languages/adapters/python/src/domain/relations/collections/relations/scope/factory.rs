//! Construct the worker's `scope` reader.
use super::item::ScopeItem;
use crate::domain::keyed_rows::interface::KeyedRowsServicePort;
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::types::IndexedFile;
use ryo_language::{Instruments, KeyedFillItem, Scope};
use std::sync::Arc;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W, K>(
    instruments: I,
    lexical: Arc<W>,
    keyed: Arc<K>,
) -> impl for<'a> KeyedFillItem<Instruments = I, Relation = Scope, File<'a> = IndexedFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
    W: LexicalFactsServicePort + Send + Sync + 'static,
    K: KeyedRowsServicePort + Send + Sync + 'static,
{
    ScopeItem::new(instruments, lexical, keyed)
}
