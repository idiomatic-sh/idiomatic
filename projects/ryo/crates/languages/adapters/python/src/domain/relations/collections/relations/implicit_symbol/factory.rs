//! Construct the worker's `implicit_symbol` reader.
use super::item::ImplicitSymbolItem;
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::types::IndexedFile;
use ryo_language::{FillItem, ImplicitSymbol, Instruments};
use std::sync::Arc;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    instruments: I,
    lexical: Arc<W>,
) -> impl for<'a> FillItem<Instruments = I, Relation = ImplicitSymbol, File<'a> = IndexedFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
    W: LexicalFactsServicePort + Send + Sync + 'static,
{
    ImplicitSymbolItem::new(instruments, lexical)
}
