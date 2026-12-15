//! Construct the worker's `literal_properties` reader.
use super::item::LiteralPropertiesItem;
use crate::domain::literal_facts::interface::WriteLiteralFacts;
use crate::types::IndexedFile;
use ryo_language::{FillItem, Instruments, LiteralProperties};

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    instruments: I,
    writer: W,
) -> impl for<'a> FillItem<Instruments = I, Relation = LiteralProperties, File<'a> = IndexedFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
    W: WriteLiteralFacts + Send + Sync + 'static,
{
    LiteralPropertiesItem::new(instruments, writer)
}
