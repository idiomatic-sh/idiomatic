//! Construct the worker's `string_literal` reader.
use super::item::StringLiteralItem;
use crate::domain::literal_facts::interface::WriteLiteralFacts;
use crate::types::IndexedFile;
use ryo_language::{FillItem, Instruments, StringLiteral};

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    instruments: I,
    writer: W,
) -> impl for<'a> FillItem<Instruments = I, Relation = StringLiteral, File<'a> = IndexedFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
    W: WriteLiteralFacts + Send + Sync + 'static,
{
    StringLiteralItem::new(instruments, writer)
}
