//! Construct the worker's `call_argument` reader.
use super::item::CallArgumentItem;
use crate::domain::name_facts::interface::WriteNameFacts;
use crate::types::IndexedFile;
use ryo_language::{CallArgument, FillItem, Instruments};

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    instruments: I,
    writer: W,
) -> impl for<'a> FillItem<Instruments = I, Relation = CallArgument, File<'a> = IndexedFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
    W: WriteNameFacts + Send + Sync + 'static,
{
    CallArgumentItem::new(instruments, writer)
}
