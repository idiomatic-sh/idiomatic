//! Construct the worker's `interpolated_string_literal` reader.
use super::item::InterpolatedStringLiteralItem;
use crate::domain::literal_facts::interface::WriteLiteralFacts;
use crate::types::IndexedFile;
use ryo_language::{FillItem, Instruments, InterpolatedStringLiteral};

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    instruments: I,
    writer: W,
) -> impl for<'a> FillItem<
    Instruments = I,
    Relation = InterpolatedStringLiteral,
    File<'a> = IndexedFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
    W: WriteLiteralFacts + Send + Sync + 'static,
{
    InterpolatedStringLiteralItem::new(instruments, writer)
}
