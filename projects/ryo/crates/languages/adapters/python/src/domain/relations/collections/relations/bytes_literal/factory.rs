//! Construct the worker's `bytes_literal` reader.
use super::item::BytesLiteralItem;
use crate::domain::literal_facts::interface::WriteLiteralFacts;
use crate::types::IndexedFile;
use ryo_language::{BytesLiteral, FillItem, Instruments};

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    instruments: I,
    writer: W,
) -> impl for<'a> FillItem<Instruments = I, Relation = BytesLiteral, File<'a> = IndexedFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
    W: WriteLiteralFacts + Send + Sync + 'static,
{
    BytesLiteralItem::new(instruments, writer)
}
