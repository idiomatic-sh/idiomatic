//! Construct this worker's `function` reader.
use super::item::FunctionItem;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::GoFile;
use crate::domain::signatures::interface::SignaturesServicePort;
use ryo_language::{FillItem, Function, Instruments};

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    views: impl FileViewServicePort<I> + Send + Sync + 'static,
    reader: impl SignaturesServicePort + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = Function, File<'a> = GoFile<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    FunctionItem::new(instruments, views, reader)
}
