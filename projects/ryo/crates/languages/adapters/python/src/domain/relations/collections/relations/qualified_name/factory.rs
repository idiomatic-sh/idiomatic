//! Construct the worker's `qualified_name` reader.
use super::item::QualifiedNameItem;
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::types::IndexedFile;
use ryo_language::{FillItem, Instruments, QualifiedName};
use std::sync::Arc;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    instruments: I,
    lexical: Arc<W>,
) -> impl for<'a> FillItem<Instruments = I, Relation = QualifiedName, File<'a> = IndexedFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
    W: LexicalFactsServicePort + Send + Sync + 'static,
{
    QualifiedNameItem::new(instruments, lexical)
}
