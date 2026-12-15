//! Construct the worker's `numeric_literal` reader.
use super::item::NumericLiteralItem;
use crate::domain::numeric_literals::interface::NumericLiteralsServicePort;
use crate::types::IndexedFile;
use ryo_language::{FillItem, Instruments, NumericLiteral};

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    instruments: I,
    writer: W,
) -> impl for<'a> FillItem<Instruments = I, Relation = NumericLiteral, File<'a> = IndexedFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
    W: NumericLiteralsServicePort + Send + Sync + 'static,
{
    NumericLiteralItem::new(instruments, writer)
}
